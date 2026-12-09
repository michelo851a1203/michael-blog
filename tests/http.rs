//! End-to-end HTTP tests against the real router with fixture content.
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use blog::{Config, build_app};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn app() -> Router {
    build_app(Config::for_tests(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))).await
}

async fn get(path: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    get_with(path, &[]).await
}

async fn get_with(path: &str, headers: &[(&str, &str)]) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut req = Request::builder().uri(path);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = app().await.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&bytes).into_owned())
}

fn count(h: &str, needle: &str) -> usize {
    h.matches(needle).count()
}

#[tokio::test]
async fn home_lists_published_posts_with_seo() {
    let (s, h, body) = get("/").await;
    assert_eq!(s, StatusCode::OK);
    assert!(h[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html"));
    assert!(h.contains_key(header::CONTENT_SECURITY_POLICY));
    assert!(h.contains_key(header::STRICT_TRANSPORT_SECURITY));
    assert!(body.contains("<html lang=\"zh-Hant-TW\""));
    assert!(body.contains("<title>蘋果章魚 MichaelHo 的技術手記</title>"));
    assert!(body.contains("rel=\"canonical\" href=\"https://blog.example.com/\""));
    assert!(body.contains("用 Rust + Axum 在 AWS Lambda 上打造部落格"));
    assert!(!body.contains("草稿範例"), "drafts must be hidden");
    assert_eq!(count(&body, "<h1"), 1, "exactly one h1");
    assert!(body.contains("class=\"skip-link\" href=\"#main\""));
    assert!(body.contains("\"@type\":\"Blog\""));
    assert!(body.contains("aria-current=\"page\">文章"));
    // Every <img> has alt text and explicit dimensions (no CLS).
    for img in body.split("<img").skip(1) {
        let tag = &img[..img.find('>').unwrap()];
        assert!(tag.contains("alt="), "img without alt: {tag}");
        assert!(tag.contains("width=") && tag.contains("height="), "img without size: {tag}");
    }
}

#[tokio::test]
async fn csp_hash_matches_inline_script() {
    let (_, h, body) = get("/").await;
    let csp = h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().to_string();
    let start = body.find("<script>").unwrap() + 8;
    let end = start + body[start..].find("</script>").unwrap();
    let inline = &body[start..end];
    assert!(csp.contains(&blog::web::assets::csp_hash(inline)), "CSP must allow the inline head script");
    assert!(!csp.contains("'unsafe-inline'; img") || csp.contains("style-src 'self' 'unsafe-inline'"));
    assert!(csp.contains("script-src 'self' 'sha256-"));
}

#[tokio::test]
async fn post_page_renders_markdown_and_structured_data() {
    let (s, _, body) = get("/posts/hello-rust-lambda-blog").await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("<h1 class=\"post-title\" id=\"post-title\" tabindex=\"-1\">用 Rust + Axum 在 AWS Lambda 上打造部落格</h1>"));
    assert!(body.contains("從 S3 讀取 Markdown、伺服器端語法高亮"), "description from `description :`");
    assert!(body.contains("class=\"code-block\""));
    assert!(body.contains("hl-keyword") || body.contains("hl-storage"));
    assert!(body.contains("\"@type\":\"BlogPosting\""));
    assert!(body.contains("\"@type\":\"BreadcrumbList\""));
    assert!(body.contains("property=\"og:type\" content=\"article\""));
    assert!(body.contains("og:image\" content=\"https://blog.example.com/media/blog-cover.webp\""));
    assert!(body.contains("type=\"text/markdown\""));
    assert!(body.contains("aria-label=\"文章目錄\""));
    assert!(body.contains("rel=\"prev\""), "older neighbour link");
    assert_eq!(count(&body, "<h1"), 1);
    // JSON-LD must be valid JSON.
    let start = body.find("application/ld+json\">").unwrap() + 21;
    let end = start + body[start..].find("</script>").unwrap();
    let v: serde_json::Value = serde_json::from_str(&body[start..end]).expect("valid JSON-LD");
    assert_eq!(v["@graph"][0]["headline"], "用 Rust + Axum 在 AWS Lambda 上打造部落格");
}

#[tokio::test]
async fn markdown_alternate_for_answer_engines() {
    let (s, h, body) = get("/posts/htmx-accessibility.md").await;
    assert_eq!(s, StatusCode::OK);
    assert!(h[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/markdown"));
    assert!(body.starts_with("---\ntitle: htmx 也能做到無障礙"));
    assert!(body.contains("url: https://blog.example.com/posts/htmx-accessibility"));
}

#[tokio::test]
async fn not_found_and_drafts() {
    for p in ["/posts/nope", "/posts/draft-example", "/tags/nope", "/does/not/exist", "/?page=99", "/?page=abc"] {
        let (s, h, body) = get(p).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{p}");
        assert!(body.contains("找不到這個頁面"));
        assert_eq!(h[header::CACHE_CONTROL], "no-store");
        assert!(body.contains("name=\"robots\" content=\"noindex\""));
    }
}

#[tokio::test]
async fn tags_and_search() {
    let (s, _, body) = get("/tags").await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("href=\"/tags/aws\""));
    let (s, _, body) = get("/tags/aws").await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("共 2 篇文章"));
    let (s, _, body) = get("/search?q=voiceover").await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("找到 1 篇符合「voiceover」的文章"));
    assert!(body.contains("noindex"));
    let (_, _, body) = get("/search?q=%3Cscript%3E").await;
    assert!(!body.contains("「<script>」") && !body.contains("value=\"<script>"), "query is escaped");
}

