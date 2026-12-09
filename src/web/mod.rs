//! HTTP layer: routes, handlers and security headers.
pub mod assets;
pub mod seo;
pub mod views;

use std::sync::Arc;

use askama::Template;
use axum::{
    Router,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use serde::Deserialize;
use tower_http::compression::CompressionLayer;

use crate::{
    config::Config,
    content::{Catalog, Store},
};
use views::*;

pub struct AppState {
    pub cfg: Config,
    pub store: Store,
    pub site: SiteCtx,
    pub csp: String,
}

pub type Shared = Arc<AppState>;

impl AppState {
    pub fn new(cfg: Config, store: Store) -> Shared {
        let site = SiteCtx::new(&cfg);
        let csp = build_csp(&cfg);
        Arc::new(AppState { cfg, store, site, csp })
    }
}

fn build_csp(cfg: &Config) -> String {
    let head_hash = &assets::HEAD_SCRIPT.1;
    let (script_extra, frame, connect, img) = if cfg.ads.is_some() {
        // AdSense loads from many Google hosts and needs inline bootstrap; keep it scoped to https.
        (
            " https://pagead2.googlesyndication.com https://*.googlesyndication.com https://*.google.com https://*.gstatic.com https://*.doubleclick.net https://*.googletagservices.com https://*.adtrafficquality.google",
            "https:",
            " https:",
            " https:",
        )
    } else {
        ("", "'none'", "", " https:")
    };
    let mut csp = format!(
        "default-src 'self'; script-src 'self' {head_hash}{script_extra}; style-src 'self' 'unsafe-inline'; \
         img-src 'self' data:{img}; font-src 'self'; connect-src 'self'{connect}; frame-src {frame}; \
         object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'; manifest-src 'self'; worker-src 'self'"
    );
    if cfg.is_https() {
        csp.push_str("; upgrade-insecure-requests");
    }
    csp
}

pub fn router(state: Shared) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/posts", get(|| async { Redirect::permanent("/") }))
        .route("/posts/{slug}", get(post))
        .route("/tags", get(tags))
        .route("/tags/{tag}", get(tag))
        .route("/about", get(about))
        .route("/support", get(support))
        .route("/search", get(search))
        .route("/feed.xml", get(feed))
        .route("/rss.xml", get(|| async { Redirect::permanent("/feed.xml") }))
        .route("/sitemap.xml", get(sitemap))
        .route("/robots.txt", get(robots))
        .route("/llms.txt", get(llms))
        .route("/llms-full.txt", get(llms_full))
        .route("/ads.txt", get(ads_txt))
        .route("/manifest.webmanifest", get(manifest))
        .route("/favicon.ico", get(|h: HeaderMap| async move { assets::serve("favicon.ico", &h, false) }))
        .route("/apple-touch-icon.png", get(|h: HeaderMap| async move { assets::serve("apple-touch-icon.png", &h, false) }))
        .route("/healthz", get(|| async { "ok" }))
        .route("/static/{name}", get(assets::static_file))
        .route("/media/{*path}", get(media))
        .fallback(not_found)
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn_with_state(state.clone(), security_headers))
        .with_state(state)
}

async fn security_headers(State(st): State<Shared>, req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    let is_html = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if is_html {
        h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_str(&st.csp).unwrap());
        h.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin-allow-popups"));
        if !h.contains_key(header::CACHE_CONTROL) {
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=60, stale-while-revalidate=600"));
        }
        h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    }
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    h.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=(), usb=()"),
    );
    if st.cfg.is_https() {
        h.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=63072000; includeSubDomains; preload"));
    }
    res
}

// ---------------------------------------------------------------------------------------------
// helpers

fn render<T: Template>(t: &T, status: StatusCode) -> Response {
    match t.render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "template render failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "template error").into_response()
        }
    }
}

fn text(body: String, ctype: &'static str, cache: &'static str) -> Response {
    ([(header::CONTENT_TYPE, ctype), (header::CACHE_CONTROL, cache)], body).into_response()
}

