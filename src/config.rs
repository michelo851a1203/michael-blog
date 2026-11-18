//! Runtime configuration, read once from environment variables.
use std::{env, path::PathBuf, time::Duration};

#[derive(Clone, Debug)]
pub enum SourceConfig {
    /// Markdown files on local disk: `<dir>/posts/*.md`, `<dir>/pages/*.md`, `<dir>/media/*`.
    Local { dir: PathBuf },
    /// Markdown files in S3: `s3://<bucket>/<prefix>posts/*.md`, `.../pages/*.md`, `.../media/*`.
    S3 { bucket: String, prefix: String },
}

#[derive(Clone, Debug)]
pub struct AdsConfig {
    /// AdSense publisher id, e.g. `ca-pub-1234567890123456`.
    pub client: String,
    /// Ad unit slot id shown at the end of articles.
    pub slot_article: Option<String>,
    /// Ad unit slot id shown in the post list.
    pub slot_list: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Public origin without trailing slash, e.g. `https://blog.example.com`.
    pub site_url: String,
    pub site_name: String,
    pub site_description: String,
    pub author_name: String,
    /// Optional profile links (GitHub, X, LinkedIn…) used for `sameAs` and the footer.
    pub author_links: Vec<(String, String)>,
    pub source: SourceConfig,
    /// How long the post catalog is reused before S3 is listed again. `0` = always fresh.
    pub cache_ttl: Duration,
    pub ads: Option<AdsConfig>,
    pub posts_per_page: usize,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> Self {
        let source = match (var("CONTENT_SOURCE").as_deref(), var("S3_BUCKET")) {
            (Some("local"), _) | (None, None) => SourceConfig::Local {
                dir: var("CONTENT_DIR").unwrap_or_else(|| "content".into()).into(),
            },
            (_, Some(bucket)) => {
                let mut prefix = var("S3_PREFIX").unwrap_or_default();
                if !prefix.is_empty() && !prefix.ends_with('/') {
                    prefix.push('/');
                }
                SourceConfig::S3 { bucket, prefix }
            }
            (Some(other), None) => panic!("CONTENT_SOURCE={other} requires S3_BUCKET"),
        };
        let ads = var("ADSENSE_CLIENT").map(|client| AdsConfig {
            client,
            slot_article: var("ADSENSE_SLOT_ARTICLE"),
            slot_list: var("ADSENSE_SLOT_LIST"),
        });
        // AUTHOR_LINKS="GitHub=https://github.com/x,X=https://x.com/y"
        let author_links = var("AUTHOR_LINKS")
            .map(|s| {
                s.split(',')
                    .filter_map(|pair| {
                        let (k, v) = pair.split_once('=')?;
                        Some((k.trim().to_string(), v.trim().to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Config {
            site_url: var("SITE_URL")
                .unwrap_or_else(|| "http://localhost:3000".into())
                .trim_end_matches('/')
                .to_string(),
            site_name: var("SITE_NAME").unwrap_or_else(|| "蘋果章魚 MichaelHo 的技術手記".into()),
            site_description: var("SITE_DESCRIPTION").unwrap_or_else(|| {
                "蘋果章魚 MichaelHo 的技術部落格:記錄 Rust、雲端架構、前端與實戰開發的心得與筆記。"
                    .into()
            }),
            author_name: var("AUTHOR_NAME").unwrap_or_else(|| "MichaelHo".into()),
            author_links,
            source,
            cache_ttl: Duration::from_secs(
                var("CACHE_TTL_SECS").and_then(|v| v.parse().ok()).unwrap_or(60),
            ),
            ads,
            posts_per_page: var("POSTS_PER_PAGE").and_then(|v| v.parse().ok()).unwrap_or(10),
        }
    }

    /// Config used by tests: local `content/` dir, no ads.
    pub fn for_tests(dir: impl Into<PathBuf>) -> Self {
        Config {
            site_url: "https://blog.example.com".into(),
            site_name: "蘋果章魚 MichaelHo 的技術手記".into(),
            site_description: "測試用描述".into(),
            author_name: "MichaelHo".into(),
            author_links: vec![("GitHub".into(), "https://github.com/example".into())],
            source: SourceConfig::Local { dir: dir.into() },
            cache_ttl: Duration::ZERO,
            ads: None,
            posts_per_page: 10,
        }
    }

    pub fn abs(&self, path: &str) -> String {
        format!("{}{}", self.site_url, path)
    }

    pub fn is_https(&self) -> bool {
        self.site_url.starts_with("https://")
    }
}