#[tokio::test]
async fn about_page_uses_pages_about_md() {
    let (s, _, body) = get("/about").await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("這是測試用的關於頁"));
    assert!(body.contains("\"@type\":\"ProfilePage\""));
}

#[tokio::test]
async fn machine_readable_endpoints() {
    let (s, h, body) = get("/sitemap.xml").await;
    assert_eq!(s, StatusCode::OK);
    assert!(h[header::CONTENT_TYPE].to_str().unwrap().contains("xml"));
    assert!(body.contains("<loc>https://blog.example.com/posts/hello-rust-lambda-blog</loc>"));
    assert!(!body.contains("draft-example"));
    let (_, _, body) = get("/feed.xml").await;
    assert!(body.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\""));
    assert!(body.contains("src=&quot;https://blog.example.com/media/blog-cover.webp"), "absolute urls in feed");
    let (_, _, body) = get("/robots.txt").await;
    assert!(body.contains("Sitemap: https://blog.example.com/sitemap.xml"));
    assert!(body.contains("User-agent: GPTBot"));
    let (_, _, body) = get("/llms.txt").await;
    assert!(body.starts_with("# 蘋果章魚 MichaelHo 的技術手記"));
    assert!(body.contains("(https://blog.example.com/posts/hello-rust-lambda-blog.md)"));
    let (_, _, body) = get("/llms-full.txt").await;
    assert!(body.contains("檢查清單"));
    let (s, _, body) = get("/manifest.webmanifest").await;
    assert_eq!(s, StatusCode::OK);
    serde_json::from_str::<serde_json::Value>(&body).unwrap();
    let (s, _, _) = get("/ads.txt").await;
    assert_eq!(s, StatusCode::NOT_FOUND, "no ads configured");
    let (s, _, body) = get("/healthz").await;
    assert_eq!((s, body.as_str()), (StatusCode::OK, "ok"));
}

#[tokio::test]
async fn static_assets_are_precompressed_and_immutable() {
    let (s, h, _) = get_with("/static/app.js", &[("accept-encoding", "gzip, br")]).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_ENCODING], "br");
    assert!(h[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
    let etag = h[header::ETAG].to_str().unwrap().to_string();
    let (s, _, _) = get_with("/static/app.js", &[("if-none-match", &etag)]).await;
    assert_eq!(s, StatusCode::NOT_MODIFIED);
    let (_, h, _) = get_with("/static/app.js", &[("accept-encoding", "gzip")]).await;
    assert_eq!(h[header::CONTENT_ENCODING], "gzip");
    let (_, h, _) = get("/static/app.js").await;
    assert!(h.get(header::CONTENT_ENCODING).is_none());
    let (s, h, _) = get("/static/avatar-192.avif").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_TYPE], "image/avif");
    for p in ["/static/app.js.br", "/static/head.js", "/static/../Cargo.toml", "/static/nope.js"] {
        assert_eq!(get(p).await.0, StatusCode::NOT_FOUND, "{p}");
    }
}

#[tokio::test]
async fn html_is_compressed_dynamically() {
    let (_, h, _) = get_with("/", &[("accept-encoding", "br")]).await;
    assert_eq!(h[header::CONTENT_ENCODING], "br");
}

