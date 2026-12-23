use std::collections::HashMap;
use std::sync::Arc;
use axum::{Router, http::StatusCode, response::IntoResponse, routing::{any, get}, extract::Query};
use serde::Serialize;
use tokio::sync::Mutex;

use crate::db::Database;
use crate::log_buffer::LogBuffer;
use crate::mcp::{BslLsManager, McpManager};

pub(crate) mod admin;
mod mcp;
mod mcp_http;
mod mcp_skills;

/// Background full-reindex job (progress polled by Admin UI).
#[derive(Debug, Clone, Serialize)]
pub struct ReindexJob {
    pub job_id: String,
    pub server_id: String,
    pub server_name: String,
    /// running | done | error
    pub state: String,
    pub progress: u8,
    pub message: String,
    pub roots: Vec<String>,
    pub neighbors: Vec<String>,
    pub deleted: Vec<String>,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

pub struct AppState {
    pub db: Arc<Mutex<Database>>,
    pub mcp: Arc<McpManager>,
    pub bsl_ls: Arc<BslLsManager>,
    pub logs: LogBuffer,
    pub data_dir: String,
    pub reindex_jobs: Arc<std::sync::Mutex<HashMap<String, ReindexJob>>>,
    pub login_limits: Arc<std::sync::Mutex<HashMap<String, crate::auth::LoginAttempt>>>,
}

async fn health() -> &'static str {
    "OK"
}

async fn api_404() -> (StatusCode, &'static str) {
    (StatusCode::NOT_FOUND, "Not found")
}

pub fn routes(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/mcp", get(mcp_http::mcp_list))
        .route("/api/mcp/{server_id}", get(mcp_http::server_sse).post(mcp_http::server_rpc))
        .route("/api/mcp/{server_id}/mcp", get(mcp_http::server_sse).post(mcp_http::server_rpc))
        .route("/api/mcp/{server_id}/tools", get(mcp_http::server_tools))
        .route("/api/mcp-aggregated/mcp", get(mcp_http::aggregated_sse).post(mcp_http::aggregated_rpc))
        .route("/api/mcp-aggregated/tools", get(mcp_http::aggregated_tools))
        .route("/api/mcp-skills/rpc", get(mcp_skills::sse_handler).post(mcp_skills::handle_mcp_skills))
        // Базы 1С (публикации): публичный список только включённых (без JWT).
        .route("/api/bases", get(admin::bases_published::public_list))
        // Страница скачивания: публичный JSON последнего релиза (без JWT).
        // HTML-страница /download.html вешается в main.rs (нужен admin_dir).
        .route(
            "/api/download",
            axum::routing::get(|axum::extract::State(state): axum::extract::State<Arc<AppState>>| {
                crate::updater::download_page(state)
            }),
        )
        // Баг-репорты из приложения: публичный приём без JWT (как heartbeat),
        // дублирует маршрут шлюза :9020 — клиент ходит на любой из инстансов.
        .route(
            "/api/bug-reports",
            axum::routing::post(|axum::extract::State(state): axum::extract::State<Arc<AppState>>, axum::Json(body): axum::Json<crate::updater::BugReportBody>| {
                crate::updater::create_bug_report(state, body)
            }),
        )
        .nest("/api/admin", admin::routes())
        // OpenAPI документация: Swagger UI, спецификация, markdown.
        // Публичные маршруты (без JWT), открываются в браузере.
        .route("/api/docs", get(api_docs_html))
        .route("/api/openapi.json", get(api_openapi_json))
        .route("/api/openapi.yaml", get(api_openapi_yaml))
        // Старый эндпоинт для совместимости: markdown по умолчанию, ?format=json.
        .route("/api/api-map", get(api_map))
        // Catch-all AFTER specific routes: unknown /api/* stays 404
        // instead of falling through to the SPA index.html.
        .route("/api/{*rest}", any(api_404))
        .with_state(state)
}

// ============================================================================
// OpenAPI документация (Swagger UI + спецификация)
// ============================================================================

/// Спецификация OpenAPI 3.1 (JSON), вшитая в бинарник.
const OPENAPI_JSON: &str = include_str!("../../openapi.json");

/// Спецификация OpenAPI 3.1 (YAML), вшитая в бинарник.
const OPENAPI_YAML: &str = include_str!("../../docs/openapi.yaml");

/// Swagger UI HTML-страница, вшитая в бинарник.
const SWAGGER_UI_HTML: &str = include_str!("../../assets/docs/swagger-ui.html");

/// Swagger UI CSS, вшитый в бинарник.
const SWAGGER_UI_CSS: &[u8] = include_bytes!("../../assets/docs/swagger-ui.css");

/// Swagger UI JS bundle, вшитый в бинарник.
const SWAGGER_UI_JS: &[u8] = include_bytes!("../../assets/docs/swagger-ui-bundle.js");

/// Swagger UI standalone preset, вшитый в бинарник.
const SWAGGER_UI_PRESET_JS: &[u8] = include_bytes!("../../assets/docs/swagger-ui-standalone-preset.js");

/// Полная карта API (markdown), вшитая в бинарник.
const API_MAP_MD: &str = include_str!("../../API_MAP.md");

/// Старый JSON-формат карты API (для совместимости с ?format=json).
const API_MAP_JSON: &str = include_str!("../../openapi.json");

/// GET /api/docs — HTML-страница Swagger UI.
async fn api_docs_html() -> axum::response::Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        SWAGGER_UI_HTML,
    )
        .into_response()
}

/// GET /api/openapi.json — спецификация OpenAPI 3.1 (JSON).
async fn api_openapi_json() -> axum::response::Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/json; charset=utf-8")],
        OPENAPI_JSON,
    )
        .into_response()
}

/// GET /api/openapi.yaml — спецификация OpenAPI 3.1 (YAML).
async fn api_openapi_yaml() -> axum::response::Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/yaml; charset=utf-8")],
        OPENAPI_YAML,
    )
        .into_response()
}

/// GET /api/api-map — карта API (markdown по умолчанию, ?format=json для JSON).
/// Обратная совместимость со старым эндпоинтом.
async fn api_map(Query(q): Query<HashMap<String, String>>) -> axum::response::Response {
    let format = q.get("format").map(|s| s.to_ascii_lowercase());
    match format.as_deref() {
        Some("json") => (
            StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "application/json; charset=utf-8")],
            API_MAP_JSON,
        )
            .into_response(),
        _ => (
            StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
            API_MAP_MD,
        )
            .into_response(),
    }
}

/// GET /assets/docs/swagger-ui.css — CSS для Swagger UI.
pub async fn swagger_ui_css() -> axum::response::Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8")],
        SWAGGER_UI_CSS,
    )
        .into_response()
}

/// GET /assets/docs/swagger-ui-bundle.js — JS bundle для Swagger UI.
pub async fn swagger_ui_js() -> axum::response::Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        SWAGGER_UI_JS,
    )
        .into_response()
}

/// GET /assets/docs/swagger-ui-standalone-preset.js — preset для Swagger UI.
pub async fn swagger_ui_preset_js() -> axum::response::Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        SWAGGER_UI_PRESET_JS,
    )
        .into_response()
}
