//! 蘋果章魚 MichaelHo 的技術手記 — Axum + htmx blog.
//!
//! Markdown posts live in S3 (or a local folder during development), are rendered to accessible
//! HTML on demand and cached in memory for `CACHE_TTL_SECS`.
pub mod config;
pub mod content;
pub mod web;

use std::sync::Arc;

pub use config::Config;

/// Builds the full application router.
pub async fn build_app(cfg: Config) -> axum::Router {
    let source = content::source::Source::from_config(&cfg.source).await;
    let store = content::Store::new(source, cfg.cache_ttl);
    let state = web::AppState::new(cfg, store);
    web::router(Arc::clone(&state))
}