#[tokio::test]
async fn media_served_from_content_source() {
    let (s, h, body) = get("/media/blog-cover.webp").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_TYPE], "image/webp");
    assert!(!body.is_empty());
    assert_eq!(get("/media/../posts/htmx-accessibility.md").await.0, StatusCode::NOT_FOUND);
    assert_eq!(get("/media/missing.png").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn htmx_load_more_pagination() {
    let mut cfg = Config::for_tests(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"));
    cfg.posts_per_page = 2;
    let app = build_app(cfg).await;
    let res = app.clone().oneshot(Request::get("/").body(Body::empty()).unwrap()).await.unwrap();
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert_eq!(count(&body, "class=\"post-card\""), 2);
    assert!(body.contains("hx-get=\"/?page=2\""));
    let res = app.oneshot(Request::get("/?page=2").body(Body::empty()).unwrap()).await.unwrap();
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert_eq!(count(&body, "class=\"post-card\""), 1);
    assert!(!body.contains("載入更多文章"));
    assert!(body.contains("<title>第 2 頁|"));
}

#[tokio::test]
async fn adsense_slots_csp_and_ads_txt_when_configured() {
    let mut cfg = Config::for_tests(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"));
    cfg.ads = Some(blog::config::AdsConfig {
        client: "ca-pub-1234567890123456".into(),
        slot_article: Some("111".into()),
        slot_list: Some("222".into()),
    });
    let app = build_app(cfg).await;
    let res = app.clone().oneshot(Request::get("/posts/htmx-accessibility").body(Body::empty()).unwrap()).await.unwrap();
    let csp = res.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap().to_string();
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(body.contains("data-ad-client=\"ca-pub-1234567890123456\" data-ad-slot=\"111\""));
    assert!(body.contains("aria-label=\"贊助廣告\""));
    // The AdSense script is lazy-loaded by app.js, never render-blocking in the HTML.
    assert!(!body.contains("adsbygoogle.js"));
    assert!(csp.contains("https://pagead2.googlesyndication.com"));
    let res = app.oneshot(Request::get("/ads.txt").body(Body::empty()).unwrap()).await.unwrap();
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert_eq!(body, "google.com, pub-1234567890123456, DIRECT, f08c47fec0942fa0\n");
}

#[tokio::test]
async fn support_page_hidden_when_not_configured() {
    let (s, _, _) = get("/support").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, _, post) = get("/posts/htmx-accessibility").await;
    assert!(!post.contains("class=\"support-cta\""));
    assert!(!post.contains("href=\"/support\""));
    let (_, _, sitemap) = get("/sitemap.xml").await;
    assert!(!sitemap.contains("/support"));
}

#[tokio::test]
async fn support_page_and_post_cta_when_configured() {
    let mut cfg = Config::for_tests(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"));
    cfg.sponsor_links = blog::config::parse_links(
        "Buy Me a Coffee=https://buymeacoffee.com/x, Portaly=https://portaly.cc/x, Evil=javascript:alert(1)",
    );
    cfg.contact_email = Some("hello@example.com".into());
    let app = build_app(cfg).await;
    let fetch = |path: &'static str| {
        let app = app.clone();
        async move {
            let res = app.oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
            let s = res.status();
            (s, String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap())
        }
    };

    let (s, body) = fetch("/support").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(count(&body, "<h1"), 1);
    assert!(body.contains("href=\"mailto:hello@example.com?subject="));
    assert!(body.contains("href=\"https://buymeacoffee.com/x\""));
    assert!(body.contains("透過 Portaly 贊助"));
    assert!(!body.contains("javascript:"), "non-http(s) links are dropped");
    assert!(body.contains("\"@type\":\"ContactPage\""));
    assert!(!body.contains("填寫合作表單"), "no CONTACT_URL configured");

    let (_, post) = fetch("/posts/htmx-accessibility").await;
    assert!(post.contains("class=\"support-cta\""));
    assert!(post.contains("aria-labelledby=\"support-cta-heading\""));
    assert!(post.contains("透過 Buy Me a Coffee 贊助"));
    assert!(post.contains("href=\"/support#work\""));
    // No third-party script or iframe for sponsorship: the links are plain anchors.
    assert!(!post.contains("buymeacoffee.com/widget") && !post.contains("<iframe"));

    let (_, sitemap) = fetch("/sitemap.xml").await;
    assert!(sitemap.contains("https://blog.example.com/support"));
    let (_, llms) = fetch("/llms.txt").await;
    assert!(llms.contains("合作與贊助"));
}
