//! SEO / AEO outputs: JSON-LD, sitemap.xml, Atom feed, robots.txt, llms.txt, web manifest.
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    config::Config,
    content::{Catalog, Post},
    web::assets,
};

pub fn iso(dt: OffsetDateTime) -> String {
    dt.format(&Rfc3339).unwrap_or_default()
}

pub fn human_date(dt: OffsetDateTime) -> String {
    let dt = dt.to_offset(time::UtcOffset::from_hms(8, 0, 0).unwrap());
    format!("{}年{}月{}日", dt.year(), dt.month() as u8, dt.day())
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Serialises JSON-LD safely for embedding inside `<script type="application/ld+json">`.
pub fn ld_json(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default().replace("</", "<\\/").replace("<!--", "<\\!--")
}

pub fn person(cfg: &Config) -> Value {
    let same_as: Vec<&str> = cfg.author_links.iter().map(|(_, u)| u.as_str()).collect();
    json!({
        "@type": "Person",
        "@id": cfg.abs("/about#person"),
        "name": cfg.author_name,
        "alternateName": "蘋果章魚",
        "url": cfg.abs("/about"),
        "image": cfg.abs(&assets::url("avatar-384.webp")),
        "sameAs": same_as,
    })
}

pub fn website(cfg: &Config) -> Value {
    json!({
        "@type": "WebSite",
        "@id": cfg.abs("/#website"),
        "url": cfg.abs("/"),
        "name": cfg.site_name,
        "description": cfg.site_description,
        "inLanguage": "zh-Hant-TW",
        "publisher": { "@id": cfg.abs("/about#person") },
        "potentialAction": {
            "@type": "SearchAction",
            "target": { "@type": "EntryPoint", "urlTemplate": cfg.abs("/search?q={search_term_string}") },
            "query-input": "required name=search_term_string"
        }
    })
}

pub fn breadcrumbs(cfg: &Config, items: &[(&str, &str)]) -> Value {
    let list: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, (name, path))| json!({ "@type": "ListItem", "position": i + 1, "name": name, "item": cfg.abs(path) }))
        .collect();
    json!({ "@type": "BreadcrumbList", "itemListElement": list })
}

pub fn home_graph(cfg: &Config, posts: &[std::sync::Arc<Post>]) -> String {
    let blog_posts: Vec<Value> = posts
        .iter()
        .take(20)
        .map(|p| {
            json!({
                "@type": "BlogPosting",
                "headline": p.title,
                "description": p.description,
                "url": cfg.abs(&p.url()),
                "datePublished": iso(p.published),
                "dateModified": iso(p.modified()),
                "author": { "@id": cfg.abs("/about#person") }
            })
        })
        .collect();
    ld_json(&json!({
        "@context": "https://schema.org",
        "@graph": [
            website(cfg),
            person(cfg),
            {
                "@type": "Blog",
                "@id": cfg.abs("/#blog"),
                "url": cfg.abs("/"),
                "name": cfg.site_name,
                "description": cfg.site_description,
                "inLanguage": "zh-Hant-TW",
                "author": { "@id": cfg.abs("/about#person") },
                "blogPost": blog_posts
            }
        ]
    }))
}

pub fn post_graph(cfg: &Config, p: &Post, image: &str) -> String {
    let url = cfg.abs(&p.url());
    ld_json(&json!({
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "BlogPosting",
                "@id": format!("{url}#article"),
                "mainEntityOfPage": { "@type": "WebPage", "@id": url },
                "url": url,
                "headline": p.title,
                "description": p.description,
                "abstract": p.description,
                "image": [image],
                "datePublished": iso(p.published),
                "dateModified": iso(p.modified()),
                "inLanguage": "zh-Hant-TW",
                "keywords": p.tags.join(", "),
                "wordCount": p.word_count,
                "timeRequired": format!("PT{}M", p.reading_minutes),
                "author": person(cfg),
                "publisher": { "@id": cfg.abs("/about#person") },
                "isPartOf": { "@id": cfg.abs("/#website") },
                "speakable": { "@type": "SpeakableSpecification", "cssSelector": [".post-title", ".post-lede"] },
                "encoding": { "@type": "MediaObject", "encodingFormat": "text/markdown", "contentUrl": cfg.abs(&format!("{}.md", p.url())) }
            },
            breadcrumbs(cfg, &[("首頁", "/"), (p.title.as_str(), p.url().as_str())]),
        ]
    }))
}

