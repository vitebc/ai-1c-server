mod api;
mod auth;
mod db;
mod log_buffer;
mod mcp;
mod opencode;
mod updater;
mod watcher;
mod web;

use std::sync::Arc;
use axum::http::{StatusCode, Uri};
use axum::response::IntoResponse;
use axum::extract::DefaultBodyLimit;
use clap::{Parser, Subcommand};
use std::path::Path;
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

extern crate rusqlite;

/// sd_notify WATCHDOG=1 без внешних кристаллов: unix-сокет из NOTIFY_SOCKET.
fn nix_sys_notify() -> Result<(), String> {
    use std::os::unix::net::UnixDatagram;
    let sock = std::env::var("NOTIFY_SOCKET").map_err(|e| e.to_string())?;
    let path = if let Some(n) = sock.strip_prefix('@') {
        // abstract namespace: '@' → NUL.
        format!("\0{n}")
    } else {
        sock
    };
    let sock = UnixDatagram::unbound().map_err(|e| e.to_string())?;
    sock.send_to(b"WATCHDOG=1", &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Пинги WATCHDOG=1 на отдельном OS-потоке (не спавним задачу в рантайм —
/// под systemd она не выполнялась, а tokio::spawn молча падал).
fn spawn_watchdog_pinger() {
    let sock = match std::env::var("NOTIFY_SOCKET") {
        Ok(v) => v,
        Err(_) => return,
    };
    tracing::info!("watchdog pinger: NOTIFY_SOCKET={sock}");
    std::thread::Builder::new()
        .name("wd-ping".into())
        .spawn(move || loop {
            match nix_sys_notify() {
                Ok(()) => tracing::debug!("sd_notify WATCHDOG=1 ok"),
                Err(e) => tracing::warn!("sd_notify failed: {e}"),
            }
            std::thread::sleep(std::time::Duration::from_secs(20));
        })
        .ok();
}

#[derive(Parser, Debug)]
#[command(name = "ai-1c-server", about = "AI 1C Enterprise Server")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    #[arg(long, default_value = "/data/mini-ai-1c")]
    data_dir: String,

    #[arg(long, default_value_t = 9224)]
    http_port: u16,

    #[arg(long)]
    admin_dir: Option<String>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Migrate,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let log_buffer = log_buffer::LogBuffer::new(1000);
    {
        use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
        let filter =
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
        tracing_subscriber::registry()
            .with(tracing_subscriber::fmt::layer())
            .with(filter)
            .with(log_buffer.layer::<tracing_subscriber::Registry>())
            .init();
    }

    let cli = Cli::parse();

    match &cli.command {
        Some(Commands::Migrate) => {
            let db = db::Database::open(Path::new(&cli.data_dir))?;
            db.run_migrations()?;
            tracing::info!("Migrations applied");
        }
        None => {
            let db = Arc::new(Mutex::new(db::Database::open(Path::new(&cli.data_dir))?));
            db.lock().await.run_migrations()?;

            // Подключить SQLite к логгеру для персистентного хранения логов.
            {
                let guard = db.lock().await;
                log_buffer.attach_db(rusqlite::Connection::open(&Path::new(&cli.data_dir).join("db.sqlite"))?);
            }

            // Bearer auth: reuse stored token or generate a new one (printed once).
            {
                let guard = db.lock().await;
                if let Some(token) = auth::ensure_token(&guard)? {
                    tracing::warn!("Generated new API token (shown once): {token}");
                }
                auth::ensure_jwt_secret(&guard)?;
                if let Some(password) = auth::ensure_admin(&guard)? {
                    tracing::warn!("Created initial admin user 'admin' with password (shown once): {password}");
                }
                if auth::is_auth_required(&guard) {
                    tracing::info!(
                        "MCP token auth is ON — machine clients pass 'Authorization: Bearer <token>' for /api/mcp*; admin UI always requires login/password"
                    );
                } else {
                    tracing::warn!(
                        "MCP token auth is OFF (server_settings auth_required=0) — /api/mcp* open to LAN; admin UI still requires login/password"
                    );
                }
            }

            let mcp_manager = Arc::new(mcp::McpManager::new());
            let bsl_ls = Arc::new(mcp::BslLsManager::new(&cli.data_dir));
            {
                let guard = db.lock().await;
                bsl_ls.load_config(&*guard, &cli.data_dir).await;
            }

            let state = Arc::new(api::AppState {
                db,
                mcp: mcp_manager,
                bsl_ls,
                logs: log_buffer.clone(),
                data_dir: cli.data_dir.clone(),
                reindex_jobs: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
                login_limits: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            });

            // (Re)build auto `search-*` rows from config_profiles, then start all.
            crate::api::admin::search_sync::resync_search_servers(&state).await;
            state.mcp.load_from_db(&state.db).await;

            // Шлюз OpenCode: listener :9020 (прокси API/SSE + RLS-мост).
            tokio::spawn(opencode::spawn(state.clone()));

            // Backfill привязок сессий из opencode_requests (история до миграции 022).
            {
                let db = state.db.lock().await;
                crate::opencode::gateway::backfill_session_bindings(&db);
            }

            // Фоновая агрегация сообщений/MCP-вызовов сессий для /stats (миграция 023):
            // раз в 5 мин обновляет сессии, у которых изменился time.updated.
            crate::opencode::stats::spawn_msg_stats_refresher(state.clone());

            // Фоновая задача: ротация логов (удаление записей старше 7 дней) раз в сутки.
            {
                let logs = log_buffer.clone();
                tokio::spawn(async move {
                    loop {
                        tokio::time::sleep(tokio::time::Duration::from_secs(86400)).await; // 24 часа
                        match logs.rotate(7) {
                            Ok(deleted) if deleted > 0 => {
                                tracing::info!("Log rotation: deleted {} old entries (>7 days)", deleted);
                            }
                            Ok(_) => {}
                            Err(e) => tracing::warn!("Log rotation failed: {}", e),
                        }
                    }
                });
            }

            // Тело запроса до 1 ГБ: загрузка инсталляторов приложения (MSI/AppImage).
            let mut app = api::routes(state.clone())
                .layer(DefaultBodyLimit::max(1024 * 1024 * 1024))
                .layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    crate::auth::bearer_auth,
                ))
                .layer(CorsLayer::permissive());

            // Статические ассеты Scalar (вшиты в бинарник, публичные).
            // Добавляем ДО условия admin_dir, чтобы работали всегда.
            app = app
                .route(
                    "/assets/docs/scalar.css",
                    axum::routing::get(crate::api::scalar_css),
                )
                .route(
                    "/assets/docs/scalar.js",
                    axum::routing::get(crate::api::scalar_js),
                );

            if let Some(admin_dir) = &cli.admin_dir {
                // Static assets + SPA fallback: /assets/* served as files,
                // every other non-API path gets index.html with 200 so
                // direct navigation / refresh on client routes works.
                // Unknown /api/* stays 404 (see api routes).
                let assets_dir = ServeDir::new(format!("{admin_dir}/assets"));
                let index_path = format!("{admin_dir}/index.html");
                let download_path = format!("{admin_dir}/download.html");
                let icon_path = format!("{admin_dir}/icon.png");
                app = app
                    .nest_service("/assets", assets_dir)
                    // Страница скачивания (public/download.html).
                    .route(
                        "/download.html",
                        axum::routing::get(move || {
                            let download_path = download_path.clone();
                            async move {
                                match tokio::fs::read(&download_path).await {
                                    Ok(bytes) => (
                                        StatusCode::OK,
                                        [("content-type", "text/html; charset=utf-8")],
                                        bytes,
                                    )
                                        .into_response(),
                                    Err(_) => (StatusCode::NOT_FOUND, "Not found").into_response(),
                                }
                            }
                        }),
                    )
                    // Иконка приложения (public/icon.png) — для страницы скачивания и favicon.
                    .route(
                        "/icon.png",
                        axum::routing::get(move || {
                            let icon_path = icon_path.clone();
                            async move {
                                match tokio::fs::read(&icon_path).await {
                                    Ok(bytes) => (
                                        StatusCode::OK,
                                        [("content-type", "image/png")],
                                        bytes,
                                    )
                                        .into_response(),
                                    Err(_) => (StatusCode::NOT_FOUND, "Not found").into_response(),
                                }
                            }
                        }),
                    )
                    .fallback(move |uri: Uri| {
                        let index_path = index_path.clone();
                        async move {
                            let path = uri.path();
                            if path.starts_with("/api/") || path == "/health" {
                                return (StatusCode::NOT_FOUND, "Not found").into_response();
                            }
                            match tokio::fs::read(&index_path).await {
                                Ok(bytes) => (
                                    StatusCode::OK,
                                    [("content-type", "text/html; charset=utf-8")],
                                    bytes,
                                )
                                    .into_response(),
                                Err(_) => {
                                    (StatusCode::NOT_FOUND, "Not found").into_response()
                                }
                            }
                        }
                    });
            }

            let addr = format!("0.0.0.0:{}", cli.http_port);
            tracing::info!("Listening on http://{}", addr);

            // systemd watchdog (WatchdogSec=60): сервис без sd_notify-пингов
            // убивается за 60с даже при живом /health. Пингуем каждые 20с на
            // отдельном OS-потоке — spawn_blocking под systemd не отрабатывал.
            spawn_watchdog_pinger();

            let listener = tokio::net::TcpListener::bind(&addr).await?;
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await?;
        }
    }

    Ok(())
}
