use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tracing::Level;

use super::AppState;
use crate::log_buffer::LogEntry;

pub mod agent_audit;
pub mod agent_backend;
pub mod agent_files;
pub mod app;
pub mod bases_published;
pub mod bug_reports;
mod bsl_ls;
mod client_versions;
mod clients;
mod configs;
mod fs;
pub mod knowledge_rag;
mod mcp_servers;
pub mod model_providers;
pub(crate) mod search_sync;
mod settings;
pub mod skills;
mod users;

#[derive(Debug)]
pub struct NotFound;

impl IntoResponse for NotFound {
    fn into_response(self) -> axum::response::Response {
        (StatusCode::NOT_FOUND, "Not found").into_response()
    }
}

#[derive(Debug)]
pub struct AppError(Box<dyn std::error::Error>);

impl<T: Into<Box<dyn std::error::Error>>> From<T> for AppError {
    fn from(err: T) -> Self {
        Self(err.into())
    }
}

impl AppError {
    pub fn msg(s: impl Into<String>) -> Self {
        Self(s.into().into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        tracing::error!("Admin API error: {}", self.0);
        (StatusCode::INTERNAL_SERVER_ERROR, self.0.to_string()).into_response()
    }
}

/// Ошибка с кодом 400 (валидация входных данных).
#[derive(Debug)]
pub struct AppBadRequest(pub String);

impl AppBadRequest {
    pub fn msg(s: impl Into<String>) -> Self {
        Self(s.into())
    }
}

impl IntoResponse for AppBadRequest {
    fn into_response(self) -> axum::response::Response {
        (StatusCode::BAD_REQUEST, self.0).into_response()
    }
}

impl From<AppBadRequest> for AppError {
    fn from(e: AppBadRequest) -> Self {
        AppError(e.0.into())
    }
}

impl From<NotFound> for AppError {
    fn from(_: NotFound) -> Self {
        AppError("Not found".into())
    }
}

#[derive(Debug)]
pub struct BadRequest(pub String);

impl IntoResponse for BadRequest {
    fn into_response(self) -> axum::response::Response {
        (StatusCode::BAD_REQUEST, self.0).into_response()
    }
}

impl From<BadRequest> for AppError {
    fn from(e: BadRequest) -> Self {
        AppError(e.0.into())
    }
}

#[derive(Debug, Serialize)]
struct McpServerStatus {
    id: String,
    name: String,
    status: String,
}

async fn status(State(state): State<Arc<AppState>>) -> Json<Vec<McpServerStatus>> {
    let rows: Vec<(String, String)> = {
        let db = state.db.lock().await;
        let mut stmt = db
            .conn
            .prepare("SELECT id, name FROM mcp_servers WHERE enabled = 1 ORDER BY name")
            .unwrap();
        stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .flatten()
        .collect()
    };
    let mut out = Vec::new();
    for (id, name) in rows {
        // Self-heal: нет сессии ИЛИ сессия мёртвая (не отвечает на ping —
        // например, subprocess убит заменой бинарника) — запускаем заново
        // из конфига. После успешного рестарта показываем «running» сразу:
        // start_server сам сделал initialize-roundtrip, сессия живая.
        let live = state.mcp.is_running(&id).await;
        if !live {
            if state.mcp.restart_if_dead(&state.db, &id).await {
                out.push(McpServerStatus { id, name, status: "running".into() });
                continue;
            }
        }
        out.push(McpServerStatus {
            id,
            name,
            status: if live {
                "running".into()
            } else {
                "stopped".into()
            },
        });
    }
    Json(out)
}

#[derive(Debug, Deserialize)]
struct LogsQuery {
    level: Option<String>,
    limit: Option<usize>,
    search: Option<String>,
    target: Option<String>,
}

fn parse_level(s: Option<&str>) -> Option<Level> {
    match s?.to_uppercase().as_str() {
        "ERROR" => Some(Level::ERROR),
        "WARN" | "WARNING" => Some(Level::WARN),
        "INFO" => Some(Level::INFO),
        "DEBUG" => Some(Level::DEBUG),
        "TRACE" => Some(Level::TRACE),
        _ => None,
    }
}

async fn logs(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LogsQuery>,
) -> Json<Vec<LogEntry>> {
    Json(state.logs.entries(
        parse_level(q.level.as_deref()),
        q.limit.unwrap_or(300),
        q.search.as_deref(),
        q.target.as_deref(),
    ))
}

#[derive(Debug, Deserialize)]
struct LogsHistoryQuery {
    level: Option<String>,
    limit: Option<usize>,
    search: Option<String>,
    target: Option<String>,
    offset: Option<i64>,
}

/// GET /api/admin/logs/history — чтение истории логов из SQLite.
async fn logs_history(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LogsHistoryQuery>,
) -> Json<Vec<LogEntry>> {
    Json(state.logs.history(
        parse_level(q.level.as_deref()),
        q.limit.unwrap_or(1000),
        q.search.as_deref(),
        q.target.as_deref(),
        q.offset.unwrap_or(0),
    ))
}

async fn log_targets(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({ "targets": state.logs.targets() }))
}

