//! Баг-репорты из десктоп-приложения: админское API (раздел «Приложение»).
//!
//! * `GET    /api/admin/app/bug-reports` — список (фильтры status/search, limit).
//! * `GET    /api/admin/app/bug-reports/{id}` — репорт + контекст клиента.
//! * `PUT    /api/admin/app/bug-reports/{id}` — смена статуса.
//! * `DELETE /api/admin/app/bug-reports/{id}` — удаление (с файлами вложения).
//! * `GET    /api/admin/app/bug-reports/{id}/files/{name}` — файл вложения.
//!
//! Приём репортов (без JWT) — публичный `POST /api/bug-reports` в
//! `crate::updater::create_bug_report`, вешается на шлюз :9020 рядом с heartbeat.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::super::AppState;

const ROW_SQL: &str = "SELECT id, client_id, version, platform, hostname, user_name, \
                      title, message, attachments, status, created_at, updated_at, admin_comment FROM bug_reports";

const STATUSES: &[&str] = &["new", "in_progress", "resolved", "closed", "wontfix"];

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    pub search: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn map_row(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let attachments: String = row.get(8)?;
    Ok(json!({
        "id": row.get::<_, i64>(0)?,
        "client_id": row.get::<_, String>(1)?,
        "version": row.get::<_, String>(2)?,
        "platform": row.get::<_, String>(3)?,
        "hostname": row.get::<_, String>(4)?,
        "user_name": row.get::<_, String>(5)?,
        "title": row.get::<_, String>(6)?,
        "message": row.get::<_, String>(7)?,
        "attachments": serde_json::from_str::<Value>(&attachments).unwrap_or(json!([])),
        "status": row.get::<_, String>(9)?,
        "created_at": row.get::<_, String>(10)?,
        "updated_at": row.get::<_, String>(11)?,
        "admin_comment": row.get::<_, String>(12)?,
    }))
}

