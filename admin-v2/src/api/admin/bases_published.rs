use axum::{
    extract::{Path, State},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::super::AppState;

/// Базы 1С (публикации) — отдельный реестр веб-публикаций баз.
/// Независим от мапы backend/bases.conf и search-мапы (раздел «Базы 1С»).

#[derive(Debug, Serialize, Deserialize)]
pub struct BasePublishedRow {
    pub id: String,
    pub name: String,
    pub title: String,
    pub url: String,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateBase {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    pub url: String,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBase {
    pub name: Option<String>,
    pub title: Option<String>,
    pub url: Option<String>,
    pub enabled: Option<bool>,
}

/// Публичная запись для GET /api/bases (без JWT): только включённые.
#[derive(Debug, Serialize)]
pub struct PublicBase {
    pub name: String,
    pub title: String,
    pub url: String,
}

const ROW_SQL: &str = "SELECT id, name, title, url, enabled, created_at, updated_at FROM bases_published";

fn map_row(row: &rusqlite::Row) -> rusqlite::Result<BasePublishedRow> {
    Ok(BasePublishedRow {
        id: row.get(0)?,
        name: row.get(1)?,
        title: row.get(2)?,
        url: row.get(3)?,
        enabled: row.get::<_, i32>(4)? != 0,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

fn valid_url(url: &str) -> bool {
    let t = url.trim();
    !t.is_empty() && (t.starts_with("http://") || t.starts_with("https://"))
}

pub async fn list(State(state): State<Arc<AppState>>) -> Json<Vec<BasePublishedRow>> {
    let db = state.db.lock().await;
    let mut stmt = db
        .conn
        .prepare(&format!("{ROW_SQL} ORDER BY name"))
        .unwrap();
    Json(stmt.query_map([], map_row).unwrap().flatten().collect())
}

/// GET /api/bases — публичный список, только со статусом «Включена».
pub async fn public_list(State(state): State<Arc<AppState>>) -> Json<Vec<PublicBase>> {
    let db = state.db.lock().await;
    let mut stmt = db
        .conn
        .prepare("SELECT name, title, url FROM bases_published WHERE enabled = 1 ORDER BY name")
        .unwrap();
    let rows = stmt
        .query_map([], |row| {
            Ok(PublicBase {
                name: row.get(0)?,
                title: row.get(1)?,
                url: row.get(2)?,
            })
        })
        .unwrap()
        .flatten()
        .collect();
    Json(rows)
}

pub async fn get_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<BasePublishedRow>, super::NotFound> {
    let db = state.db.lock().await;
    let row = db
        .conn
        .query_row(
            &format!("{ROW_SQL} WHERE id = ?1"),
            [&id],
            map_row,
        )
        .map_err(|_| super::NotFound)?;
    Ok(Json(row))
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(body): Json<CreateBase>,
) -> Result<Json<BasePublishedRow>, axum::response::Response> {
    use axum::http::StatusCode;
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "имя не может быть пустым" })),
        )
            .into_response());
    }
    if !valid_url(&body.url) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "URL публикации должен начинаться с http:// или https://" })),
        )
            .into_response());
    }
    let id = body.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let db = state.db.lock().await;
    match db.conn.execute(
        "INSERT INTO bases_published (id, name, title, url, enabled)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            id,
            name,
            body.title.unwrap_or_default(),
            body.url.trim_end_matches('/'),
            body.enabled.unwrap_or(true) as i32,
        ],
    ) {
        Ok(_) => {}
        Err(e) if e.to_string().contains("UNIQUE") => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("база с именем {:#} уже существует", name) })),
            )
                .into_response());
        }
        Err(e) => {
            return Err(super::AppError::from(e).into_response());
        }
    }
    drop(db);
    get_by_id(State(state), Path(id))
        .await
        .map_err(|e| e.into_response())
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<UpdateBase>,
) -> Result<Json<BasePublishedRow>, axum::response::Response> {
    use axum::http::StatusCode;
    let db = state.db.lock().await;
    let current: BasePublishedRow = db
        .conn
        .query_row(&format!("{ROW_SQL} WHERE id = ?1"), [&id], map_row)
        .map_err(|_| super::NotFound.into_response())?;
    let name = body.name.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&current.name);
    if !valid_url(body.url.as_deref().unwrap_or(&current.url)) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "URL публикации должен начинаться с http:// или https://" })),
        )
            .into_response());
    }
    match db.conn.execute(
        "UPDATE bases_published SET name = ?2, title = ?3, url = ?4, enabled = ?5, updated_at = datetime('now') WHERE id = ?1",
        rusqlite::params![
            id,
            name,
            body.title.as_deref().unwrap_or(&current.title),
            body.url.as_deref().unwrap_or(&current.url).trim_end_matches('/'),
            body.enabled.unwrap_or(current.enabled) as i32,
        ],
    ) {
        Ok(_) => {}
        Err(e) if e.to_string().contains("UNIQUE") => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("база с именем {:#} уже существует", name) })),
            )
                .into_response());
        }
        Err(e) => {
            return Err(super::AppError::from(e).into_response());
        }
    }
    drop(db);
    get_by_id(State(state), Path(id))
        .await
        .map_err(|e| e.into_response())
}

pub async fn delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, super::AppError> {
    let db = state.db.lock().await;
    let changes = db
        .conn
        .execute("DELETE FROM bases_published WHERE id = ?1", [&id])?;
    if changes == 0 {
        return Err(super::NotFound.into());
    }
    Ok(Json(serde_json::json!({ "ok": true, "id": id })))
}