/// GET /api/admin/dashboard — aggregate numbers for the Dashboard page.
/// Mapped to the `dashboard` section, so every logged-in user sees real
/// numbers instead of zeros (counts only, no sensitive details).
async fn dashboard(State(state): State<Arc<AppState>>) -> Json<Value> {
    fn count(conn: &rusqlite::Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap_or(0)
    }
    let (servers, skills, configs, clients) = {
        let db = state.db.lock().await;
        (
            count(&db.conn, "mcp_servers"),
            count(&db.conn, "skills"),
            count(&db.conn, "config_profiles"),
            count(&db.conn, "clients"),
        )
    };
    let mcp = status(State(state.clone())).await.0;
    let bsl = bsl_ls::get_state(State(state.clone())).await.0;
    let agent_backend = agent_backend::status(State(state.clone())).await.0;
    Json(json!({
        "servers": servers,
        "skills": skills,
        "configs": configs,
        "clients": clients,
        "mcp": mcp,
        "bsl": bsl,
        "agent_backend": agent_backend,
    }))
}

async fn clear_logs(State(state): State<Arc<AppState>>) -> Json<Value> {
    state.logs.clear();
    Json(json!({ "ok": true }))
}

async fn reindex() -> &'static str {
    "Reindex triggered (stub)"
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/mcp-servers",
            get(mcp_servers::list).post(mcp_servers::create),
        )
        .route("/mcp-servers/export", get(mcp_servers::export))
        .route(
            "/mcp-servers/{id}",
            get(mcp_servers::get_by_id)
                .put(mcp_servers::update)
                .delete(mcp_servers::delete),
        )
        .route("/mcp-servers/{id}/restart", post(mcp_servers::restart))
        .route("/mcp-servers/{id}/stats", get(mcp_servers::stats))
        .route("/mcp-servers/{id}/tools", get(mcp_servers::tools))
        .route("/mcp-servers/{id}/reindex", post(mcp_servers::reindex))
        .route(
            "/mcp-servers/reindex/job/{job_id}",
            get(mcp_servers::reindex_job),
        )
        .route("/skills", get(skills::list).post(skills::create))
        .route(
            "/skills/{id}",
            get(skills::get_by_id)
                .put(skills::update)
                .delete(skills::delete),
        )
        .route("/skills/import", post(skills::import_skills))
        .route("/skills/upload", post(skills::upload_skills))
        .route("/skills/export", get(skills::export_skills))
        .route("/config-profiles", get(configs::list).post(configs::create))
        .route(
            "/config-profiles/{id}",
            get(configs::get_by_id)
                .put(configs::update)
                .delete(configs::delete),
        )
        .route(
            "/client-versions",
            get(client_versions::list).post(client_versions::create),
        )
        .route(
            "/client-versions/{id}",
            get(client_versions::get_by_id)
                .put(client_versions::update)
                .delete(client_versions::delete),
        )
        .route("/clients", get(clients::list))
        // Базы 1С (публикации): отдельный реестр веб-публикаций (секция bases-published).
        .route(
            "/bases-published",
            get(bases_published::list).post(bases_published::create),
        )
        // Пользователи 1С (отдельный префикс, чтобы не конфликтовать с /bases-published/{id}).
        .route("/onec-users", get(bases_published::list_users).delete(bases_published::clear_users))
        .route("/onec-users/sync", post(bases_published::sync_users))
        .route("/onec-users/{id}", delete(bases_published::delete_user))
        .route(
            "/bases-published/{id}",
            get(bases_published::get_by_id)
                .put(bases_published::update)
                .delete(bases_published::delete),
        )
        // Приложение (десктоп-клиент): релизы, клиенты, настройки обновления.
        .route("/app/overview", get(app::overview))
        .route(
            "/app/releases",
            get(app::list_releases).post(app::upload_release),
        )
        .route(
            "/app/releases/{id}",
            get(app::get_release)
                .put(app::update_release)
                .delete(app::delete_release),
        )
        .route("/app/releases/{id}/publish", post(app::set_publish))
        .route("/app/clients", get(app::list_clients).post(app::clear_clients))
        .route("/app/settings", get(app::get_settings).put(app::put_settings))
        .route("/app/update-preview", get(app::update_preview))
        // Баг-репорты из приложения (приём — публичный POST /api/bug-reports на шлюзе).
        .route(
            "/app/bug-reports",
            get(bug_reports::list),
        )
        .route("/app/bug-reports/clear", post(bug_reports::clear_all))
        .route(
            "/app/bug-reports/{id}",
            get(bug_reports::get)
                .put(bug_reports::update_status)
                .delete(bug_reports::delete),
        )
        .route("/app/bug-reports/{id}/files/{name}", get(bug_reports::file))
        .route("/status", get(status))
        .route("/dashboard", get(dashboard))
        .route("/settings", get(settings::list).put(settings::upsert))
        .route("/logs", get(logs))
        .route("/logs/history", get(logs_history))
        .route("/logs/targets", get(log_targets))
        .route("/logs/clear", post(clear_logs))
        .route("/fs/browse", get(fs::browse))
        .route(
            "/model-providers",
            get(model_providers::list).post(model_providers::create),
        )
        .route("/model-providers/options", get(model_providers::options))
        .route("/model-providers/probe", post(model_providers::probe_adhoc))
        .route(
            "/model-providers/{id}",
            get(model_providers::get_by_id)
                .put(model_providers::update)
                .delete(model_providers::delete),
        )
        .route("/model-providers/{id}/probe", post(model_providers::probe))
        .route("/auth/rotate", post(crate::auth::rotate_handler))
        .route("/auth/token", get(crate::auth::token_handler))
        .route("/auth/login", post(crate::auth::login_handler))
        .route("/auth/me", get(crate::auth::me_handler))
        .route("/auth/password", post(crate::auth::password_handler))
        .route("/users", get(users::list).post(users::create))
        .route("/users/roles", get(users::roles).put(users::update_roles))
        .route("/users/{id}", put(users::update).delete(users::delete))
        .route("/users/{id}/reset-password", post(users::reset_password))
        .route("/users/{id}/password", post(users::set_password))
        .route("/reindex", post(reindex))
        .route("/bsl-ls", get(bsl_ls::get_state))
        .route("/bsl-ls/config", post(bsl_ls::update_config))
        .route("/bsl-ls/restart", post(bsl_ls::restart))
        .route("/bsl-ls/stop", post(bsl_ls::stop))
        .route("/bsl-ls/install-java", post(bsl_ls::install_java_endpoint))
        .route("/bsl-ls/logs", get(bsl_ls::get_logs))
        .route("/bsl-ls/logs/clear", post(bsl_ls::clear_logs_endpoint))
        .route("/bsl-ls/versions", get(bsl_ls::get_versions))
        .route("/bsl-ls/download/{version}", post(bsl_ls::download_bsl_ls))
        .route("/agent-files", get(agent_files::overview))
        .route("/agent-files/tools", get(agent_files::known_tools))
        .route("/agent-files/mcp-options", get(agent_files::mcp_options))
        .route("/agent-files/base-users", get(agent_files::base_users))
        .route("/agent-files/agents", post(agent_files::create_agent))
        .route(
            "/agent-files/agents/{name}",
            put(agent_files::update_agent).delete(agent_files::delete_agent),
        )
        .route("/agent-files/skills", post(agent_files::create_skill))
        .route(
            "/agent-files/skills/{name}",
            put(agent_files::update_skill).delete(agent_files::delete_skill),
        )
        .route("/agent-files/patterns", post(agent_files::create_pattern))
        .route(
            "/agent-files/patterns/{name}",
            put(agent_files::update_pattern).delete(agent_files::delete_pattern),
        )
        .route(
            "/agent-files/patterns/{name}/toggle",
            post(agent_files::toggle_pattern),
        )
        .route("/agent-changes", get(agent_audit::list_changes))
        .route(
            "/agent-changes/distinct",
            get(agent_audit::distinct_changes),
        )
        .route("/agent-changes/purge", delete(agent_audit::purge_changes))
        .route("/agent-changes/{id}/diff", get(agent_audit::change_diff))
        .route(
            "/agent-changes/{id}/revert",
            post(agent_audit::revert_change),
        )
        .route("/agent-backend/status", get(agent_backend::status))
        .route("/agent-backend/up", post(agent_backend::up))
        .route("/agent-backend/stop", post(agent_backend::stop))
        .route("/agent-backend/restart", post(agent_backend::restart))
        .route("/agent-backend/logs", get(agent_backend::logs))
        .route(
            "/agent-backend/env",
            get(agent_backend::env_list).put(agent_backend::env_put),
        )
        .route(
            "/agent-backend/live/agents",
            get(agent_backend::live_agents),
        )
        .route(
            "/agent-backend/live/skills",
            get(agent_backend::live_skills),
        )
        .route("/agent-backend/live/tools", get(agent_backend::live_tools))
        .route(
            "/agent-backend/live/onec-tools",
            get(agent_backend::onec_tools),
        )
        .route(
            "/agent-backend/bases",
            get(agent_backend::bases_list).put(agent_backend::bases_put),
        )
        .route(
            "/agent-backend/bases/{name}",
            put(agent_backend::bases_put_named).delete(agent_backend::bases_delete),
        )
        .route(
            "/agent-backend/search-maps",
            get(agent_backend::search_maps_get),
        )
        .route(
            "/agent-backend/search-maps/convert",
            post(agent_backend::search_maps_convert),
        )
        .route(
            "/agent-backend/search-maps/{key}",
            put(agent_backend::search_maps_put).delete(agent_backend::search_maps_delete),
        )
        .route(
            "/agent-backend/stats/requests",
            get(agent_backend::stats_requests),
        )
        .route(
            "/agent-backend/stats/summary",
            get(agent_backend::stats_summary),
        )
        .route(
            "/agent-backend/stats/distinct",
            get(agent_backend::stats_distinct),
        )
        .route("/agent-backend/sessions", get(agent_backend::sessions_list))
        .route(
            "/agent-backend/sessions/{session_id}/messages",
            get(agent_backend::session_messages),
        )
        .route(
            "/agent-backend/sessions/{session_id}/rounds",
            get(agent_backend::session_rounds),
        )
        .route(
            "/agent-backend/sessions/{session_id}/stats",
            get(agent_backend::session_stats),
        )
        // База знаний (RAG): состояние корпуса, документы, поиск, переинжест.
        .route("/agent-backend/rag/status", get(agent_backend::rag_status))
        .route(
            "/agent-backend/rag/documents",
            get(agent_backend::rag_documents).post(agent_backend::rag_document_upload),
        )
        .route(
            "/agent-backend/rag/documents/{document_id}",
            get(agent_backend::rag_document).delete(agent_backend::rag_document_delete),
        )
        .route("/agent-backend/rag/search", post(agent_backend::rag_search))
        .route(
            "/agent-backend/rag/reingest",
            post(agent_backend::rag_reingest),
        )
        .route(
            "/agent-backend/rag/collections/{name}",
            delete(agent_backend::rag_collection_delete),
        )
        // Knowledge RAG (новый сервер :8179, заменяет agent-backend/rag).
        .route("/knowledge-rag/status", get(knowledge_rag::status))
        .route(
            "/knowledge-rag/documents",
            get(knowledge_rag::documents).post(knowledge_rag::upload_document),
        )
        .route(
            "/knowledge-rag/documents/{id}",
            get(knowledge_rag::document).delete(knowledge_rag::delete_document),
        )
        .route("/knowledge-rag/search", post(knowledge_rag::search))
        .route("/knowledge-rag/reingest", post(knowledge_rag::reingest))
        // Шлюз OpenCode (секция RBAC `opencode`).
        .nest("/opencode", crate::opencode::admin::routes())
}