/// GET /api/admin/app/bug-reports — список новых сверху; счётчики по статусам.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ListQuery>,
) -> Json<Value> {
    let db = state.db.lock().await;
    let conn = &db.conn;

    let mut sql = format!("{ROW_SQL} WHERE 1=1");
    let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
    if let Some(s) = q.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        // Статусы — из фиксированного списка (whitelist), подстановка безопасна.
        let v = STATUSES.iter().find(|x| **x == s).cloned().unwrap_or_else(|| "new".into());
        sql.push_str(&format!(" AND status = ?{}", params.len()));
        params.push(Box::new(v));
    }
    if let Some(s) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND (title LIKE ? OR message LIKE ? OR client_id LIKE ? OR user_name LIKE ?)");
        let pat = format!("%{s}%");
        for _ in 0..4 {
            params.push(Box::new(pat.clone()));
        }
    }
    sql.push_str(" ORDER BY id DESC LIMIT ");
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);
    sql.push_str(&limit.to_string());

    let rows: Vec<Value> = conn
        .prepare(&sql)
        .ok()
        .and_then(|mut s| {
            s.query_map(rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())), map_row)
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    let counts: std::collections::BTreeMap<String, i64> = conn
        .prepare("SELECT status, COUNT(*) FROM bug_reports GROUP BY status")
        .ok()
        .and_then(|mut s| {
            s.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    Json(json!({ "reports": rows, "counts": counts }))
}

/// GET /api/admin/app/bug-reports/{id} — репорт + последний heartbeat клиента.
pub async fn get(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, super::AppError> {
    let db = state.db.lock().await;
    let report: Value = db
        .conn
        .query_row(&format!("{ROW_SQL} WHERE id = ?1"), [id], map_row)
        .map_err(|_| super::NotFound)?;
    let client_id: String = report["client_id"].as_str().unwrap_or_default().to_string();
    let client: Option<Value> = if client_id.is_empty() {
        None
    } else {
        db.conn
            .query_row(
                "SELECT version, platform, hostname, user_name, first_seen_at, last_seen_at
                 FROM app_clients WHERE client_id = ?1",
                [&client_id],
                |row| {
                    Ok(json!({
                        "version": row.get::<_, String>(0)?,
                        "platform": row.get::<_, String>(1)?,
                        "hostname": row.get::<_, String>(2)?,
                        "user_name": row.get::<_, String>(3)?,
                        "first_seen_at": row.get::<_, String>(4)?,
                        "last_seen_at": row.get::<_, String>(5)?,
                    }))
                },
            )
            .ok()
    };
    Ok(Json(json!({ "report": report, "client": client })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateReport {
    pub status: String,
    #[serde(default)]
    pub comment: Option<String>,
}

/// PUT /api/admin/app/bug-reports/{id} — смена статуса + комментарий.
pub async fn update_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(body): Json<UpdateReport>,
) -> Result<Json<Value>, super::AppError> {
    let status = body.status.trim().to_string();
    if !STATUSES.contains(&status.as_str()) {
        return Err(super::BadRequest(
            "status must be new|in_progress|resolved|closed|wontfix".into(),
        )
        .into());
    }
    let comment = body.comment.unwrap_or_default();
    let db = state.db.lock().await;
    let changes = db.conn.execute(
        "UPDATE bug_reports SET status = ?1, admin_comment = ?2, updated_at = datetime('now') WHERE id = ?3",
        rusqlite::params![status, comment, id],
    )?;
    if changes == 0 {
        return Err(super::NotFound.into());
    }
    Ok(Json(json!({ "ok": true, "id": id, "status": status, "admin_comment": comment })))
}

/// POST /api/admin/app/bug-reports/clear — удалить все репорты + каталоги вложений.
pub async fn clear_all(State(state): State<Arc<AppState>>) -> Result<Json<Value>, super::AppError> {
    let ids: Vec<i64> = {
        let db = state.db.lock().await;
        let mut stmt = db.conn.prepare("SELECT id FROM bug_reports").map_err(super::AppError::from)?;
        let rows = stmt.query_map([], |row| row.get(0)).map_err(super::AppError::from)?;
        rows.flatten().collect()
    };
    let db = state.db.lock().await;
    let n = db.conn.execute("DELETE FROM bug_reports", []).map_err(super::AppError::from)?;
    drop(db);
    // Каталоги вложений — best-effort.
    for id in &ids {
        let dir = crate::updater::bug_report_dir(&state.data_dir, *id);
        if let Err(e) = tokio::fs::remove_dir_all(&dir).await {
            tracing::warn!("bug report files remove failed: {e}");
        }
    }
    Ok(Json(json!({ "ok": true, "deleted": n })))
}

/// DELETE /api/admin/app/bug-reports/{id} — запись + файлы вложений.
pub async fn delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, super::AppError> {
    let db = state.db.lock().await;
    let changes = db.conn.execute("DELETE FROM bug_reports WHERE id = ?1", [id])?;
    if changes == 0 {
        return Err(super::NotFound.into());
    }
    drop(db);
    // Файлы — best-effort.
    let dir = crate::updater::bug_report_dir(&state.data_dir, id);
    if let Err(e) = tokio::fs::remove_dir_all(&dir).await {
        tracing::warn!("bug report files remove failed: {e}");
    }
    Ok(Json(json!({ "ok": true })))
}

/// GET /api/admin/app/bug-reports/{id}/files/{name} — файл вложения (только имена из БД).
pub async fn file(
    State(state): State<Arc<AppState>>,
    Path((id, name)): Path<(i64, String)>,
) -> Response {
    // Имя файла: без слешей и спецсимволов.
    if name.is_empty()
        || name.len() > 64
        || name.contains('/')
        || name.contains('\\')
        || name.starts_with('.')
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Только имена, зафиксированные в attachments репорта.
    let allowed: bool = {
        let db = state.db.lock().await;
        match db.conn.query_row(
            "SELECT attachments FROM bug_reports WHERE id = ?1",
            [id],
            |row| row.get::<_, String>(0),
        ) {
            Ok(raw) => serde_json::from_str::<Vec<String>>(&raw)
                .map(|v| v.iter().any(|n| n == &name))
                .unwrap_or(false),
            Err(_) => false,
        }
    };
    if !allowed {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = format!("{}/{}", crate::updater::bug_report_dir(&state.data_dir, id), name);
    match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_file() => {}
        _ => return StatusCode::NOT_FOUND.into_response(),
    }
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("bug report file read failed: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mime = match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        // inline: браузер рендерит картинку в новой вкладке (клик по превью),
        // а не начинает скачивание.
        .header(
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"{}\"", name),
        )
        .body(axum::body::Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
