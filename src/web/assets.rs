//! Static files embedded at compile time (see build.rs). Text assets are pre-compressed
//! (`.br`, `.gz`) by `web/build.mjs`, so Lambda never spends CPU compressing them.
use axum::{
    extract::Path,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

pub struct EmbeddedFile {
    pub name: &'static str,
    pub bytes: &'static [u8],
    pub hash: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub fn get(name: &str) -> Option<&'static EmbeddedFile> {
    FILES.iter().find(|f| f.name == name)
}

/// `/static/app.js?v=1a2b3c4d` — long-lived immutable caching with content-hash busting.
pub fn url(name: &str) -> String {
    match get(name) {
        Some(f) => format!("/static/{}?v={}", f.name, f.hash),
        None => format!("/static/{name}"),
    }
}

pub fn text(name: &str) -> &'static str {
    get(name).and_then(|f| std::str::from_utf8(f.bytes).ok()).unwrap_or("")
}

/// The inline pre-paint script and its CSP hash.
pub static HEAD_SCRIPT: LazyLock<(&'static str, String)> = LazyLock::new(|| {
    let s = text("head.js");
    (s, csp_hash(s))
});

pub fn csp_hash(s: &str) -> String {
    use base64::Engine;
    let digest = Sha256::digest(s.as_bytes());
    format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(digest))
}

pub fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "json" | "webmanifest" => "application/manifest+json",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn accepts(headers: &HeaderMap, enc: &str) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|v| {
            let mut parts = v.trim().split(';');
            parts.next().map(str::trim) == Some(enc)
                && !parts.any(|p| p.trim().replace(' ', "") == "q=0")
        })
}

pub fn serve(name: &str, headers: &HeaderMap, immutable: bool) -> Response {
    if name.ends_with(".br") || name.ends_with(".gz") || name == "head.js" || name == "styles.css" {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(file) = get(name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let etag = format!("\"{}\"", file.hash);
    let cache = if immutable { "public, max-age=31536000, immutable" } else { "public, max-age=86400" };
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag), (header::CACHE_CONTROL, cache.to_string())]).into_response();
    }
    let mut body = file.bytes;
    let mut encoding = None;
    for (enc, ext) in [("br", "br"), ("gzip", "gz")] {
        if accepts(headers, enc) {
            if let Some(c) = get(&format!("{name}.{ext}")) {
                body = c.bytes;
                encoding = Some(enc);
                break;
            }
        }
    }
    let mut res = body.into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type(name)));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    if let Some(enc) = encoding {
        h.insert(header::CONTENT_ENCODING, HeaderValue::from_static(enc));
    }
    if get(&format!("{name}.br")).is_some() {
        h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    }
    res
}

pub async fn static_file(Path(name): Path<String>, headers: HeaderMap) -> Response {
    serve(&name, &headers, true)
}
