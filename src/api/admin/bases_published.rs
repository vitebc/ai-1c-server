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

// ─── onec_users: пользователи 1С из get_users ──────────────────────────────

#[derive(Debug, Serialize)]
pub struct OnecUserRow {
    pub id: String,
    pub username: String,
    pub source_base: String,
    pub created_at: String,
    pub updated_at: String,
}

fn map_onec_user(row: &rusqlite::Row) -> rusqlite::Result<OnecUserRow> {
    Ok(OnecUserRow {
        id: row.get(0)?,
        username: row.get(1)?,
        source_base: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

const ONEC_USER_SQL: &str =
    "SELECT id, username, source_base, created_at, updated_at FROM onec_users";

/// GET /api/admin/bases-published/users — список сохранённых пользователей 1С.
pub async fn list_users(State(state): State<Arc<AppState>>) -> Json<Vec<OnecUserRow>> {
    let db = state.db.lock().await;
    let mut stmt = db
        .conn
        .prepare(&format!("{ONEC_USER_SQL} ORDER BY LOWER(username)"))
        .unwrap();
    Json(stmt.query_map([], map_onec_user).unwrap().flatten().collect())
}

/// DELETE /api/admin/bases-published/users/{id} — удалить запись пользователя.
pub async fn delete_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, super::AppError> {
    let db = state.db.lock().await;
    let changes = db
        .conn
        .execute("DELETE FROM onec_users WHERE id = ?1", [&id])?;
    if changes == 0 {
        return Err(super::NotFound.into());
    }
    Ok(Json(serde_json::json!({ "ok": true, "id": id })))
}

/// DELETE /api/admin/onec-users — удалить всех пользователей 1С.
pub async fn clear_users(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, super::AppError> {
    let db = state.db.lock().await;
    let deleted = db.conn.execute("DELETE FROM onec_users", [])?;
    Ok(Json(serde_json::json!({ "ok": true, "deleted": deleted })))
}

/// POST /api/admin/bases-published/users/sync — обходит все включённые базы из
/// bases_published, вызывает get_users для каждой, добавляет новых пользователей
/// (INSERT OR IGNORE по LOWER(username)). Существующие не трогаем.
pub async fn sync_users(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    use axum::http::StatusCode;

    // Собираем URL и имена всех включённых баз + креденшелы из .env.
    let (bases, username, password) = {
        let db = state.db.lock().await;
        let mut stmt = db
            .conn
            .prepare("SELECT name, url FROM bases_published WHERE enabled = 1 ORDER BY name")
            .unwrap();
        let bases: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .flatten()
            .collect();

        // Креденшелы из .env проекта агента.
        let root = super::agent_files::project_root(&db);
        let username = super::agent_files::dotenv_value_pub(&root, "MCP_ONEC_USERNAME")
            .unwrap_or_default();
        let password = super::agent_files::dotenv_value_pub(&root, "MCP_ONEC_PASSWORD")
            .unwrap_or_default();

        (bases, username, password)
    };

    if username.is_empty() || password.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "в .env проекта нет MCP_ONEC_USERNAME/MCP_ONEC_PASSWORD"
            })),
        )
            .into_response());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| {
            (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": format!("http client: {e}") })))
                .into_response()
        })?;

    let mut total_new = 0u32;
    let mut errors: Vec<String> = Vec::new();

    for (base_name, base_url) in &bases {
        let rpc_url = format!("{}/hs/mcp/rpc", base_url.trim_end_matches('/'));
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "get_users", "arguments": {} },
        });

        let resp = match client
            .post(&rpc_url)
            .basic_auth(&username, Some(&password))
            .json(&payload)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("{base_name}: недоступна ({e})"));
                continue;
            }
        };

        let status = resp.status();
        let body: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("{base_name}: не-JSON ответ (HTTP {status}): {e}"));
                continue;
            }
        };

        if !status.is_success() {
            errors.push(format!("{base_name}: HTTP {status}"));
            continue;
        }

        // Парсим result.content[0].text → {"users": "a, b, c"}
        let text = match body
            .get("result")
            .and_then(|r| r.get("content"))
            .and_then(|c| c.get(0))
            .and_then(|b| b.get("text"))
            .and_then(|t| t.as_str())
        {
            Some(t) => t,
            None => {
                errors.push(format!("{base_name}: нет result.content[0].text в ответе"));
                continue;
            }
        };

        let inner: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("{base_name}: ответ get_users не JSON: {e}"));
                continue;
            }
        };

        let raw_users = match inner.get("users").and_then(|u| u.as_str()) {
            Some(s) => s,
            None => {
                errors.push(format!("{base_name}: нет поля users в ответе"));
                continue;
            }
        };

        // Дедуп внутри ответа базы + INSERT OR IGNORE по LOWER(username).
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let db = state.db.lock().await;
        for part in raw_users.split(',') {
            let u = part.trim().to_string();
            if u.is_empty() || !seen.insert(u.to_lowercase()) {
                continue;
            }
            let id = uuid::Uuid::new_v4().to_string();
            let _ = db.conn.execute(
                "INSERT OR IGNORE INTO onec_users (id, username, source_base) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, &u, base_name],
            );
            // Проверяем действительно ли вставили (IGNORE может пропустить дубликат).
            let exists: bool = db
                .conn
                .query_row(
                    "SELECT COUNT(*) > 0 FROM onec_users WHERE LOWER(username) = LOWER(?1)",
                    [&u],
                    |row| row.get(0),
                )
                .unwrap_or(false);
            if exists {
                total_new += 1;
            }
        }
    }

    Ok(Json(serde_json::json!({
        "ok": true,
        "bases_processed": bases.len(),
        "new_users_added": total_new,
        "errors": errors,
    })))
}
