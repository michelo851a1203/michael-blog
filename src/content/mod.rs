//! Posts, the in-memory catalog and its S3-backed cache.
pub mod frontmatter;
pub mod markdown;
pub mod source;

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use time::OffsetDateTime;
use tokio::sync::{Mutex, RwLock};

pub use markdown::TocItem;
use source::{Entry, Source};

#[derive(Debug, Clone)]
pub struct Post {
    pub key: String,
    pub version: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub published: OffsetDateTime,
    pub updated: Option<OffsetDateTime>,
    pub tags: Vec<String>,
    pub cover: Option<String>,
    pub draft: bool,
    pub html: String,
    pub toc: Vec<TocItem>,
    /// Markdown body without front matter (served at `/posts/{slug}.md` for AI agents).
    pub markdown: String,
    pub text: String,
    pub search_text: String,
    pub reading_minutes: u32,
    pub word_count: usize,
    pub has_code: bool,
}

impl Post {
    pub fn modified(&self) -> OffsetDateTime {
        self.updated.unwrap_or(self.published)
    }

    pub fn url(&self) -> String {
        format!("/posts/{}", self.slug)
    }
}

pub fn slug_from_key(key: &str) -> String {
    let file = key.rsplit('/').next().unwrap_or(key);
    let stem = file.strip_suffix(".md").unwrap_or(file);
    // Allow "2026-11-18-my-post.md" style names but keep the full stem as slug for stable URLs.
    stem.trim().replace(' ', "-")
}

pub fn parse_post(entry: &Entry, raw: &str) -> Post {
    let (fm, body) = frontmatter::split(raw);
    let rendered = markdown::render(body);
    let slug = fm.slug.clone().map(|s| markdown::slugify(&s)).filter(|s| !s.is_empty()).unwrap_or_else(|| slug_from_key(&entry.key));
    let title = fm
        .title
        .clone()
        .or_else(|| rendered.first_heading.clone())
        .unwrap_or_else(|| slug.replace('-', " "));
    let description = fm.description.clone().unwrap_or_else(|| {
        let mut s: String = rendered.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
        if rendered.text.chars().count() > 120 {
            s.push('…');
        }
        s
    });
    let search_text = format!("{}\n{}\n{}\n{}", title, description, fm.tags.join(" "), rendered.text).to_lowercase();
    Post {
        key: entry.key.clone(),
        version: entry.version.clone(),
        slug,
        title,
        description,
        published: fm.date.unwrap_or(entry.modified),
        updated: fm.updated,
        tags: fm.tags,
        cover: fm.cover.map(|c| markdown::resolve_media_url(&c)).or(rendered.first_image.clone()),
        draft: fm.draft,
        reading_minutes: markdown::reading_minutes(&rendered.text),
        word_count: markdown::word_count(&rendered.text),
        has_code: rendered.has_code,
        html: rendered.html,
        toc: rendered.toc,
        text: rendered.text,
        markdown: body.to_string(),
        search_text,
    }
}

#[derive(Debug, Default)]
pub struct Catalog {
    /// Published posts, newest first.
    pub posts: Vec<Arc<Post>>,
    pub by_slug: HashMap<String, usize>,
    /// tag → indices into `posts`
    pub tags: BTreeMap<String, Vec<usize>>,
    pub about: Option<Arc<Post>>,
    pub latest_change: Option<OffsetDateTime>,
}

