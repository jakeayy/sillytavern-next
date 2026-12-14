mod auth;
mod card;
mod chub;
mod db;
mod error;
mod generate;
mod routes;
mod static_files;
mod sync;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post, put};
use axum::{Router, middleware};
use tower_http::compression::CompressionLayer;

pub struct Config {
    pub host: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub password_hash: Option<String>,
    pub no_auth: bool,
    pub trust_proxy: bool,
    pub secure_cookies: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub db: db::Db,
    pub cfg: Arc<Config>,
    pub http: reqwest::Client,
    pub limiter: Arc<auth::Limiter>,
    pub sync: Arc<sync::Codes>,
}

fn env_bool(k: &str) -> bool {
    matches!(
        std::env::var(k).unwrap_or_default().to_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn load_config() -> anyhow::Result<Config> {
    let password_hash = match std::env::var("STN_PASSWORD") {
        Ok(p) if !p.is_empty() => {
            Some(auth::hash_password(&p).map_err(|e| anyhow::anyhow!("{e:?}"))?)
        }
        _ => None,
    };
    Ok(Config {
        host: std::env::var("STN_HOST").unwrap_or_else(|_| "0.0.0.0".into()),
        port: std::env::var("STN_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(8000),
        data_dir: std::env::var("STN_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("data")),
        password_hash,
        no_auth: env_bool("STN_NO_AUTH"),
        trust_proxy: env_bool("STN_TRUST_PROXY"),
        secure_cookies: env_bool("STN_SECURE_COOKIES"),
    })
}

/// `stnext healthcheck` exits 0 when the local server answers; used by Docker.
async fn healthcheck() -> anyhow::Result<()> {
    let port = std::env::var("STN_PORT").unwrap_or_else(|_| "8000".into());
    let res = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(4))
        .build()?
        .get(format!("http://127.0.0.1:{port}/api/auth/status"))
        .send()
        .await?;
    anyhow::ensure!(res.status().is_success(), "status {}", res.status());
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "stnext=info,tower_http=warn".into()),
        )
        .init();

    let cfg = load_config()?;
    std::fs::create_dir_all(&cfg.data_dir)?;
    let db = db::Db::open(&cfg.data_dir.join("stnext.db"))?;
    let http = reqwest::Client::builder()
        .user_agent(concat!("SillyTavern-Next/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .build()?;

    if cfg.no_auth {
        tracing::warn!(
            "authentication disabled (STN_NO_AUTH); do not expose this instance publicly"
        );
    }

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;
    let state = AppState {
        db,
        cfg: Arc::new(cfg),
        http,
        limiter: Arc::new(auth::Limiter::default()),
        sync: Arc::new(sync::Codes::default()),
    };

    let protected = Router::new()
        .route(
            "/docs/{kind}",
            get(routes::list_docs).post(routes::create_doc),
        )
        .route(
            "/docs/{kind}/{id}",
            get(routes::get_doc)
                .put(routes::put_doc)
                .delete(routes::delete_doc),
        )
        .route("/chats", get(routes::list_chats))
        .route(
            "/chats/{id}/messages",
            get(routes::get_messages).put(routes::replace_messages),
        )
        .route(
            "/chats/{id}/messages/{mid}",
            put(routes::put_message).delete(routes::delete_message),
        )
        .route("/blobs", post(routes::upload_blob))
        .route("/characters/import", post(routes::import_character))
        .route("/characters/{id}/export.png", get(routes::export_png))
        .route("/characters/{id}/export.json", get(routes::export_json))
        .route("/connections/{id}/models", get(generate::models))
        .route("/generate", post(generate::generate))
        .route("/chub/search", get(chub::search))
        .route("/chub/import", post(chub::import))
        .route("/sync/code", post(sync::new_code))
        .route("/sync/run", post(sync::run))
        .route("/backup", get(sync::backup).post(sync::restore))
        .route("/auth/password", post(auth::change_password))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));

    let public = Router::new()
        .route("/auth/status", get(auth::status))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/sync/link", post(sync::link))
        .route("/sync/remote/exchange/{code}", post(sync::remote_exchange))
        .route("/sync/remote/push/{code}", post(sync::remote_push))
        // Blobs are content-addressed and needed by <img> tags.
        .route("/blobs/{id}", get(routes::get_blob));

    let app = Router::new()
        .nest("/api", protected.merge(public))
        .fallback(static_files::serve)
        .layer(DefaultBodyLimit::max(1024 * 1024 * 1024))
        .layer(CompressionLayer::new())
        .with_state(state);

    tracing::info!("listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
