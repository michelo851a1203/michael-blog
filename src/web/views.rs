//! Askama template structs and the view models they render.
use std::sync::Arc;

use askama::Template;

use crate::{
    config::Config,
    content::{Post, TocItem},
    web::{assets, seo},
};

/// Site-wide values computed once at startup.
pub struct SiteCtx {
    pub name: String,
    pub description: String,
    pub author: String,
    pub author_links: Vec<(String, String)>,
    pub support: Option<SupportCtx>,
    pub css: String,
    pub head_script: &'static str,
    pub htmx_url: String,
    pub app_url: String,
    pub shaders_url: String,
    pub avatar: Avatar,
    pub ads: Option<AdsCtx>,
    pub year: i32,
}

pub struct Avatar {
    pub avif_1x: String,
    pub avif_2x: String,
    pub webp_1x: String,
    pub webp_2x: String,
    pub jpg: String,
    pub small_avif: String,
    pub small_webp: String,
}

pub struct SupportCtx {
    pub sponsor_links: Vec<(String, String)>,
    pub contact_email: Option<String>,
    pub contact_url: Option<String>,
}

impl SupportCtx {
    pub fn has_contact(&self) -> bool {
        self.contact_email.is_some() || self.contact_url.is_some()
    }
}

pub struct AdsCtx {
    pub client: String,
    pub slot_article: Option<String>,
    pub slot_list: Option<String>,
}

impl SiteCtx {
    pub fn new(cfg: &Config) -> Self {
        SiteCtx {
            name: cfg.site_name.clone(),
            description: cfg.site_description.clone(),
            author: cfg.author_name.clone(),
            author_links: cfg.author_links.clone(),
            support: cfg.has_support().then(|| SupportCtx {
                sponsor_links: cfg.sponsor_links.clone(),
                contact_email: cfg.contact_email.clone(),
                contact_url: cfg.contact_url.clone(),
            }),
            css: assets::text("styles.css").to_string(),
            head_script: assets::HEAD_SCRIPT.0,
            htmx_url: assets::url("htmx.min.js"),
            app_url: assets::url("app.js"),
            shaders_url: assets::url("shaders.js"),
            avatar: Avatar {
                avif_1x: assets::url("avatar-192.avif"),
                avif_2x: assets::url("avatar-384.avif"),
                webp_1x: assets::url("avatar-192.webp"),
                webp_2x: assets::url("avatar-384.webp"),
                jpg: assets::url("avatar-192.jpg"),
                small_avif: assets::url("avatar-96.avif"),
                small_webp: assets::url("avatar-96.webp"),
            },
            ads: cfg.ads.as_ref().map(|a| AdsCtx {
                client: a.client.clone(),
                slot_article: a.slot_article.clone(),
                slot_list: a.slot_list.clone(),
            }),
            year: time::OffsetDateTime::now_utc().year(),
        }
    }
}

/// Per-page `<head>` metadata.
pub struct PageMeta {
    pub title: String,
    pub description: String,
    pub canonical: String,
    pub og_type: &'static str,
    pub og_image: String,
    pub og_image_alt: String,
    pub json_ld: String,
    pub robots: &'static str,
    pub published: Option<String>,
    pub modified: Option<String>,
    pub tags: Vec<String>,
    pub markdown_alt: Option<String>,
    /// Which primary nav item is current: "home" | "tags" | "about" | "".
    pub nav: &'static str,
    pub body_class: &'static str,
    pub preload_avatar: bool,
}

impl PageMeta {
    pub fn new(cfg: &Config, title: &str, description: &str, path: &str) -> Self {
        let full_title = if title.is_empty() || title == cfg.site_name {
            cfg.site_name.clone()
        } else {
            format!("{title}|{}", cfg.site_name)
        };
        PageMeta {
            title: full_title,
            description: description.to_string(),
            canonical: cfg.abs(path),
            og_type: "website",
            og_image: cfg.abs(&assets::url("og-default.jpg")),
            og_image_alt: format!("{} — 蘋果章魚頭像與黃昏海景", cfg.site_name),
            json_ld: String::new(),
            robots: "index, follow, max-image-preview:large, max-snippet:-1",
            published: None,
            modified: None,
            tags: Vec::new(),
            markdown_alt: None,
            nav: "",
            body_class: "page",
            preload_avatar: false,
        }
    }

    pub fn is_nav(&self, item: &str) -> bool {
        self.nav == item
    }
}

pub struct PostCard {
    pub url: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub date_iso: String,
    pub date_human: String,
    pub reading_minutes: u32,
    pub tags: Vec<TagLink>,
}

pub struct TagLink {
    pub name: String,
    pub url: String,
}

pub fn tag_link(t: &str) -> TagLink {
    TagLink { name: t.to_string(), url: format!("/tags/{}", seo::urlencode(t)) }
}

impl From<&Arc<Post>> for PostCard {
    fn from(p: &Arc<Post>) -> Self {
        PostCard {
            url: p.url(),
            slug: p.slug.clone(),
            title: p.title.clone(),
            description: p.description.clone(),
            date_iso: seo::iso(p.published),
            date_human: seo::human_date(p.published),
            reading_minutes: p.reading_minutes,
            tags: p.tags.iter().map(|t| tag_link(t)).collect(),
        }
    }
}

pub struct Pager {
    pub page: usize,
    pub total_pages: usize,
    pub next_url: Option<String>,
    pub prev_url: Option<String>,
}

#[derive(Template)]
#[template(path = "index.html")]
pub struct IndexTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub posts: Vec<PostCard>,
    pub pager: Pager,
    pub total: usize,
    pub tags: Vec<(TagLink, usize)>,
}

#[derive(Template)]
#[template(path = "list.html")]
pub struct ListTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub heading: String,
    pub intro: String,
    pub crumb: String,
    pub posts: Vec<PostCard>,
    pub query: Option<String>,
}

#[derive(Template)]
#[template(path = "tags.html")]
pub struct TagsTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub tags: Vec<(TagLink, usize)>,
}

pub struct Neighbor {
    pub url: String,
    pub title: String,
}

#[derive(Template)]
#[template(path = "post.html")]
pub struct PostTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub title: String,
    pub description: String,
    pub html: &'a str,
    pub toc: &'a [TocItem],
    pub date_iso: String,
    pub date_human: String,
    pub updated_iso: Option<String>,
    pub updated_human: Option<String>,
    pub reading_minutes: u32,
    pub tags: Vec<TagLink>,
    pub newer: Option<Neighbor>,
    pub older: Option<Neighbor>,
    pub markdown_url: String,
}

#[derive(Template)]
#[template(path = "about.html")]
pub struct AboutTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub html: Option<&'a str>,
    pub post_count: usize,
}

#[derive(Template)]
#[template(path = "support.html")]
pub struct SupportTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub support: &'a SupportCtx,
}

#[derive(Template)]
#[template(path = "error.html")]
pub struct ErrorTpl<'a> {
    pub site: &'a SiteCtx,
    pub page: PageMeta,
    pub code: u16,
    pub heading: String,
    pub message: String,
}