pub fn simple_graph(cfg: &Config, kind: &str, name: &str, path: &str, crumbs: &[(&str, &str)]) -> String {
    ld_json(&json!({
        "@context": "https://schema.org",
        "@graph": [
            { "@type": kind, "@id": cfg.abs(path), "url": cfg.abs(path), "name": name, "inLanguage": "zh-Hant-TW",
              "isPartOf": { "@id": cfg.abs("/#website") } },
            breadcrumbs(cfg, crumbs),
        ]
    }))
}

pub fn about_graph(cfg: &Config) -> String {
    ld_json(&json!({
        "@context": "https://schema.org",
        "@graph": [
            { "@type": "ProfilePage", "@id": cfg.abs("/about"), "url": cfg.abs("/about"), "inLanguage": "zh-Hant-TW",
              "mainEntity": person(cfg) },
            breadcrumbs(cfg, &[("首頁", "/"), ("關於", "/about")]),
        ]
    }))
}

pub fn support_graph(cfg: &Config) -> String {
    ld_json(&json!({
        "@context": "https://schema.org",
        "@graph": [
            { "@type": "ContactPage", "@id": cfg.abs("/support"), "url": cfg.abs("/support"), "inLanguage": "zh-Hant-TW",
              "name": "合作與贊助", "about": { "@id": cfg.abs("/about#person") } },
            breadcrumbs(cfg, &[("首頁", "/"), ("合作與贊助", "/support")]),
        ]
    }))
}

pub fn sitemap(cfg: &Config, cat: &Catalog) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    let latest = cat.latest_change.map(iso);
    let mut push = |loc: String, lastmod: Option<String>| {
        s.push_str("  <url><loc>");
        s.push_str(&xml_escape(&loc));
        s.push_str("</loc>");
        if let Some(l) = lastmod {
            s.push_str("<lastmod>");
            s.push_str(&l);
            s.push_str("</lastmod>");
        }
        s.push_str("</url>\n");
    };
    push(cfg.abs("/"), latest.clone());
    push(cfg.abs("/about"), cat.about.as_ref().map(|a| iso(a.modified())));
    if cfg.has_support() {
        push(cfg.abs("/support"), None);
    }
    push(cfg.abs("/tags"), latest);
    for p in &cat.posts {
        push(cfg.abs(&p.url()), Some(iso(p.modified())));
    }
    for (tag, ix) in &cat.tags {
        let lm = ix.iter().map(|&i| cat.posts[i].modified()).max().map(iso);
        push(cfg.abs(&format!("/tags/{}", urlencode(tag))), lm);
    }
    s.push_str("</urlset>\n");
    s
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn atom(cfg: &Config, cat: &Catalog) -> String {
    let updated = cat.latest_change.map(iso).unwrap_or_else(|| iso(OffsetDateTime::UNIX_EPOCH));
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\" xml:lang=\"zh-Hant-TW\">\n\
         <title>{}</title>\n<subtitle>{}</subtitle>\n<link href=\"{}\" rel=\"self\" type=\"application/atom+xml\"/>\n\
         <link href=\"{}\" rel=\"alternate\" type=\"text/html\"/>\n<id>{}</id>\n<updated>{updated}</updated>\n\
         <author><name>{}</name><uri>{}</uri></author>\n<icon>{}</icon>\n",
        xml_escape(&cfg.site_name),
        xml_escape(&cfg.site_description),
        xml_escape(&cfg.abs("/feed.xml")),
        xml_escape(&cfg.abs("/")),
        xml_escape(&cfg.abs("/")),
        xml_escape(&cfg.author_name),
        xml_escape(&cfg.abs("/about")),
        xml_escape(&cfg.abs("/static/icon-192.png")),
    );
    for p in cat.posts.iter().take(30) {
        let url = cfg.abs(&p.url());
        s.push_str(&format!(
            "<entry>\n  <title>{}</title>\n  <link href=\"{}\"/>\n  <id>{}</id>\n  <published>{}</published>\n  <updated>{}</updated>\n  <summary>{}</summary>\n",
            xml_escape(&p.title),
            xml_escape(&url),
            xml_escape(&url),
            iso(p.published),
            iso(p.modified()),
            xml_escape(&p.description)
        ));
        for t in &p.tags {
            s.push_str(&format!("  <category term=\"{}\"/>\n", xml_escape(t)));
        }
        s.push_str(&format!("  <content type=\"html\">{}</content>\n</entry>\n", xml_escape(&absolutize(cfg, &p.html))));
    }
    s.push_str("</feed>\n");
    s
}