impl Catalog {
    pub fn build(mut posts: Vec<Arc<Post>>, about: Option<Arc<Post>>) -> Self {
        posts.retain(|p| !p.draft);
        posts.sort_by(|a, b| b.published.cmp(&a.published).then_with(|| a.slug.cmp(&b.slug)));
        let mut by_slug = HashMap::new();
        let mut tags: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, p) in posts.iter().enumerate() {
            by_slug.entry(p.slug.clone()).or_insert(i);
            for t in &p.tags {
                tags.entry(t.clone()).or_default().push(i);
            }
        }
        let latest_change = posts.iter().map(|p| p.modified()).max();
        Catalog { posts, by_slug, tags, about, latest_change }
    }

    pub fn get(&self, slug: &str) -> Option<(usize, &Arc<Post>)> {
        self.by_slug.get(slug).map(|&i| (i, &self.posts[i]))
    }

    pub fn search(&self, q: &str) -> Vec<Arc<Post>> {
        let terms: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
        if terms.is_empty() {
            return self.posts.clone();
        }
        let mut scored: Vec<(usize, &Arc<Post>)> = self
            .posts
            .iter()
            .filter(|p| terms.iter().all(|t| p.search_text.contains(t.as_str())))
            .map(|p| {
                let title = p.title.to_lowercase();
                let score = terms.iter().map(|t| if title.contains(t.as_str()) { 10 } else { 1 }).sum();
                (score, p)
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().map(|(_, p)| p.clone()).collect()
    }

    pub fn by_tag(&self, tag: &str) -> Vec<Arc<Post>> {
        self.tags.get(tag).map(|ix| ix.iter().map(|&i| self.posts[i].clone()).collect()).unwrap_or_default()
    }
}

struct Cached {
    at: Instant,
    catalog: Arc<Catalog>,
}

/// Caches the parsed catalog for `ttl`. On refresh it lists the bucket once and only downloads
/// objects whose ETag changed, so new/edited Markdown in S3 shows up within `ttl` seconds.
pub struct Store {
    pub source: Source,
    ttl: Duration,
    cached: RwLock<Option<Cached>>,
    refresh: Mutex<()>,
}

impl Store {
    pub fn new(source: Source, ttl: Duration) -> Self {
        Store { source, ttl, cached: RwLock::new(None), refresh: Mutex::new(()) }
    }

    pub async fn catalog(&self) -> Result<Arc<Catalog>> {
        if let Some(c) = self.fresh().await {
            return Ok(c);
        }
        let _guard = self.refresh.lock().await;
        // Another request may have refreshed while we waited.
        if let Some(c) = self.fresh().await {
            return Ok(c);
        }
        let previous = self.cached.read().await.as_ref().map(|c| c.catalog.clone());
        match self.load(previous.as_deref()).await {
            Ok(cat) => {
                let cat = Arc::new(cat);
                *self.cached.write().await = Some(Cached { at: Instant::now(), catalog: cat.clone() });
                Ok(cat)
            }
            Err(e) => match previous {
                // Serve stale content rather than an error page when S3 hiccups.
                Some(prev) => {
                    tracing::warn!(error = ?e, "content refresh failed; serving stale catalog");
                    *self.cached.write().await = Some(Cached { at: Instant::now(), catalog: prev.clone() });
                    Ok(prev)
                }
                None => Err(e),
            },
        }
    }

    async fn fresh(&self) -> Option<Arc<Catalog>> {
        let g = self.cached.read().await;
        g.as_ref().filter(|c| !self.ttl.is_zero() && c.at.elapsed() < self.ttl).map(|c| c.catalog.clone())
    }

    async fn load(&self, previous: Option<&Catalog>) -> Result<Catalog> {
        let started = Instant::now();
        let (posts, pages) = tokio::try_join!(self.source.list("posts"), self.source.list("pages"))?;
        let mut known: HashMap<&str, &Arc<Post>> = HashMap::new();
        if let Some(prev) = previous {
            for p in prev.posts.iter().chain(prev.about.iter()) {
                known.insert(p.key.as_str(), p);
            }
        }
        let mut tasks = tokio::task::JoinSet::new();
        let mut result = Vec::new();
        let mut about = None;
        let about_entry = pages.into_iter().find(|e| e.key.ends_with("/about.md"));
        let mut reused = 0usize;
        for (is_about, entry) in posts.into_iter().map(|e| (false, e)).chain(about_entry.map(|e| (true, e))) {
            if let Some(p) = known.get(entry.key.as_str()).filter(|p| p.version == entry.version) {
                reused += 1;
                if is_about { about = Some((*p).clone()) } else { result.push((*p).clone()) }
                continue;
            }
            let src = self.source.clone();
            tasks.spawn(async move {
                let raw = src.read_text(&entry.key).await?;
                let post = tokio::task::spawn_blocking(move || parse_post(&entry, &raw)).await?;
                anyhow::Ok((is_about, post))
            });
        }
        while let Some(res) = tasks.join_next().await {
            match res? {
                Ok((true, p)) => about = Some(Arc::new(p)),
                Ok((false, p)) => result.push(Arc::new(p)),
                Err(e) => tracing::error!(error = ?e, "failed to load post"),
            }
        }
        tracing::info!(posts = result.len(), reused, ms = started.elapsed().as_millis() as u64, source = %self.source.describe(), "catalog refreshed");
        Ok(Catalog::build(result, about))
    }

    /// Reads a binary media object (images etc.) from `media/`.
    pub async fn media(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.source.read_bytes(&format!("media/{path}")).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str) -> Entry {
        Entry { key: key.into(), version: "1".into(), modified: OffsetDateTime::UNIX_EPOCH }
    }

    #[test]
    fn slug_and_fallbacks() {
        let p = parse_post(&entry("posts/hello-world.md"), "# 從標題來\n\n內容文字");
        assert_eq!(p.slug, "hello-world");
        assert_eq!(p.title, "從標題來");
        assert!(p.description.contains("內容文字"));
        assert_eq!(p.published, OffsetDateTime::UNIX_EPOCH);
    }

    #[test]
    fn front_matter_wins() {
        let p = parse_post(
            &entry("posts/a.md"),
            "---\ntitle: T\ndescription : D\ndate: 2026-01-02\ntags: [x, y]\nslug: Custom Slug\n---\nbody",
        );
        assert_eq!((p.title.as_str(), p.description.as_str()), ("T", "D"));
        assert_eq!(p.slug, "custom-slug");
        assert_eq!(p.tags, vec!["x", "y"]);
        assert_eq!(p.published.date().to_string(), "2026-01-02");
    }

    #[test]
    fn catalog_sorts_filters_and_searches() {
        let mk = |k: &str, raw: &str| Arc::new(parse_post(&entry(k), raw));
        let cat = Catalog::build(
            vec![
                mk("posts/old.md", "---\ntitle: Old Rust\ndate: 2025-01-01\ntags: [rust]\n---\nlambda"),
                mk("posts/new.md", "---\ntitle: New\ndate: 2026-01-01\ntags: [rust, aws]\n---\nrust 與 lambda"),
                mk("posts/draft.md", "---\ntitle: Draft\ndraft: true\n---\n"),
            ],
            None,
        );
        assert_eq!(cat.posts.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["new", "old"]);
        assert!(cat.get("draft").is_none());
        assert_eq!(cat.by_tag("rust").len(), 2);
        assert_eq!(cat.by_tag("aws").len(), 1);
        // Title match ranks first.
        assert_eq!(cat.search("rust")[0].slug, "old");
        assert_eq!(cat.search("RUST lambda").len(), 2);
        assert!(cat.search("不存在").is_empty());
    }
}