async fn catalog_or_error(st: &AppState) -> Result<Arc<Catalog>, Response> {
    st.store.catalog().await.map_err(|e| {
        tracing::error!(error = ?e, "failed to load catalog");
        error_page(st, StatusCode::SERVICE_UNAVAILABLE, "暫時無法載入文章", "內容來源暫時無法連線,請稍後再試一次。")
    })
}

fn error_page(st: &AppState, code: StatusCode, heading: &str, message: &str) -> Response {
    let mut page = PageMeta::new(&st.cfg, heading, message, "/");
    page.robots = "noindex";
    page.body_class = "page-error";
    let t = ErrorTpl { site: &st.site, page, code: code.as_u16(), heading: heading.into(), message: message.into() };
    let mut res = render(&t, code);
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

fn tag_cloud(cat: &Catalog) -> Vec<(TagLink, usize)> {
    let mut v: Vec<(TagLink, usize)> = cat.tags.iter().map(|(t, ix)| (tag_link(t), ix.len())).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
    v
}

// ---------------------------------------------------------------------------------------------
// pages

#[derive(Deserialize, Default)]
pub struct ListQuery {
    page: Option<String>,
    q: Option<String>,
}

async fn index(State(st): State<Shared>, Query(q): Query<ListQuery>) -> Response {
    let cat = match catalog_or_error(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let per = st.cfg.posts_per_page.max(1);
    let total_pages = cat.posts.len().div_ceil(per).max(1);
    let page_no = match q.page.as_deref().map(str::parse::<usize>) {
        None => 1,
        Some(Ok(n)) if (1..=total_pages).contains(&n) => n,
        Some(_) => return not_found(State(st)).await,
    };
    let posts: Vec<PostCard> = cat.posts.iter().skip((page_no - 1) * per).take(per).map(PostCard::from).collect();
    let path = if page_no == 1 { "/".to_string() } else { format!("/?page={page_no}") };
    let mut page = PageMeta::new(&st.cfg, "", &st.cfg.site_description, &path);
    if page_no > 1 {
        page.title = format!("第 {page_no} 頁|{}", st.cfg.site_name);
    }
    page.json_ld = seo::home_graph(&st.cfg, &cat.posts);
    page.nav = "home";
    page.body_class = "page-home";
    page.preload_avatar = true;
    let pager = Pager {
        page: page_no,
        total_pages,
        next_url: (page_no < total_pages).then(|| format!("/?page={}", page_no + 1)),
        prev_url: (page_no > 1).then(|| if page_no == 2 { "/".to_string() } else { format!("/?page={}", page_no - 1) }),
    };
    let t = IndexTpl { site: &st.site, page, posts, pager, total: cat.posts.len(), tags: tag_cloud(&cat) };
    render(&t, StatusCode::OK)
}

async fn post(State(st): State<Shared>, Path(slug): Path<String>) -> Response {
    let cat = match catalog_or_error(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    if let Some(base) = slug.strip_suffix(".md") {
        return match cat.get(base) {
            Some((_, p)) => text(seo::post_markdown(&st.cfg, p), "text/markdown; charset=utf-8", "public, max-age=300"),
            None => not_found(State(st.clone())).await,
        };
    }
    let Some((idx, p)) = cat.get(&slug) else {
        return not_found(State(st.clone())).await;
    };
    let url = p.url();
    let mut page = PageMeta::new(&st.cfg, &p.title, &p.description, &url);
    page.og_type = "article";
    if let Some(cover) = &p.cover {
        page.og_image = if cover.starts_with("http") { cover.clone() } else { st.cfg.abs(cover) };
        page.og_image_alt = p.title.clone();
    }
    page.json_ld = seo::post_graph(&st.cfg, p, &page.og_image);
    page.published = Some(seo::iso(p.published));
    page.modified = Some(seo::iso(p.modified()));
    page.tags = p.tags.clone();
    page.markdown_alt = Some(format!("{url}.md"));
    page.body_class = "page-post";
    let neighbor = |i: usize| cat.posts.get(i).map(|n| Neighbor { url: n.url(), title: n.title.clone() });
    let t = PostTpl {
        site: &st.site,
        page,
        title: p.title.clone(),
        description: p.description.clone(),
        html: &p.html,
        toc: &p.toc,
        date_iso: seo::iso(p.published),
        date_human: seo::human_date(p.published),
        updated_iso: p.updated.map(seo::iso),
        updated_human: p.updated.map(seo::human_date),
        reading_minutes: p.reading_minutes,
        tags: p.tags.iter().map(|t| tag_link(t)).collect(),
        newer: idx.checked_sub(1).and_then(neighbor),
        older: neighbor(idx + 1),
        markdown_url: format!("{url}.md"),
    };
    render(&t, StatusCode::OK)
}

async fn tags(State(st): State<Shared>) -> Response {
    let cat = match catalog_or_error(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let mut page = PageMeta::new(&st.cfg, "所有標籤", "依主題瀏覽蘋果章魚 MichaelHo 的技術文章標籤。", "/tags");
    page.json_ld = seo::simple_graph(&st.cfg, "CollectionPage", "所有標籤", "/tags", &[("首頁", "/"), ("標籤", "/tags")]);
    page.nav = "tags";
    let t = TagsTpl { site: &st.site, page, tags: tag_cloud(&cat) };
    render(&t, StatusCode::OK)
}

async fn tag(State(st): State<Shared>, Path(tag): Path<String>) -> Response {
    let cat = match catalog_or_error(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let posts = cat.by_tag(&tag);
    if posts.is_empty() {
        return not_found(State(st.clone())).await;
    }
    let path = format!("/tags/{}", seo::urlencode(&tag));
    let heading = format!("標籤:{tag}");
    let mut page = PageMeta::new(&st.cfg, &heading, &format!("所有關於「{tag}」的文章,共 {} 篇。", posts.len()), &path);
    page.json_ld = seo::simple_graph(&st.cfg, "CollectionPage", &heading, &path, &[("首頁", "/"), ("標籤", "/tags"), (tag.as_str(), path.as_str())]);
    page.nav = "tags";
    let t = ListTpl {
        site: &st.site,
        page,
        intro: format!("共 {} 篇文章", posts.len()),
        heading,
        crumb: tag.clone(),
        posts: posts.iter().map(PostCard::from).collect(),
        query: None,
    };
    render(&t, StatusCode::OK)
}

async fn search(State(st): State<Shared>, Query(q): Query<ListQuery>) -> Response {
    let cat = match catalog_or_error(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let query: String = q.q.unwrap_or_default().trim().chars().take(100).collect();
    let posts = cat.search(&query);
    let heading = if query.is_empty() { "搜尋文章".to_string() } else { format!("搜尋:{query}") };
    let mut page = PageMeta::new(&st.cfg, &heading, "搜尋站內文章。", "/search");
    page.robots = "noindex, follow";
    let intro = if query.is_empty() {
        format!("共 {} 篇文章", posts.len())
    } else if posts.is_empty() {
        format!("找不到符合「{query}」的文章,試試其他關鍵字。")
    } else {
        format!("找到 {} 篇符合「{query}」的文章", posts.len())
    };
    let t = ListTpl {
        site: &st.site,
        page,
        heading,
        intro,
        crumb: "搜尋".into(),
        posts: posts.iter().map(PostCard::from).collect(),
        query: Some(query),
    };
    let mut res = render(&t, StatusCode::OK);
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    res
}

async fn about(State(st): State<Shared>) -> Response {
    let cat = match catalog_or_error(&st).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let mut page = PageMeta::new(
        &st.cfg,
        "關於蘋果章魚",
        &format!("認識 {}(蘋果章魚):這個技術部落格的作者。", st.cfg.author_name),
        "/about",
    );
    page.json_ld = seo::about_graph(&st.cfg);
    page.og_type = "profile";
    page.nav = "about";
    page.body_class = "page-about";
    page.preload_avatar = true;
    let t = AboutTpl { site: &st.site, page, html: cat.about.as_ref().map(|a| a.html.as_str()), post_count: cat.posts.len() };
    render(&t, StatusCode::OK)
}

async fn support(State(st): State<Shared>) -> Response {
    // Nothing configured (no SPONSOR_LINKS / CONTACT_EMAIL / CONTACT_URL): the page does not exist.
    let Some(support) = st.site.support.as_ref() else {
        return error_page(&st, StatusCode::NOT_FOUND, "找不到這個頁面", "這個網址沒有對應的內容,可能已被移除或網址有誤。");
    };
    let mut page = PageMeta::new(
        &st.cfg,
        "合作與贊助",
        &format!("與 {}(蘋果章魚)合作技術專案、顧問或寫作,或贊助支持這個技術部落格。", st.cfg.author_name),
        "/support",
    );
    page.json_ld = seo::support_graph(&st.cfg);
    page.body_class = "page-support";
    let t = SupportTpl { site: &st.site, page, support };
    render(&t, StatusCode::OK)
}

async fn not_found(State(st): State<Shared>) -> Response {
    error_page(&st, StatusCode::NOT_FOUND, "找不到這個頁面", "這個網址沒有對應的內容,可能已被移除或網址有誤。")
}

// ---------------------------------------------------------------------------------------------
// machine-readable endpoints

async fn feed(State(st): State<Shared>) -> Response {
    match catalog_or_error(&st).await {
        Ok(cat) => text(seo::atom(&st.cfg, &cat), "application/atom+xml; charset=utf-8", "public, max-age=600"),
        Err(r) => r,
    }
}

async fn sitemap(State(st): State<Shared>) -> Response {
    match catalog_or_error(&st).await {
        Ok(cat) => text(seo::sitemap(&st.cfg, &cat), "application/xml; charset=utf-8", "public, max-age=600"),
        Err(r) => r,
    }
}

async fn robots(State(st): State<Shared>) -> Response {
    text(seo::robots(&st.cfg), "text/plain; charset=utf-8", "public, max-age=86400")
}

async fn llms(State(st): State<Shared>) -> Response {
    match catalog_or_error(&st).await {
        Ok(cat) => text(seo::llms_txt(&st.cfg, &cat), "text/plain; charset=utf-8", "public, max-age=600"),
        Err(r) => r,
    }
}

async fn llms_full(State(st): State<Shared>) -> Response {
    match catalog_or_error(&st).await {
        Ok(cat) => text(seo::llms_full(&st.cfg, &cat), "text/plain; charset=utf-8", "public, max-age=600"),
        Err(r) => r,
    }
}

async fn ads_txt(State(st): State<Shared>) -> Response {
    match &st.cfg.ads {
        Some(a) => {
            let pub_id = a.client.trim_start_matches("ca-");
            text(format!("google.com, {pub_id}, DIRECT, f08c47fec0942fa0\n"), "text/plain; charset=utf-8", "public, max-age=86400")
        }
        None => (StatusCode::NOT_FOUND, "").into_response(),
    }
}

async fn manifest(State(st): State<Shared>) -> Response {
    text(seo::manifest(&st.cfg), "application/manifest+json", "public, max-age=86400")
}

async fn media(State(st): State<Shared>, Path(path): Path<String>, headers: HeaderMap) -> Response {
    if crate::content::source::safe_key(&path).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match st.store.media(&path).await {
        Ok(Some(bytes)) => {
            let etag = format!("\"{:x}\"", fnv(&bytes));
            if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
                return StatusCode::NOT_MODIFIED.into_response();
            }
            (
                [
                    (header::CONTENT_TYPE, assets::content_type(&path).to_string()),
                    (header::CACHE_CONTROL, "public, max-age=86400, stale-while-revalidate=604800".to_string()),
                    (header::ETAG, etag),
                ],
                bytes,
            )
                .into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = ?e, path, "media read failed");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}
