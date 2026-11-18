use blog::{Config, build_app};

#[tokio::main]
async fn main() -> Result<(), lambda_http::Error> {
    let on_lambda = std::env::var("AWS_LAMBDA_RUNTIME_API").is_ok();
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,aws=warn".into());
    if on_lambda {
        // CloudWatch: JSON lines, no ANSI colours, no timestamps (Lambda adds them).
        tracing_subscriber::fmt().json().with_env_filter(filter).with_ansi(false).without_time().init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }

    let cfg = Config::from_env();
    tracing::info!(site = %cfg.site_url, source = ?cfg.source, ttl = ?cfg.cache_ttl, ads = cfg.ads.is_some(), "starting");
    let app = build_app(cfg).await;

    if on_lambda {
        // API Gateway (HTTP API / REST) and Lambda Function URLs are all handled by lambda_http.
        lambda_http::run(app).await
    } else {
        let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3000);
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
        let listener = tokio::net::TcpListener::bind(addr).await?;
        tracing::info!("listening on http://localhost:{port}");
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        Ok(())
    }
}