/// Feed readers need absolute URLs for images and internal links.
fn absolutize(cfg: &Config, html: &str) -> String {
    html.replace("src=\"/", &format!("src=\"{}/", cfg.site_url)).replace("href=\"/", &format!("href=\"{}/", cfg.site_url))
}

pub fn robots(cfg: &Config) -> String {
    format!(
        "# 歡迎搜尋引擎與 AI 助理索引本站內容。\nUser-agent: *\nAllow: /\nDisallow: /search\n\n\
         # AI / answer engines (explicitly allowed)\nUser-agent: GPTBot\nAllow: /\n\nUser-agent: OAI-SearchBot\nAllow: /\n\n\
         User-agent: ChatGPT-User\nAllow: /\n\nUser-agent: ClaudeBot\nAllow: /\n\nUser-agent: Claude-SearchBot\nAllow: /\n\n\
         User-agent: PerplexityBot\nAllow: /\n\nUser-agent: Google-Extended\nAllow: /\n\nUser-agent: Applebot-Extended\nAllow: /\n\n\
         Sitemap: {}\n",
        cfg.abs("/sitemap.xml")
    )
}

/// https://llmstxt.org — a Markdown index that answer engines and agents can read cheaply.
pub fn llms_txt(cfg: &Config, cat: &Catalog) -> String {
    let mut s = format!(
        "# {}\n\n> {}\n\n作者:{}(蘋果章魚)。每篇文章都有純 Markdown 版本,於網址後加上 `.md` 即可取得。\n\n## 文章\n\n",
        cfg.site_name, cfg.site_description, cfg.author_name
    );
    for p in &cat.posts {
        s.push_str(&format!("- [{}]({}.md): {}\n", p.title, cfg.abs(&p.url()), p.description));
    }
    s.push_str(&format!(
        "\n## 其他\n\n- [關於作者]({}): 作者介紹\n- [Atom 訂閱]({}): 最新文章\n- [完整內容]({}): 所有文章全文\n",
        cfg.abs("/about"),
        cfg.abs("/feed.xml"),
        cfg.abs("/llms-full.txt")
    ));
    if cfg.has_support() {
        s.push_str(&format!("- [合作與贊助]({}): 技術合作、顧問、寫作邀約與贊助方式\n", cfg.abs("/support")));
    }
    s
}

pub fn post_markdown(cfg: &Config, p: &Post) -> String {
    format!(
        "---\ntitle: {}\ndescription: {}\nurl: {}\nauthor: {}\npublished: {}\nupdated: {}\ntags: [{}]\n---\n\n# {}\n\n> {}\n\n{}\n",
        p.title,
        p.description,
        cfg.abs(&p.url()),
        cfg.author_name,
        iso(p.published),
        iso(p.modified()),
        p.tags.join(", "),
        p.title,
        p.description,
        p.markdown.trim()
    )
}

pub fn llms_full(cfg: &Config, cat: &Catalog) -> String {
    let mut s = format!("# {}\n\n> {}\n\n", cfg.site_name, cfg.site_description);
    for p in &cat.posts {
        s.push_str(&post_markdown(cfg, p));
        s.push_str("\n\n");
    }
    s
}

pub fn manifest(cfg: &Config) -> String {
    serde_json::to_string_pretty(&json!({
        "name": cfg.site_name,
        "short_name": "蘋果章魚手記",
        "description": cfg.site_description,
        "lang": "zh-Hant-TW",
        "start_url": "/",
        "scope": "/",
        "display": "standalone",
        "background_color": "#fff6ef",
        "theme_color": "#f6b8c8",
        "icons": [
            { "src": "/static/icon-192.png", "sizes": "192x192", "type": "image/png" },
            { "src": "/static/icon-512.png", "sizes": "512x512", "type": "image/png" },
            { "src": "/static/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
        ]
    }))
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ld_json_cannot_break_out_of_script() {
        let s = ld_json(&json!({"x": "</script><script>alert(1)</script>"}));
        assert!(!s.contains("</script"));
    }

    #[test]
    fn urlencode_cjk() {
        assert_eq!(urlencode("雲端 aws"), "%E9%9B%B2%E7%AB%AF%20aws");
    }

    #[test]
    fn dates_are_taiwan_time() {
        let dt = OffsetDateTime::from_unix_timestamp(1_763_481_600).unwrap(); // 2025-11-18T16:00:00Z
        assert_eq!(human_date(dt), "2025年11月19日");
    }
}
