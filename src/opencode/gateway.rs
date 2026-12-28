//! Listener :9020 — единая точка входа приложения AI-1C в OpenCode.
//!
//! * Маршрутизация: реестр сессий (session_id) → явный сервер
//!   (X-OpenCode-Server / ?server=) → база (X-1C-Base → ?base= → claim `base`
//!   JWT) → сервер по умолчанию. Неизвестная база/сервер — 404 со списком.
//! * GET /api/agent — агрегация агентов ВСЕХ включённых и ответивших серверов:
//!   каждому агенту добавлены server/server_title/server_id, дубликаты имён
//!   сохраняются. Явный сервер сужает выдачу до одного.
//! * Прокси OpenCode API (REST/SSE) с реестром сессий: при POST /api/session
//!   шлюз запоминает sessionID → {base, sub, JWT, exp}; обновляет при каждом
//!   prompt/wait/message. TTL до exp. Рестарт шлюза = сессии без JWT
//!   (инструменты недоступны до следующего промпта — осознанно).
//! * RLS-мост /onec/rpc: плагин 1c-tools шлёт X-OpenCode-Token + sessionID,
//!   шлюз сверяет токен, берёт JWT пользователя из реестра и форвардит JSON-RPC
//!   в 1С {base}/hs/mcp/rpc с Authorization: Bearer <JWT> (per-user RLS).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::{
    body::Body,
    extract::{ConnectInfo, DefaultBodyLimit, State},
    http::{header, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::AppState;
use crate::opencode::{basic_auth, plugin_token};

// ─── CORS (AI-1C — WebView2, cross-origin) ───────────────────────────
const CORS_ORIGIN: &str = "*";
const CORS_METHODS: &str = "GET, POST, PATCH, DELETE, OPTIONS";
const CORS_HEADERS: &str = "Content-Type, Authorization, X-AI1C-Token, X-OpenCode-Token, X-Onec-Pepek, X-1C-Base, X-OpenCode-Server";

/// Добавляет CORS-заголовки в любой ответ (включая ошибки 401/404).
pub fn with_cors_pub(mut resp: Response) -> Response {
    let h = resp.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, CORS_ORIGIN.parse().unwrap());
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, CORS_METHODS.parse().unwrap());
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, CORS_HEADERS.parse().unwrap());
    resp
}

fn with_cors(resp: Response) -> Response {
    with_cors_pub(resp)
}

/// Preflight OPTIONS → 200 + CORS (до проверки токена: браузер не шлёт
/// кастомные headers в preflight).
fn cors_preflight() -> Response {
    with_cors(StatusCode::NO_CONTENT.into_response())
}

/// База 1С в поле `bases` сервера. Формат JSON: [{"name": "...", "title": "..."}].
/// title непустой = база доступна для авторизации пользователя (AI-1C берёт
/// список из GET /api/bases). Старый формат ["имя"] парсится как name-only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnecBase {
    pub name: String,
    #[serde(default)]
    pub title: String,
}

impl OnecBase {
    /// Парсинг JSON-массива баз с fallback на строковый формат.
    pub fn parse(raw: &str) -> Vec<OnecBase> {
        let arr = match serde_json::from_str::<Vec<Value>>(raw) {
            Ok(a) => a,
            Err(_) => return Vec::new(),
        };
        arr.into_iter()
            .filter_map(|v| match v {
                Value::String(s) if !s.trim().is_empty() => Some(OnecBase { name: s.trim().to_string(), title: String::new() }),
                Value::Object(_) => serde_json::from_value(v).ok(),
                _ => None,
            })
            .filter(|b| !b.name.is_empty())
            .collect()
    }

    /// Имена баз (для маршрутизации и мап ONEC_BASES).
    pub fn names(bases: &[OnecBase]) -> Vec<String> {
        bases.iter().map(|b| b.name.clone()).collect()
    }
}

// ─── реестр сессий ──────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct SessionEntry {
    server_id: String,
    base: Option<String>,
    /// Адрес публикации базы из claim `base_url` JWT формы — fallback для
    /// /onec/rpc, когда база не в мапе ONEC_BASES (контракт как у POST /chat).
    base_url: Option<String>,
    sub: Option<String>,
    jwt: Option<String>,
    exp: u64, // unix-секунды; 0 = без TTL
}

/// Одна строка статистики запроса OpenCode (таблица opencode_requests).
#[derive(Debug, Clone)]
struct StatsRec {
    client: String, // 'onec' | 'ai1c'
    user_id: Option<String>,
    base: String,
    server: String,
    prompt: Option<String>, // текст промпта (поле "text" JSON-тела), обрезан при записи
}

type SessionsMap = HashMap<String, SessionEntry>;

static SESSIONS: std::sync::LazyLock<Mutex<SessionsMap>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn record_session(session_id: &str, server_id: &str, base: Option<String>, base_url: Option<String>, sub: Option<String>, jwt: Option<String>, exp: u64) {
    let mut map = SESSIONS.lock().unwrap();
    if map.len() > 500 {
        let now = now_secs();
        map.retain(|_, e| e.exp == 0 || e.exp > now);
    }
    map.insert(
        session_id.to_string(),
        SessionEntry { server_id: server_id.to_string(), base, base_url, sub, jwt, exp },
    );
}

/// Постоянная привязка сессии OpenCode → пользователь/база/сервер (таблица
/// opencode_session_bindings). Вызывается из gateway_any при создании сессии
/// и при каждом запросе к /api/session/{id}/... — переживает рестарт шлюза.
/// Ошибка БД не ломает прокси: только warn.
pub fn record_session_binding(
    db: &crate::db::Database,
    session_id: &str,
    server_id: &str,
    server_name: &str,
    base: Option<&str>,
    user_id: Option<&str>,
    client: &str,
) {
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
    // UPSERT: первая запись фиксирует created_at, последующие обновляют поля.
    let res = db.conn.execute(
        "INSERT INTO opencode_session_bindings (session_id, server_id, server_name, base, user_id, client, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
         ON CONFLICT(session_id) DO UPDATE SET
            server_id = excluded.server_id,
            server_name = excluded.server_name,
            base = COALESCE(excluded.base, opencode_session_bindings.base),
            user_id = COALESCE(excluded.user_id, opencode_session_bindings.user_id),
            client = excluded.client,
            updated_at = excluded.updated_at",
        rusqlite::params![session_id, server_id, server_name, base, user_id, client, now],
    );
    if let Err(e) = res {
        tracing::warn!("gateway: не удалось записать привязку сессии {session_id}: {e}");
    }
}

/// Одноразовый backfill привязок из opencode_requests (история до миграции 022):
/// session_id разбирается из пути запроса, user/base — из строки. Вызывается при
/// старте; существующие привязки не перезаписываются.
pub fn backfill_session_bindings(db: &crate::db::Database) {
    let rows: Vec<(String, Option<String>, Option<String>, String, String)> = match db.conn.prepare(
        "SELECT path, user_id, base, server, ts FROM opencode_requests ORDER BY id ASC",
    ) {
        Ok(mut stmt) => stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default(),
        Err(_) => return,
    };
    let mut inserted = 0usize;
    for (path, user_id, base, server_name, ts) in rows {
        // sid_from_path: /api/session/{id}/... с id вида ses_...
        let Some(sid) = path
            .strip_prefix("/api/session/")
            .and_then(|rest| rest.split('/').next())
            .filter(|s| !s.is_empty() && s.starts_with("ses_"))
            .map(str::to_string)
        else {
            continue;
        };
        let exists: bool = db
            .conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM opencode_session_bindings WHERE session_id = ?1",
                rusqlite::params![sid],
                |r| r.get::<_, bool>(0),
            )
            .unwrap_or(false);
        if exists {
            continue;
        }
        let server_id: Option<String> = db
            .conn
            .query_row(
                "SELECT id FROM opencode_servers WHERE name = ?1",
                rusqlite::params![server_name],
                |r| r.get::<_, String>(0),
            )
            .ok();
        let Some(server_id) = server_id else { continue };
        let client = if user_id.is_some() { "onec" } else { "ai1c" };
        let base_val = base.filter(|b| !b.is_empty());
        let res = db.conn.execute(
            "INSERT OR IGNORE INTO opencode_session_bindings (session_id, server_id, server_name, base, user_id, client, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            rusqlite::params![sid, server_id, server_name, base_val, user_id, client, ts],
        );
        if matches!(res, Ok(_)) {
            inserted += 1;
        }
    }
    if inserted > 0 {
        tracing::info!("gateway: backfill привязок сессий из opencode_requests — {inserted} шт.");
    }
}

fn lookup_session(session_id: &str) -> Option<SessionEntry> {
    let map = SESSIONS.lock().unwrap();
    let e = map.get(session_id)?;
    if e.exp != 0 && e.exp <= now_secs() {
        return None;
    }
    Some(e.clone())
}

/// Снимок для UI (без JWT).
pub fn sessions_snapshot() -> Vec<Value> {
    let map = SESSIONS.lock().unwrap();
    let now = now_secs();
    map.iter()
        .filter(|(_, e)| e.exp == 0 || e.exp > now)
        .map(|(id, e)| {
            json!({
                "session_id": id,
                "server": e.server_id,
                "base": e.base,
                "user": e.sub,
                "has_jwt": e.jwt.is_some(),
                "expires_at": if e.exp == 0 { Value::Null } else { json!(e.exp) },
            })
        })
        .collect()
}

pub fn drop_session(session_id: &str) -> bool {
    SESSIONS.lock().unwrap().remove(session_id).is_some()
}

// ─── маршрутизация по базе ──────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct ServerInfo {
    pub id: String,
    pub name: String,
    /// Человекочитаемое имя сервера (поле title; пусто = name).
    pub title: String,
    pub url: String,
    pub username: String,
    pub password: String,
    pub bases: Vec<OnecBase>,
    /// Агенты, отдаваемые клиенту (GET /api/agent). Пусто = все.
    pub visible_agents: Vec<String>,
    /// Каталог конфигов сервера (agents/*.md) — для чтения title из frontmatter.
    pub config_dir: String,
}

/// Человекочитаемое имя сервера: title из БД, fallback — name.
impl ServerInfo {
    fn display_title(&self) -> String {
        if self.title.trim().is_empty() {
            self.name.clone()
        } else {
            self.title.clone()
        }
    }
}

pub fn load_servers_pub(db: &crate::db::Database) -> (Vec<ServerInfo>, Option<ServerInfo>) {
    load_servers_inner(db)
}

fn load_servers(db: &crate::db::Database) -> (Vec<ServerInfo>, Option<ServerInfo>) {
    load_servers_inner(db)
}

fn load_servers_inner(db: &crate::db::Database) -> (Vec<ServerInfo>, Option<ServerInfo>) {
    let pick = |r: &rusqlite::Row| -> rusqlite::Result<(String, String, String, String, String, String, String, String, String)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))
    };
    let to_info = |(id, name, title, url, username, password, bases_raw, va_raw, config_dir): (String, String, String, String, String, String, String, String, String)| ServerInfo {
        id,
        name,
        title,
        url: url.trim_end_matches('/').to_string(),
        username,
        password,
        bases: OnecBase::parse(&bases_raw),
        visible_agents: serde_json::from_str(&va_raw).unwrap_or_default(),
        config_dir,
    };
    let mut stmt = db
        .conn
        .prepare("SELECT id, name, title, url, username, password, bases, visible_agents, config_dir FROM opencode_servers WHERE enabled = 1 ORDER BY name")
        .unwrap();
    let servers: Vec<ServerInfo> = stmt
        .query_map([], pick)
        .unwrap()
        .flatten()
        .map(to_info)
        .collect();
    let default = db
        .conn
        .query_row(
            "SELECT id, name, title, url, username, password, bases, visible_agents, config_dir FROM opencode_servers WHERE enabled = 1 AND is_default = 1 LIMIT 1",
            [],
            pick,
        )
        .ok()
        .map(to_info);
    (servers, default)
}

/// Штатные агенты OpenCode, которые никогда не отдаются клиенту.
const HIDDEN_AGENTS: &[&str] = &["build", "plan"];

/// Читает title и description из frontmatter файлов agents/*.md сервера →
/// мапа id → (title, description). Ошибки чтения — молча пропускаются
/// (поля просто не будут подставлены).
fn load_agent_meta(config_dir: &str) -> std::collections::HashMap<String, (Option<String>, Option<String>)> {
    use crate::opencode::admin::{agents_dir_pub, is_valid_agent_name, parse_frontmatter_pub};
    let mut out = std::collections::HashMap::new();
    let dir = agents_dir_pub(std::path::Path::new(config_dir));
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let name = match p.file_stem().and_then(|n| n.to_str()).map(str::to_string) {
                Some(n) if is_valid_agent_name(&n) => n,
                _ => continue,
            };
            let Ok(content) = std::fs::read_to_string(&p) else { continue };
            let (meta, _body) = parse_frontmatter_pub(&content);
            let pick = |key: &str| -> Option<String> {
                meta.get(key)
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .filter(|s| !s.trim().is_empty())
            };
            if pick("title").is_none() && pick("description").is_none() {
                continue;
            }
            out.insert(name, (pick("title"), pick("description")));
        }
    }
    out
}

/// Дефолтный заголовок агента: имя с заглавной буквы (assistant → Assistant).
fn default_agent_title(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Фильтрация/обогащение списка агентов ОДНОГО сервера: выкидывает штатных
/// build/plan, скрытых (hidden) и субагентов (mode=subagent), фильтрует по
/// visible_agents (пусто = все видимые), подставляет title из frontmatter.
/// Возвращает true, если массив data присутствовал (даже пустым).
fn filter_agents(v: &mut Value, server: &ServerInfo) -> bool {
    let Some(data) = v.get_mut("data").and_then(|d| d.as_array_mut()) else {
        return false;
    };
    // 1. Никогда не отдаём клиенту: штатных build/plan, скрытых
    // (hidden=true — compaction/title/summary и т.п.) и субагентов
    // (mode=subagent — general/explore). Работает и в default-режиме,
    // и при явном whitelist (выбранный hidden/subagent тоже срезается).
    data.retain(|a| {
        let id = a.get("id").and_then(|i| i.as_str()).unwrap_or_default();
        if HIDDEN_AGENTS.contains(&id) {
            return false;
        }
        if a.get("hidden").and_then(|h| h.as_bool()) == Some(true) {
            return false;
        }
        let mode = a.get("mode").and_then(|m| m.as_str()).unwrap_or_default();
        mode != "subagent"
    });
    // 2. Фильтр по visible_agents (пусто = все).
    if !server.visible_agents.is_empty() {
        let allowed: std::collections::HashSet<&str> =
            server.visible_agents.iter().map(|s| s.as_str()).collect();
        data.retain(|a| {
            a.get("name")
                .and_then(|n| n.as_str())
                .map(|n| allowed.contains(n))
                .unwrap_or(false)
        });
    }
    // 3. Title/description: из frontmatter файла агента; title без описания —
    // имя с заглавной, description без записи не отдаём.
    let meta = load_agent_meta(&server.config_dir);
    for a in data.iter_mut() {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or_default();
        let (title, description) = meta.get(name).cloned().unwrap_or((None, None));
        a["title"] = json!(title.unwrap_or_else(|| default_agent_title(name)));
        if let Some(d) = description {
            a["description"] = json!(d);
        }
    }
    true
}

/// GET /api/agent — агрегированный список агентов всех включённых серверов.
/// Каждый агент получает server (имя), server_title и server_id; дубликаты
/// имён на разных серверах сохраняются. Недоступные серверы пропускаются
/// (warn в лог). Явный сервер (X-OpenCode-Server / ?server=) сужает выдачу.
async fn gateway_agents(state: &Arc<AppState>, headers: &axum::http::HeaderMap, query: &str) -> Response {
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(3)).build() {
        Ok(c) => c,
        Err(e) => return with_cors((StatusCode::INTERNAL_SERVER_ERROR, format!("client: {e}")).into_response()),
    };
    let (servers, _default) = {
        let db = state.db.lock().await;
        load_servers(&db)
    };
    if servers.is_empty() {
        return with_cors(
            (StatusCode::NOT_FOUND, Json(json!({ "error": "нет настроенных серверов OpenCode" }))).into_response(),
        );
    }

    // Извлекаем JWT и проверяем, нужно ли фильтровать по пользователю.
    let jwt_token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.to_string());

    let user_login = jwt_token.as_ref().and_then(|t| {
        // Фильтруем только токены с iss=1c-ai-chat (форма/AI-1C), не admin JWT.
        if iss_from_jwt_only(t).as_deref() == Some("1c-ai-chat") {
            sub_from_jwt_only(t)
        } else {
            None
        }
    });

    // Если пользователь определён, загружаем его доступ из opencode_agent_access.
    let user_access: Option<Vec<(String, String)>> = if let Some(ref login) = user_login {
        let db = state.db.lock().await;
        let result = db.conn.query_row(
            "SELECT agents FROM opencode_agent_access WHERE user_login = ?1",
            [login],
            |row| row.get::<_, String>(0),
        );

        match result {
            Ok(agents_json) => {
                // Парсим JSON: [{"server_id": "...", "agent": "..."}]
                let agents: Vec<Value> = serde_json::from_str(&agents_json).unwrap_or_default();
                let pairs: Vec<(String, String)> = agents
                    .iter()
                    .filter_map(|a| {
                        let sid = a.get("server_id").and_then(|s| s.as_str())?;
                        let agent = a.get("agent").and_then(|s| s.as_str())?;
                        Some((sid.to_string(), agent.to_string()))
                    })
                    .collect();
                Some(pairs)
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                // Нет записи = все агенты разрешены.
                None
            }
            Err(_) => {
                // Ошибка БД — не фильтруем (безопасный fallback).
                None
            }
        }
    } else {
        None
    };

    // Явный выбор сервера: имя или id. Промаш — 404 со списком известных.
    let only = server_from_request(headers, query);
    let targets: Vec<ServerInfo> = match &only {
        Some(x) => match servers.iter().find(|s| s.name.eq_ignore_ascii_case(x) || &s.id == x) {
            Some(s) => vec![s.clone()],
            None => {
                let known: Vec<String> = servers.iter().map(|s| s.name.clone()).collect();
                tracing::warn!("gateway: 404 /api/agent — сервер {} не найден (известны: {})", x, known.join(", "));
                return with_cors((StatusCode::NOT_FOUND, Json(json!({ "error": "сервер OpenCode не найден", "known_servers": known }))).into_response());
            }
        },
        None => servers,
    };

    // Запрос к серверу: GET {url}/api/agent с Basic; query — без служебных
    // параметров шлюза (base/server/onec_token).
    let fwd_query = forward_query(query);
    let futs = targets.into_iter().map(|s| {
        let client = client.clone();
        let fwd_query = fwd_query.clone();
        async move {
            let mut url = format!("{}/api/agent", s.url);
            if !fwd_query.is_empty() {
                url.push_str(&format!("?{fwd_query}"));
            }
            let resp = match client
                .get(url)
                .header(header::AUTHORIZATION, basic_auth(&s.username, &s.password))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("gateway: /api/agent сервер {} недоступен: {e}", s.name);
                    return None;
                }
            };
            let status = resp.status();
            if !status.is_success() {
                tracing::warn!("gateway: /api/agent сервер {} → HTTP {}", s.name, status.as_u16());
                return None;
            }
            let body: bytes::Bytes = match resp.bytes().await {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!("gateway: /api/agent сервер {}: тело ответа: {e}", s.name);
                    return None;
                }
            };
            let mut v = match serde_json::from_slice::<Value>(&body) {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!("gateway: /api/agent сервер {}: не JSON: {e}", s.name);
                    return None;
                }
            };
            if !filter_agents(&mut v, &s) {
                tracing::warn!("gateway: /api/agent сервер {}: нет массива data в ответе", s.name);
                return None;
            }
            // Поля привязки к серверу (для дубликатов имён).
            let title = s.display_title();
            if let Some(data) = v.get_mut("data").and_then(|d| d.as_array_mut()) {
                for a in data.iter_mut() {
                    a["server"] = json!(s.name);
                    a["server_title"] = json!(title);
                    a["server_id"] = json!(s.id);
                }
            }
            Some(v)
        }
    });

    let results = futures::future::join_all(futs).await;
    let any_responded = results.iter().any(|r| r.is_some());
    let mut data: Vec<Value> = Vec::new();
    for r in results.into_iter().flatten() {
        if let Some(arr) = r.get("data").and_then(|d| d.as_array()) {
            data.extend(arr.iter().cloned());
        }
    }

    // Применяем персональный фильтр по доступу пользователя (если задан).
    if let Some(ref access_pairs) = user_access {
        data.retain(|agent| {
            let server_id = agent.get("server_id").and_then(|s| s.as_str()).unwrap_or_default();
            let agent_name = agent.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            access_pairs.iter().any(|(sid, aname)| sid == server_id && aname == agent_name)
        });
    }

    // Ни один сервер не ответил — 502; ответили, но агентов нет — 409 (как раньше).
    if data.is_empty() {
        if !any_responded {
            return with_cors((StatusCode::BAD_GATEWAY, Json(json!({ "error": "серверы OpenCode недоступны" }))).into_response());
        }
        return with_cors(
            (StatusCode::CONFLICT, Json(json!({ "error": "нет доступных агентов" }))).into_response(),
        );
    }

    with_cors(Json(json!({ "data": data })).into_response())
}

/// Query-пары запроса без служебных параметров шлюза (base/server/onec_token) —
/// то, что форвардится в OpenCode.
fn forward_query(query: &str) -> String {
    query
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("base=") && !p.starts_with("server=") && !p.starts_with("onec_token="))
        .collect::<Vec<_>>()
        .join("&")
}

/// Имя (или id) сервера OpenCode из запроса: X-OpenCode-Server → ?server=.
fn server_from_request(headers: &axum::http::HeaderMap, query: &str) -> Option<String> {
    if let Some(v) = headers.get("x-opencode-server").and_then(|v| v.to_str().ok()) {
        let t = v.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "server" && !v.is_empty() {
                return Some(urldecode(v));
            }
        }
    }
    None
}

/// Базовый URL 1С для имени базы (мапа agent/bases.conf + ONEC_BASES из .env).
async fn resolve_onec_url(state: &AppState, base: &str) -> Option<String> {
    let root = {
        let db = state.db.lock().await;
        crate::api::admin::agent_files::project_root(&db)
    };
    if let Ok(raw) = std::fs::read_to_string(root.join("backend").join("bases.conf")) {
        for (name, url) in crate::api::admin::agent_files::parse_bases_lines_pub(&raw) {
            if name.eq_ignore_ascii_case(base) {
                return Some(url);
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join(".env")) {
        for line in text.lines() {
            let t = line.trim().strip_prefix("export ").unwrap_or(line.trim());
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == "ONEC_BASES" {
                    let mut v = v.trim().to_string();
                    if v.len() >= 2
                        && ((v.starts_with('"') && v.ends_with('"'))
                            || (v.starts_with('\'') && v.ends_with('\'')))
                    {
                        v = v[1..v.len() - 1].to_string();
                    }
                    for (name, url) in crate::api::admin::agent_files::parse_bases_lines_pub(&v) {
                        if name.eq_ignore_ascii_case(base) {
                            return Some(url);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Валидация адреса публикации базы из claim `base_url` JWT формы — зеркало
/// Python-валидатора бэкенда (app/onec/direct.py::validate_base_url): http/https,
/// без кредов в URL, хост обязателен; возвращает нормализованный корень публикации.
/// None — адрес кривой: fallback не применяется, /onec/rpc отдаст штатный 404.
fn validate_onec_base_url(raw: &str) -> Option<String> {
    let text = raw.trim().trim_matches('\'').trim_matches('"').trim();
    if text.is_empty() {
        return None;
    }
    let with_scheme = if text.contains("://") { text.to_string() } else { format!("http://{text}") };
    let (scheme, rest) = with_scheme.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    // host[:port][/path] — userinfo запрещена (авторизация 1С — JWT).
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if hostport.is_empty() || hostport.contains('@') {
        return None;
    }
    let host = hostport.rsplit_once(':').map(|(h, _)| h).unwrap_or(hostport);
    if host.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{hostport}{path}"))
}

fn urldecode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                if let Ok(h) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(h);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

/// JWT пользователя 1С: HS256, секрет = jwt_secret админки (единый с бэкендом),
/// aud=mcp обязателен. Возвращает (sub, exp, base, base_url).
pub fn decode_onec_jwt_pub(db: &crate::db::Database, token: &str) -> Option<(String, u64, Option<String>, Option<String>)> {
    use jsonwebtoken::{DecodingKey, Validation};
    let secret = crate::auth::jwt_secret_pub(db);
    if secret.is_empty() {
        return None;
    }
    let mut validation = Validation::new(jsonwebtoken::Algorithm::HS256);
    validation.set_audience(&["mcp"]);
    let data = jsonwebtoken::decode::<Value>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .ok()?;
    let claims = data.claims;
    let sub = claims.get("sub").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if sub.is_empty() {
        return None;
    }
    let exp = claims.get("exp").and_then(|v| v.as_u64()).unwrap_or(0);
    let base = claims.get("base").and_then(|v| v.as_str()).map(|s| s.to_lowercase());
    // Адрес публикации базы (claim формы): fallback /onec/rpc при промахе в мапе.
    let base_url = claims
        .get("base_url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Some((sub, exp, base, base_url))
}

/// Только claim `base` из JWT (без проверки подписи — для маршрутизации).
fn base_from_jwt_only(token: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    use base64::Engine;
    let b64 = parts[1].replace('-', "+").replace('_', "/");
    let padded = match b64.len() % 4 {
        2 => format!("{b64}=="),
        3 => format!("{b64}="),
        _ => b64,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(&padded).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v.get("base").and_then(|b| b.as_str()).map(|s| s.to_lowercase())
}

/// Извлекает claim `iss` из JWT без проверки подписи (дешёвая проверка для фильтрации).
fn iss_from_jwt_only(token: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    use base64::Engine;
    let b64 = parts[1].replace('-', "+").replace('_', "/");
    let padded = match b64.len() % 4 {
        2 => format!("{b64}=="),
        3 => format!("{b64}="),
        _ => b64,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(&padded).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v.get("iss").and_then(|i| i.as_str()).map(|s| s.to_string())
}

/// Извлекает claim `sub` из JWT без проверки подписи (для фильтрации по пользователю).
fn sub_from_jwt_only(token: &str) -> Option<String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    use base64::Engine;
    let b64 = parts[1].replace('-', "+").replace('_', "/");
    let padded = match b64.len() % 4 {
        2 => format!("{b64}=="),
        3 => format!("{b64}="),
        _ => b64,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(&padded).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v.get("sub").and_then(|s| s.as_str()).map(|s| s.to_string())
}

/// Имя базы из запроса: X-1C-Base → ?base= → claim `base` JWT.
fn base_from_request(headers: &axum::http::HeaderMap, query: &str, jwt: Option<&str>) -> Option<String> {
    if let Some(v) = headers.get("x-1c-base").and_then(|v| v.to_str().ok()) {
        if !v.trim().is_empty() {
            return Some(v.trim().to_lowercase());
        }
    }
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "base" && !v.is_empty() {
                return Some(urldecode(v).to_lowercase());
            }
        }
    }
    jwt.and_then(base_from_jwt_only)
}

// ─── прокси OpenCode API (REST + SSE) ───────────────────────────────

async fn gateway_any(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
) -> Response {
    use axum::body::to_bytes;
    let (parts, body) = req.into_parts();
    let method = parts.method.clone();
    let uri = parts.uri.clone();
    let headers = parts.headers.clone();

    // Preflight CORS: 200 + заголовки, без проверки токена.
    if method == Method::OPTIONS {
        return cors_preflight();
    }

    let bytes = match to_bytes(body, 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return with_cors((StatusCode::PAYLOAD_TOO_LARGE, "body too large").into_response()),
    };

    let path = uri.path().to_string();
    let query = uri.query().map(|q| q.to_string()).unwrap_or_default();

    // Публичные маршруты приложения (Tauri updater): клиент ходит сюда БЕЗ
    // авторизации — проверка допуска ниже их не касается.
    if path == "/api/update/check" {
        let q: crate::updater::CheckQuery = serde_urlencoded::from_str(&query).unwrap_or_default();
        return with_cors(crate::updater::check(state.clone(), headers, q).await);
    }
    // Страница скачивания: публичный JSON последнего релиза (без JWT).
    if path == "/api/download" {
        return with_cors(crate::updater::download_page(state.clone()).await);
    }
    if let Some(file) = path.strip_prefix("/api/update/download/") {
        if !file.is_empty() && !file.contains('/') {
            return with_cors(crate::updater::download(state.clone(), file.to_string(), method.clone()).await);
        }
    }
    if path == "/api/update/heartbeat" {
        let body: Result<crate::updater::HeartbeatBody, _> = serde_json::from_slice(&bytes);
        return match body {
            Ok(b) => with_cors(crate::updater::heartbeat(state.clone(), b).await),
            Err(_) => with_cors((StatusCode::BAD_REQUEST, "invalid JSON").into_response()),
        };
    }
    if path == "/api/bug-reports" && method == Method::POST {
        let body: Result<crate::updater::BugReportBody, _> = serde_json::from_slice(&bytes);
        return match body {
            Ok(b) => with_cors(crate::updater::create_bug_report(state.clone(), b).await),
            Err(_) => with_cors((StatusCode::BAD_REQUEST, "invalid JSON").into_response()),
        };
    }

    // Публичный прокси MCP-тулзов: GET /api/mcp/{server_name}/tools
    // → backend (ai-1c-server) через BACKEND_PORT env.
    if method == Method::GET {
        if let Some(server_name) = path.strip_prefix("/api/mcp/").and_then(|rest| rest.strip_suffix("/tools")) {
            if !server_name.is_empty() && !server_name.contains('/') {
                let backend_port = std::env::var("BACKEND_PORT").unwrap_or_else(|_| "9225".to_string());
                let backend_url = format!("http://localhost:{}/api/mcp/{}/tools", backend_port, server_name);
                match reqwest::get(&backend_url).await {
                    Ok(resp) => {
                        let status = resp.status();
                        let body = resp.text().await.unwrap_or_default();
                        return with_cors((
                            status,
                            [(header::CONTENT_TYPE, "application/json")],
                            body,
                        ).into_response());
                    }
                    Err(e) => {
                        return with_cors((
                            StatusCode::BAD_GATEWAY,
                            Json(json!({ "error": format!("backend unreachable: {}", e) })),
                        ).into_response());
                    }
                }
            }
        }
    }

    // Режим технических работ: весь клиентский трафик шлюза → 503 + сообщение.
    // Публичные роуты приложения (updater/bug-reports) выше уже обработаны.
    if let Some(resp) = maintenance_gate(&state).await {
        tracing::warn!("gateway: 503 {} {} — режим технических работ", method, path);
        return resp;
    }

    // Заполняется блоком допуска ниже (декодированный JWT формы, если есть).
    #[allow(unused_assignments)]
    let mut jwt_info_global: Option<(String, u64, Option<String>, Option<String>)> = None;

    // JWT формы: Bearer из заголовка ИЛИ ?onec_token= (BSL не может переопределить
    // Authorization — он занят Basic-конструктором HTTPСоединения).
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string())
        .or_else(|| query_param(&query, "onec_token"));

    // Статистика запросов: фиксируем только отправку промпта. Заполняется в
    // блоке допуска (кто шлёт), дописывается после маршрутизации (база/сервер)
    // и пишется в БД после получения ответа.
    let is_prompt = method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/prompt");
    // Текст промпта (поле "text" JSON-тела) — для статистики.
    let prompt_text: Option<String> = if is_prompt {
        serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| v.get("text")?.as_str().map(|s| s.to_string()))
    } else {
        None
    };
    let mut stats: Option<StatsRec> = None;

    // Допуск к прокси: только два легитимных клиента.
    // 1) Форма 1С / AI-1C с JWT пользователя 1С (HS256, aud=mcp, валидный exp) —
    //    Bearer или ?onec_token=. Подпись проверяется здесь же (decode_onec_jwt).
    // 2) AI-1C анонимно — статический токен X-AI1C-Token (server_settings.ai1c_ai_token).
    //    Такой сессии не будет выдан JWT → /onec/rpc отклонит инструменты 1С (только чтение).
    // Всё остальное (браузер, curl без маркера) — 401.
    {
        let db = state.db.lock().await;
        let jwt_info = bearer.as_deref().and_then(|t| decode_onec_jwt_pub(&db, t));
        let ai1c_ok = match crate::opencode::ai1c_token(&db) {
            Some(expected) => headers
                .get("x-ai1c-token")
                .and_then(|v| v.to_str().ok())
                .map(|p| constant_time_eq(p, &expected))
                .unwrap_or(false),
            None => false, // токен не задан — допуск по AI-1C выключен
        };
        if jwt_info.is_none() && !ai1c_ok {
            let reason = match bearer.as_deref() {
                Some(_) => "неверный JWT",
                None => "нет маркера (JWT / X-AI1C-Token)",
            };
            tracing::warn!(
                "gateway: 401 {} {} — {}",
                method, path, reason
            );
            return with_cors((StatusCode::UNAUTHORIZED, Json(json!({ "error": "доступ только для формы 1С / AI-1C" }))).into_response());
        }
        if is_prompt {
            stats = Some(match &jwt_info {
                Some((sub, _, _, _)) => StatsRec { client: "onec".into(), user_id: Some(sub.clone()), base: String::new(), server: String::new(), prompt: prompt_text.clone() },
                None => StatsRec { client: "ai1c".into(), user_id: None, base: String::new(), server: String::new(), prompt: prompt_text.clone() },
            });
        }
        jwt_info_global = jwt_info;
    }

    // Маршрут сессии: запрос к /api/session/{id}/... ИЛИ
    // /api/experimental/session/{id}/... идёт на сервер, где сессия создана
    // (реестр). Иначе GET-опросы формы (message/form/wait) уходят на сервер по
    // умолчанию и дают 404 SessionNotFound — форма не может передать X-1C-Base
    // (заголовок занят Basic-конструктором HTTPСоединения).
    // Агенты: GET /api/agent — агрегация по всем включённым серверам (с полями
    // server/server_title/server_id). Маршрутизация по базе здесь не нужна;
    // явный X-OpenCode-Server/?server= сужает выдачу до одного сервера.
    if method == Method::GET && path == "/api/agent" {
        tracing::info!(
            "gateway: GET /api/agent — клиент={} (агрегация)",
            jwt_info_global.as_ref().map(|(s, _, _, _)| s.clone()).unwrap_or_else(|| "AI-1C".into())
        );
        return gateway_agents(&state, &headers, &query).await;
    }

    let session_id = path
        .strip_prefix("/api/session/")
        .or_else(|| path.strip_prefix("/api/experimental/session/"))
        .and_then(|rest| rest.split('/').next().map(|s| s.to_string()))
        .filter(|s| !s.is_empty() && !s.contains(' '));

    let (server, base_routed) = {
        let db = state.db.lock().await;
        let (servers, default) = load_servers(&db);
        let from_registry = session_id.as_deref().and_then(lookup_session).map(|e| e.server_id);
        // Явный выбор сервера (X-OpenCode-Server / ?server=): имя или id.
        // Промаш — сразу 404, без fallback на базу/default: молчаливый переход
        // на другой сервер создаст сессию не там. Реестр сессий важнее:
        // запрос к существующей сессии всегда идёт туда, где она создана.
        let explicit = server_from_request(&headers, &query);
        let base = base_from_request(&headers, &query, bearer.as_deref());
        let server = match from_registry {
            Some(sid) => servers.iter().find(|s| s.id == sid).cloned(),
            None if explicit.is_some() => {
                let x = explicit.as_ref().unwrap();
                match servers.iter().find(|s| s.name.eq_ignore_ascii_case(x) || &s.id == x) {
                    Some(s) => Some(s.clone()),
                    None => {
                        let known: Vec<String> = servers.iter().map(|s| s.name.clone()).collect();
                        tracing::warn!(
                            "gateway: 404 {} {} — сервер {} не найден (известны: {})",
                            method, path, x, known.join(", ")
                        );
                        return with_cors((StatusCode::NOT_FOUND, Json(json!({ "error": "сервер OpenCode не найден", "known_servers": known }))).into_response());
                    }
                }
            }
            None => match &base {
                Some(b) => servers
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(b) || s.bases.iter().any(|x| x.name.eq_ignore_ascii_case(b)))
                    .cloned(),
                None => default.clone(),
            },
        };
        let server = match server {
            Some(s) => s,
            None => {
                let known: Vec<String> = servers.iter().map(|s| s.name.clone()).collect();
                tracing::warn!(
                    "gateway: 404 {} {} — база не найдена (известны: {})",
                    method, path, known.join(", ")
                );
                return with_cors((StatusCode::NOT_FOUND, Json(json!({ "error": "база не найдена", "known_bases": known }))).into_response());
            }
        };
        (server, base)
    };
    let jwt_info = jwt_info_global;

    // Лог обращения: кто (JWT sub или AI-1C), база, сервер OpenCode, метод/путь.
    tracing::info!(
        "gateway: {} {} — клиент={} base={} → {}",
        method, path,
        jwt_info.as_ref().map(|(s, _, _, _)| s.clone()).unwrap_or_else(|| "AI-1C".into()),
        base_routed.clone().unwrap_or_default(),
        server.name
    );

    // Per-user agent access control: проверяем, разрешён ли агент пользователю.
    if method == Method::POST && path == "/api/session" {
        if let Some((sub, _, _, _)) = &jwt_info {
            let jwt_token = headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .map(|s| s.to_string());

            // Фильтруем только токены с iss=1c-ai-chat (форма/AI-1C), не admin JWT.
            let is_restricted = jwt_token
                .as_ref()
                .and_then(|t| iss_from_jwt_only(t).as_deref().map(|iss| iss == "1c-ai-chat"))
                .unwrap_or(false);

            if is_restricted {
                // Загружаем доступ пользователя из opencode_agent_access.
                let user_access: Option<Vec<(String, String)>> = {
                    let db = state.db.lock().await;
                    let result = db.conn.query_row(
                        "SELECT agents FROM opencode_agent_access WHERE user_login = ?1",
                        [sub],
                        |row| row.get::<_, String>(0),
                    );

                    match result {
                        Ok(agents_json) => {
                            // Парсим JSON: [{"server_id": "...", "agent": "..."}]
                            let agents: Vec<Value> = serde_json::from_str(&agents_json).unwrap_or_default();
                            let pairs: Vec<(String, String)> = agents
                                .iter()
                                .filter_map(|a| {
                                    let sid = a.get("server_id").and_then(|s| s.as_str())?;
                                    let agent = a.get("agent").and_then(|s| s.as_str())?;
                                    Some((sid.to_string(), agent.to_string()))
                                })
                                .collect();
                            Some(pairs)
                        }
                        Err(rusqlite::Error::QueryReturnedNoRows) => {
                            // Нет записи = все агенты разрешены.
                            None
                        }
                        Err(_) => {
                            // Ошибка БД — не фильтруем (безопасный fallback).
                            None
                        }
                    }
                };

                // Если есть ограничение, проверяем поле agent в теле запроса.
                if let Some(ref access_pairs) = user_access {
                    let requested_agent = serde_json::from_slice::<Value>(&bytes).ok()
                        .and_then(|v| v.get("agent").and_then(|a| a.as_str()).map(|s| s.to_string()));

                    match requested_agent {
                        None => {
                            // Ограниченный пользователь обязан указать агента.
                            tracing::warn!(
                                "gateway: 403 POST /api/session — пользователь {} не указал agent (сервер {})",
                                sub, server.id
                            );
                            return with_cors((StatusCode::FORBIDDEN, Json(json!({
                                "error": "agent field required for restricted user",
                                "code": "agent_required"
                            }))).into_response());
                        }
                        Some(agent_name) => {
                            // Проверяем, разрешён ли агент.
                            let allowed = access_pairs.iter().any(|(sid, aname)| {
                                sid == &server.id && aname == &agent_name
                            });

                            if !allowed {
                                tracing::warn!(
                                    "gateway: 403 POST /api/session — пользователь {} пытается создать сессию с агентом {} (не разрешён, сервер {})",
                                    sub, agent_name, server.id
                                );
                                return with_cors((StatusCode::FORBIDDEN, Json(json!({
                                    "error": format!("agent '{}' is not allowed for user '{}'", agent_name, sub),
                                    "code": "agent_forbidden"
                                }))).into_response());
                            }
                        }
                    }
                }
            }
        }
    }

    // Статистика: база и сервер известны — дописываем (база из маршрутизации).
    if let Some(s) = &mut stats {
        s.base = base_routed.clone().unwrap_or_default();
        s.server = server.name.clone();
    }

    // Реестр сессий: обновляем при запросах к /api/session/{id}/...
    if let Some((sub, exp, _, _)) = &jwt_info {
        if let Some(sid) = extract_session_id(&path, &bytes) {
            record_session(
                &sid,
                &server.id,
                jwt_info.as_ref().and_then(|(_, _, b, _)| b.clone()),
                jwt_info.as_ref().and_then(|(_, _, _, bu)| bu.clone()),
                Some(sub.clone()),
                bearer.clone(),
                *exp,
            );
        }
    }

    // Постоянная привязка сессии (SQLite): и для JWT-пользователей, и для
    // AI-1C-анонима — иначе статистика теряет сессии после рестарта шлюза.
    if let Some(sid) = extract_session_id(&path, &bytes) {
        let db = state.db.lock().await;
        record_session_binding(
            &db,
            &sid,
            &server.id,
            &server.name,
            base_routed.as_deref(),
            jwt_info.as_ref().map(|(s, _, _, _)| s.as_str()),
            if jwt_info.is_some() { "onec" } else { "ai1c" },
        );
    }

    // Прокси (SSE — по Content-Type ответа).
    let resp = proxy_raw_pub(
        &reqwest::Client::new(),
        method.clone(),
        &server.url,
        &path,
        &query,
        &basic_auth(&server.username, &server.password),
        (!bytes.is_empty()).then_some(bytes.clone()),
        None,
    )
    .await;

    // Статистика: записываем промпт (кто/база/сервер + статус ответа). Ошибка
    // БД не ломает прокси — только warn в лог. Затем фоновая подстановка
    // usage-полей (агент, токены, длительность) из Session.Info.
    if let Some(rec) = &stats {
        let row_id = record_request(&state, rec, path.as_str(), resp.status().as_u16() as i32).await;
        if let Some(rid) = row_id {
            if let Some(sid) = session_id.clone() {
                let st = state.clone();
                let (su, su_user, su_pass) = (server.url.clone(), server.username.clone(), server.password.clone());
                tokio::spawn(async move {
                    fill_usage(st, rid, sid, su, su_user, su_pass).await;
                });
            }
        }
    }

    // POST /api/session: запоминаем созданную сессию (id из ответа).
    // OpenCode v2 оборачивает ответ в {data: {...}} — смотрим и туда.
    if method == Method::POST && path == "/api/session" {
        if let Some((status, body_bytes)) = peek_json(&resp) {
            if status.is_success() {
                if let Ok(v) = serde_json::from_slice::<Value>(&body_bytes) {
                    let sid = v.get("id")
                        .or_else(|| v.get("data").and_then(|d| d.get("id")))
                        .and_then(|i| i.as_str());
                    if let Some(sid) = sid {
                        let exp_val = jwt_info.as_ref().map(|(_, e, _, _)| *e).unwrap_or(0);
                        record_session(
                            sid,
                            &server.id,
                            jwt_info.as_ref().and_then(|(_, _, b, _)| b.clone()),
                            jwt_info.as_ref().and_then(|(_, _, _, bu)| bu.clone()),
                            jwt_info.as_ref().map(|(s, _, _, _)| s.clone()),
                            bearer,
                            exp_val,
                        );
                        // Постоянная привязка новой сессии (SQLite) — и для JWT,
                        // и для AI-1C-анонима.
                        let db = state.db.lock().await;
                        record_session_binding(
                            &db,
                            sid,
                            &server.id,
                            &server.name,
                            base_routed.as_deref(),
                            jwt_info.as_ref().map(|(s, _, _, _)| s.as_str()),
                            if jwt_info.is_some() { "onec" } else { "ai1c" },
                        );
                    }
                }
            }
        }
    }

    with_cors(resp)
}

/// sessionID из пути /api/session/{id}/... или из JSON-тела (поле id).
fn extract_session_id(path: &str, body: &bytes::Bytes) -> Option<String> {
    if let Some(rest) = path.strip_prefix("/api/session/") {
        let seg = rest.split('/').next()?;
        if !seg.is_empty() && !seg.contains(' ') {
            return Some(seg.to_string());
        }
    }
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}

/// Если ответ — небольшой JSON, возвращаем (status, body) для реестра.
fn peek_json(resp: &Response) -> Option<(StatusCode, bytes::Bytes)> {
    let status = resp.status();
    if !status.is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .to_string();
    if !ct.contains("application/json") {
        return None;
    }
    // Body уже собран (не SSE) — proxy_raw кладёт его в extensions.
    resp.extensions().get::<bytes::Bytes>().cloned().map(|b| (status, b))
}

/// Прокси: стримит SSE, собирает JSON. Ответ-JSON дополнительно кладёт body
/// в extensions (для записи сессии). `content_type` — для непустого тела;
/// None = application/json (дефолт прокси OpenCode API).
pub async fn proxy_raw_pub(
    client: &reqwest::Client,
    method: Method,
    server_url: &str,
    path: &str,
    query: &str,
    auth: &str,
    body: Option<bytes::Bytes>,
    content_type: Option<&str>,
) -> Response {
    let mut url = format!("{server_url}{path}");
    let q = forward_query(query); // без служебных base/server/onec_token
    if !q.is_empty() {
        url.push_str(&format!("?{q}"));
    }

    let mut req = client.request(method.clone(), &url);
    req = req.header("Authorization", auth);
    if let Some(b) = &body {
        // Для write (content_type задан) — CT ставим всегда, даже при пустом теле:
        // OpenCode fs/write требует application/octet-stream и отклоняет запрос без CT.
        if !b.is_empty() || content_type.is_some() {
            let ct = content_type.unwrap_or("application/json");
            req = req.header(header::CONTENT_TYPE, ct).body(b.clone());
        }
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return with_cors((StatusCode::BAD_GATEWAY, format!("OpenCode: {e}")).into_response()),
    };

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    if content_type.as_deref() == Some("text/event-stream") {
        // Стриминг: отдаём по чанкам. CORS + keep-alive для WebView2.
        use futures::StreamExt;
        let stream = resp
            .bytes_stream()
            .map(|r| Ok::<_, std::io::Error>(r.unwrap_or_default()))
            .boxed();
        return with_cors(
            Response::builder()
                .status(status)
                .header(header::CONTENT_TYPE, "text/event-stream")
                .header("Cache-Control", "no-cache")
                .header("Connection", "keep-alive")
                .body(Body::from_stream(stream))
                .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "stream").into_response()),
        );
    }

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return with_cors((StatusCode::BAD_GATEWAY, format!("OpenCode: {e}")).into_response()),
    };
    let mut builder = Response::builder().status(status);
    if let Some(ct) = &content_type {
        builder = builder.header(header::CONTENT_TYPE, ct);
    }
    let resp = match builder.body(Body::from(bytes.clone())) {
        Ok(r) => r,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "response").into_response(),
    };
    // Для JSON-ответов кладём body в extensions (реестр сессий).
    let mut resp = resp;
    resp.extensions_mut().insert(bytes);
    resp
}

/// Запись промпта в opencode_requests (ts — ISO UTC). Ошибка БД — только warn:
/// статистика не должна ломать проксирование. Текст промпта обрезается до
/// 4000 символов (защита от гигантских тел; полный текст — в логах шлюза).
/// Возвращает id строки — для фоновой подстановки usage-полей.
const PROMPT_MAX_LEN: usize = 4000;

fn truncate_prompt(text: &str) -> String {
    if text.len() <= PROMPT_MAX_LEN {
        return text.to_string();
    }
    // Обрезаем по границе юникод-символа.
    let mut end = PROMPT_MAX_LEN;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… (обрезано, {} симв.)", &text[..end], text.chars().count())
}

async fn record_request(state: &Arc<AppState>, rec: &StatsRec, path: &str, status: i32) -> Option<i64> {
    let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
    let prompt: Option<String> = rec.prompt.as_deref().map(truncate_prompt);
    let res = {
        let db = state.db.lock().await;
        let r = db.conn.execute(
            "INSERT INTO opencode_requests (ts, client, user_id, base, server, path, status, prompt)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![ts, rec.client, rec.user_id, rec.base, rec.server, path, status, prompt],
        );
        match r {
            Ok(_) => Some(db.conn.last_insert_rowid()),
            Err(e) => {
                tracing::warn!("gateway: не удалось записать статистику запроса: {e}");
                None
            }
        }
    };
    res
}

/// Фоновая подстановка usage-полей (агент, токены, длительность) из Session.Info.
/// Опрашиваем GET /api/session/{id} на сервере OpenCode раз в 5 c до завершения
/// раунда (outcome succeeded/failed), максимум 10 минут. Ошибки — только warn.
async fn fill_usage(
    state: Arc<AppState>,
    row_id: i64,
    session_id: String,
    server_url: String,
    username: String,
    password: String,
) {
    let client = reqwest::Client::new();
    let url = format!("{}/api/session/{}", server_url.trim_end_matches('/'), session_id);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(600);

    loop {
        if tokio::time::Instant::now() > deadline {
            tracing::warn!("gateway: usage: сессия {} не завершилась за 10 мин — оставляем поля пустыми", session_id);
            return;
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        let info: Option<Value> = match client
            .get(&url)
            .basic_auth(username.clone(), Some(password.clone()))
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r.json::<Value>().await.ok(),
            _ => None,
        };
        let Some(v) = info else { continue };

        // OpenCode v2: {"data": {...}} либо объект сессии напрямую.
        let s = v.get("data").cloned().unwrap_or(v);
        let outcome = s.get("outcome").and_then(|o| o.as_str()).unwrap_or_default();
        if outcome != "succeeded" && outcome != "failed" {
            continue; // раунд ещё идёт
        }

        // Агент: в Session.Info нет поля agent — берём из последнего assistant-сообщения.
        let agent: Option<String> = {
            let msgs_url = format!("{}/api/session/{}/message", server_url.trim_end_matches('/'), session_id);
            let resp = client.get(&msgs_url)
                .basic_auth(username.clone(), Some(password.clone()))
                .timeout(std::time::Duration::from_secs(10))
                .send().await;
            match resp {
                Ok(r) if r.status().is_success() => {
                    let v: Option<Value> = r.json::<Value>().await.ok();
                    v.map(|v| {
                        let arr = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
                        arr.iter().rev().find_map(|m| {
                            if m.get("type").and_then(|t| t.as_str()) == Some("assistant") {
                                m.get("agent").and_then(|a| a.as_str()).map(|x| x.to_string())
                            } else { None }
                        })
                    }).flatten()
                }
                _ => None,
            }
        };
        let tokens_in = s.get("tokens").and_then(|t| t.get("input")).and_then(|n| n.as_i64());
        let tokens_out = s.get("tokens").and_then(|t| t.get("output")).and_then(|n| n.as_i64());
        // Длительность раунда: time.updated (мс) − момент отправки промпта (из ts строки).
        let duration_ms: Option<i64> = {
            let updated = s.get("time").and_then(|t| t.get("updated")).and_then(|n| n.as_i64());
            let prompt_ts = {
                let db = state.db.lock().await;
                db.conn.query_row(
                    "SELECT ts FROM opencode_requests WHERE id = ?1",
                    rusqlite::params![row_id],
                    |r| r.get::<_, String>(0),
                ).ok()
            };
            match (updated, prompt_ts) {
                (Some(u), Some(ts_str)) => chrono::DateTime::parse_from_rfc3339(&ts_str)
                    .ok()
                    .map(|t| u - t.timestamp_millis()),
                _ => None,
            }
        };

        let res = {
            let db = state.db.lock().await;
            db.conn.execute(
                "UPDATE opencode_requests SET agent = ?1, tokens_in = ?2, tokens_out = ?3, duration_ms = ?4 WHERE id = ?5",
                rusqlite::params![agent, tokens_in, tokens_out, duration_ms, row_id],
            )
        };
        match res {
            Ok(_) => tracing::info!(
                "gateway: usage: сессия {} — agent={:?} tokens_in={:?} tokens_out={:?} duration_ms={:?}",
                session_id, agent, tokens_in, tokens_out, duration_ms
            ),
            Err(e) => tracing::warn!("gateway: не удалось обновить usage для запроса {row_id}: {e}"),
        }
        return;
    }
}

// ─── RLS-мост /onec/rpc ─────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct OnecRpcBody {
    session_id: String,
    #[serde(default)]
    base: Option<String>,
    params: Value, // JSON-RPC params: {name, arguments}
}

/// Плагин 1c-tools → шлюз → 1С. Токен плагина в X-OpenCode-Token.
async fn onec_rpc(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<OnecRpcBody>,
) -> Response {
    // Режим технических работ: инструменты 1С через RLS-мост тоже закрыты.
    if let Some(resp) = maintenance_gate(&state).await {
        tracing::warn!("onec-rpc: 503 — режим технических работ");
        return resp;
    }
    // 1. Токен плагина → имя сервера.
    let token = match headers.get("x-opencode-token").and_then(|v| v.to_str().ok()) {
        Some(t) => t.to_string(),
        None => {
            tracing::warn!("onec-rpc: 401 нет X-OpenCode-Token");
            return with_cors((StatusCode::UNAUTHORIZED, Json(json!({ "error": "нет X-OpenCode-Token" }))).into_response());
        }
    };
    let server_name = {
        let db = state.db.lock().await;
        let secret = crate::auth::jwt_secret_pub(&db);
        let mut stmt = db.conn.prepare("SELECT name FROM opencode_servers").unwrap();
        let names: Vec<String> = stmt.query_map([], |r| r.get(0)).unwrap().flatten().collect();
        names.into_iter().find(|n| plugin_token(&secret, n) == token)
    };
    let server_name = match server_name {
        Some(n) => n,
        None => {
            tracing::warn!("onec-rpc: 401 неверный токен плагина");
            return with_cors((StatusCode::UNAUTHORIZED, Json(json!({ "error": "неверный токен плагина" }))).into_response());
        }
    };

    // 1b. Если пароль шлюза задан — контейнер обязан предъявить PEPK-токен
    // (X-Onec-Pepek = пароль). X-OpenCode-Token идентифицирует сервер, но не
    // аутентифицирует канал; без пароля шлюза проверка пропускается.
    {
        let db = state.db.lock().await;
        if let Some(expected) = crate::opencode::gateway_password(&db) {
            let pepek = headers.get("x-onec-pepek").and_then(|v| v.to_str().ok()).unwrap_or_default();
            if !constant_time_eq(pepek, &expected) {
                tracing::warn!("onec-rpc: 401 нет PEPK-токена контейнера (server={})", server_name);
                return with_cors((StatusCode::UNAUTHORIZED, Json(json!({ "error": "нет PEPK-токена контейнера" }))).into_response());
            }
        }
    }

    // 2. Сессия → JWT пользователя + база.
    let entry = match lookup_session(&body.session_id) {
        Some(e) => e,
        None => {
            tracing::warn!("onec-rpc: 401 сессия {} не найдена или истекла", body.session_id);
            return with_cors((StatusCode::UNAUTHORIZED, Json(json!({ "error": "сессия не найдена или истекла — отправьте новый промпт" }))).into_response());
        }
    };
    if entry.jwt.is_none() {
        tracing::warn!("onec-rpc: 401 у сессии {} нет JWT пользователя 1С", body.session_id);
        return with_cors((StatusCode::UNAUTHORIZED, Json(json!({ "error": "у сессии нет JWT пользователя 1С — отправьте новый промпт" }))).into_response());
    }

    // 3. База: явная → из сессии → первая из bases сервера.
    // Токен шлём в 1С переподписанным: iat — миллисекунды (как у ТокенДоступа
    // 1С; 8.3.27 отклоняет iat в секундах), exp — не меньше +5 минут, чтобы
    // токен сессии жил дольше исходного и RLS работал до истечения оригинала.
    let iat_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let exp_s = entry.exp.max(iat_ms / 1000 + 300); // exp — секунды; минимум +5 мин
    let base_claim = body.base.clone().or(entry.base.clone()).map(|b| b.to_lowercase());
    let new_claims = json!({
        "iss": "1c-ai-chat",
        "aud": ["mcp"],
        "sub": entry.sub,
        "iat": iat_ms,
        "exp": exp_s,
        "base": base_claim,
    });
    let secret = {
        let db = state.db.lock().await;
        crate::auth::jwt_secret_pub(&db)
    };
    let jwt = if secret.is_empty() {
        entry.jwt.clone().unwrap_or_default()
    } else {
        use jsonwebtoken::{EncodingKey, Header};
        match jsonwebtoken::encode(&Header::new(jsonwebtoken::Algorithm::HS256), &new_claims, &EncodingKey::from_secret(secret.as_bytes())) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("onec-rpc: не удалось переподписать JWT: {e}");
                entry.jwt.clone().unwrap_or_default()
            }
        }
    };
    let bases_raw: Option<String> = {
        let db = state.db.lock().await;
        db.conn
            .query_row("SELECT bases FROM opencode_servers WHERE name = ?1", [&server_name], |r| r.get::<_, String>(0))
            .ok()
    };
    let bases_raw = match bases_raw {
        Some(r) => r,
        None => return (StatusCode::NOT_FOUND, Json(json!({ "error": "сервер не найден" }))).into_response(),
    };
    let bases: Vec<String> = OnecBase::names(&OnecBase::parse(&bases_raw));
    let base_final = match base_claim {
        Some(b) => b,
        None => bases.first().cloned().unwrap_or_default(),
    };
    if base_final.is_empty() {
        tracing::warn!("onec-rpc: 400 база не указана и не задана у сервера {}", server_name);
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "база не указана и не задана у сервера" }))).into_response();
    }
    // resolve_onec_url сам берёт db-лок — вызываем БЕЗ удержанного лока.
    // Контракт как у POST /chat (Python-бэкенд): мапа ONEC_BASES — только
    // исключения, промах → присланный формой адрес публикации (claim base_url
    // JWT) после валидации; и только если его нет — 404.
    let onec_url = match resolve_onec_url(&state, &base_final).await {
        Some(u) => u.trim_end_matches('/').to_string(),
        None => match entry.base_url.as_deref().and_then(validate_onec_base_url) {
            Some(u) => {
                tracing::info!("onec-rpc: база {base_final:?} не в мапе ONEC_BASES — использую адрес публикации из JWT");
                u
            }
            None => {
                let known: Vec<String> = bases.iter().cloned().collect();
                tracing::warn!(
                    "onec-rpc: 404 база {base_final:?} не найдена в мапе ONEC_BASES и без адреса публикации (сервер {server_name}, известны: {})",
                    known.join(", ")
                );
                return (StatusCode::NOT_FOUND, Json(json!({ "error": format!("база {base_final:?} не найдена в мапе ONEC_BASES"), "known_bases": known }))).into_response();
            }
        },
    };

    // 4. JSON-RPC в 1С под JWT пользователя (per-user RLS).
    // 1С /hs/mcp/rpc — MCP-совместимый: {jsonrpc, id, method: "tools/call",
    // params: {name, arguments}}. Плагин шлёт params.name/arguments.
    let rpc_url = format!("{}/hs/mcp/rpc", onec_url);
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": body.params,
    });
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(120)).build() {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    };
    let resp = client
        .post(&rpc_url)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {jwt}"))
        .json(&payload)
        .send()
        .await;
    match resp {
        Ok(r) => {
            let status = r.status();
            let text = r.text().await.unwrap_or_default();
            tracing::info!(
                "onec-rpc: server={} base={} tool={} → {}",
                server_name,
                base_final,
                body.params.get("name").and_then(|n| n.as_str()).unwrap_or("?"),
                status
            );
            match serde_json::from_str::<Value>(&text) {
                Ok(v) => (status, Json(v)).into_response(),
                Err(_) => (status, text).into_response(),
            }
        }
        Err(e) => {
            tracing::warn!("onec-rpc: 502 server={} base={}: {}", server_name, base_final, e);
            (StatusCode::BAD_GATEWAY, Json(json!({ "error": format!("1С: {e}") }))).into_response()
        }
    }
}

/// Значение query-параметра (первое вхождение) или None.
pub fn query_param_pub(query: &str, key: &str) -> Option<String> {
    query_param_inner(query, key)
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query_param_inner(query, key)
}

fn query_param_inner(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(urldecode(v));
            }
        }
    }
    None
}

/// Сравнение строк за константное время (для секретов).
pub fn constant_time_eq_pub(a: &str, b: &str) -> bool {
    constant_time_eq_inner(a, b)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    constant_time_eq_inner(a, b)
}

fn constant_time_eq_inner(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ─── health / app ───────────────────────────────────────────────────

/// GET /api/bases — список баз 1С для авторизации пользователя (AI-1C).
/// Без авторизации: запрашивается ДО того, как у пользователя есть JWT.
/// Публичный список баз 1С (публикации): только включённые из `bases_published`
/// (раздел «Базы 1С (публикации)» админки). Формат: плоский массив
/// [{"name": ..., "title": ..., "url": ...}] — как на основном сервере.
/// Заменяет старый список из полей `bases` серверов OpenCode.
async fn gateway_bases(State(state): State<Arc<AppState>>) -> Response {
    let rows: Vec<crate::api::admin::bases_published::PublicBase> = {
        let db = state.db.lock().await;
        let mut stmt = db
            .conn
            .prepare("SELECT name, title, url FROM bases_published WHERE enabled = 1 ORDER BY name")
            .unwrap();
        stmt.query_map([], |row| {
            Ok(crate::api::admin::bases_published::PublicBase {
                name: row.get(0)?,
                title: row.get(1)?,
                url: row.get(2)?,
            })
        })
        .unwrap()
        .flatten()
        .collect()
    };
    with_cors(Json(serde_json::to_value(&rows).unwrap_or_default()).into_response())
}

// ─── вход в 1С из приложения: /api/auth/login + /api/auth/me ─────────

/// JWT пользователя 1С для входа из приложения (AI-1C).
///
/// Формат обязан совпадать с тем, что подписывает форма 1С
/// (`a1c_ЧатФоновый.СформироватьТокенДоступа`) и который публикация 1С
/// принимает по `accessTokenAuthentication` в default.vrd:
///   iss = "1c-ai-chat", aud = ["mcp"], sub = логин 1С, exp обязателен.
///
/// Нюанс платформы (проверено на 8.3.27): claim `iat` ОБЯЗАТЕЛЕН и при
/// значении «сейчас» запрос падает HTTP 402 «Некорректное значение
/// параметра 'iat'» — ставим `iat = now - 60` (запас на расхождение часов).
const ONEC_JWT_ISS: &str = "1c-ai-chat";
const ONEC_JWT_AUD: &str = "mcp";
const ONEC_JWT_TTL_SECS: u64 = 8 * 3600; // как у формы 1С (Токен.ВремяЖизни)

#[derive(Debug, Deserialize)]
struct OnecLoginBody {
    base: String,
    login: String,
    password: String,
}

/// Ответ с кодом ошибки входа из приложения. Пароль никогда не попадает
/// ни в ответ, ни в лог.
fn onec_login_error(status: StatusCode, code: &str, error: &str) -> Response {
    with_cors((status, Json(json!({ "error": error, "code": code }))).into_response())
}

/// Режим технических работ (server_settings.opencode_maintenance_mode = 1):
/// 503 + сообщение из opencode_maintenance_message вместо ответа серверов.
/// Блокирует весь клиентский трафик шлюза: gateway_any, /onec/rpc, FS-роуты,
/// вход /api/auth/login и /api/auth/me. Не блокируются только /health (зонд
/// listener'а), /api/bases (список публикаций 1С) и публичные роуты
/// приложения (updater/bug-reports — обрабатываются в gateway_any до допуска).
pub async fn maintenance_gate(state: &Arc<AppState>) -> Option<Response> {
    let db = state.db.lock().await;
    if !crate::opencode::maintenance_mode(&db) {
        return None;
    }
    Some(with_cors((
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": crate::opencode::maintenance_message(&db),
            "code": "maintenance",
        })),
    ).into_response()))
}

/// GET /api/auth/me — кто зашёл по JWT (для проверки сохранённого токена
/// приложения). Без маркера/с неверным → 401.
async fn gateway_auth_me(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    // Режим технических работ: сохранённый токен приложения недействителен.
    if let Some(resp) = maintenance_gate(&state).await {
        return resp;
    }
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string());
    let Some(token) = bearer else {
        return onec_login_error(StatusCode::UNAUTHORIZED, "invalid_token", "нет Bearer-токена");
    };
    let db = state.db.lock().await;
    match decode_onec_jwt_pub(&db, &token) {
        Some((sub, exp, base, _)) => with_cors(
            Json(json!({
                "user": sub,
                "base": base,
                "exp": exp,
            }))
            .into_response(),
        ),
        None => onec_login_error(StatusCode::UNAUTHORIZED, "invalid_token", "неверный или истёкший токен"),
    }
}

/// POST /api/auth/login — логин/пароль пользователя 1С → токен 1С.
///
/// Публичный роут (как GET /api/bases): запрашивается ДО того, как у
/// пользователя есть токен. Последовательность:
///   1. База из реестра `bases_published` (enabled, title ≠ пусто); URL
///      публикации — строго из её поля `url` (мапа bases.conf для входа не
///      используется). Пустой/кривой URL → 503 base_url_not_configured.
///   2. Basic-запрос `POST {base}/hs/auth/token` (HTTP-сервис «Авторизация»
///      a1c_jwt): проверка логина/пароля и выпуск токена — на стороне 1С.
///      200 → токен отдаётся клиенту как есть; 403 → у пользователя не
///      включена «Аутентификация по токену доступа» (token_not_enabled);
///      500 «Превышено количество ошибок» → учётка заблокирована (423);
///      401 → неверный логин или пароль.
///   3. Формат токена = как у формы 1С (iss=1c-ai-chat, aud=mcp, sub, exp,
///      base; ключ = константа базы = jwt_secret шлюза), поэтому работает во
///      всех цепочках: /api/auth/me, реестр сессий, /onec/rpc.
async fn gateway_auth_login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Json(body): Json<OnecLoginBody>,
) -> Response {
    // Режим технических работ: вход закрыт, клиент получает то же сообщение.
    if let Some(resp) = maintenance_gate(&state).await {
        tracing::warn!("onec-login: 503 — режим технических работ");
        return resp;
    }
    let ip = addr.ip().to_string();
    let limit_key = format!("onec:{ip}");
    if let Some(wait) = crate::auth::login_limit_check(&state.login_limits, &limit_key) {
        tracing::warn!("onec-login: 429 {ip} — лок на {}s", wait.as_secs());
        return onec_login_error(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_attempts",
            &format!("слишком много попыток входа, повторите через {} с", wait.as_secs()),
        );
    }

    let base_req = body.base.trim().to_lowercase();
    if base_req.is_empty() || body.login.trim().is_empty() {
        return onec_login_error(StatusCode::BAD_REQUEST, "bad_request", "нужны base, login и password");
    }

    // 1. База из реестра «Базы 1С» (bases_published, enabled=1). URL публикации
    //    берём строго из реестра — он единственный источник для входа.
    let db = state.db.lock().await;
    let found: Option<(String, String)> = {
        let mut stmt = db.conn.prepare(
            "SELECT name, url FROM bases_published WHERE enabled = 1 AND LOWER(name) = ?"
        ).unwrap();
        stmt.query_row([base_req.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }).ok()
    };
    let Some((base_name, base_url_raw)) = found else {
        tracing::warn!("onec-login: 404 база {base_req} не в списке авторизации (ip={ip})");
        return onec_login_error(StatusCode::NOT_FOUND, "base_not_found", "база не найдена или не доступна для входа");
    };
    drop(db);

    // URL — из реестра; пустой/кривой адрес → 503 (fallback на мапу нет).
    let Some(base_url) = validate_onec_base_url(&base_url_raw) else {
        tracing::warn!("onec-login: 503 у базы {base_name} в реестре не задан или невалиден URL публикации (ip={ip})");
        return onec_login_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "base_url_not_configured",
            "URL базы не задан в реестре «Базы 1С» — укажи адрес публикации",
        );
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default();
    // Штатный вход 1С: HTTP-сервис «Авторизация» (a1c_jwt) POST /hs/auth/token.
    // Проверка логина/пароля Basic'ом и выпуск токена — на стороне 1С; шлюз
    // токен не подписывает сам, а отдаёт клиенту тот, что вернула база.
    let token_url = format!("{base_url}/hs/auth/token");

    // 2. Basic-запрос в /hs/auth/token: 200 → токен от 1С; 403 → у пользователя
    //    не включена «Аутентификация по токену доступа»; 500 «Превышено
    //    количество ошибок» = учётка заблокирована в 1С (отдельный код, не 401).
    let basic = client
        .post(&token_url)
        .header(
            header::AUTHORIZATION,
            crate::opencode::basic_auth(&body.login, &body.password),
        )
        .send()
        .await;
    let resp = match basic {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("onec-login: 502 база {base_name} недоступна: {e} (ip={ip})");
            return onec_login_error(StatusCode::BAD_GATEWAY, "onec_unreachable", "база 1С недоступна");
        }
    };
    let status = resp.status();
    if status.is_success() {
        let body_text = resp.text().await.unwrap_or_default();
        let parsed: Value = serde_json::from_str(&body_text).unwrap_or_default();
        let token = parsed
            .get("access_token")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let Some(token) = token else {
            tracing::error!("onec-login: 502 база {base_name} — /hs/auth/token вернул 200 без access_token");
            return onec_login_error(StatusCode::BAD_GATEWAY, "onec_error", "база 1С не вернула токен");
        };
        // exp у формы 1С — время жизни в секундах; считаем expires_in от iat.
        let expires_in = parsed
            .get("exp")
            .and_then(|v| v.as_u64())
            .filter(|s| *s > 0)
            .unwrap_or(ONEC_JWT_TTL_SECS);
        crate::auth::login_limit_ok(&state.login_limits, &limit_key);
        tracing::info!(
            "onec-login: успех база {base_name} логин {:?} (ip={}, ttl={})",
            body.login,
            ip,
            expires_in
        );
        return with_cors(
            Json(json!({
                "access_token": token,
                "token_type": "Bearer",
                "expires_in": expires_in,
                "user": body.login.trim(),
                "base": base_name,
            }))
            .into_response(),
        );
    }
    if status.as_u16() == 403 {
        tracing::warn!("onec-login: 403 база {base_name} логин {:?} — у пользователя не включена авторизация по токену доступа (ip={ip})", body.login);
        return onec_login_error(StatusCode::FORBIDDEN, "token_not_enabled", "у пользователя в 1С не включена «Аутентификация по токену доступа»");
    }
    if status.as_u16() == 500 {
        let text = resp.text().await.unwrap_or_default();
        if text.contains("количество ошибок") || text.contains("заблокирован") {
            tracing::warn!("onec-login: 423 база {base_name} логин {:?} — учётка заблокирована в 1С (ip={ip})", body.login);
            return onec_login_error(StatusCode::LOCKED, "account_locked", "учётная запись заблокирована в 1С после нескольких неудачных попыток входа");
        }
        tracing::warn!("onec-login: 502 база {base_name} логин {:?} — ошибка 1С (http=500, body={:?})", body.login, &text[..text.len().min(300)]);
        return onec_login_error(StatusCode::BAD_GATEWAY, "onec_error", "база 1С вернула ошибку");
    }
    // 401 (или иной не-2xx) — неверный логин или пароль.
    tracing::warn!("onec-login: {} база {base_name} логин {:?} — неверный логин или пароль (ip={ip})", status.as_u16(), body.login);
    crate::auth::login_limit_fail(&state.login_limits, &limit_key);
    onec_login_error(StatusCode::UNAUTHORIZED, "invalid_credentials", "неверный логин или пароль")
}

/// Публичный health: только «шлюз жив». Без списка серверов и сессий —
/// это информационное раскрытие, а реальный статус админка берёт из
/// /api/admin/opencode/status (там же зонды {url}/global/health).
async fn gateway_health() -> Response {
    with_cors(Json(json!({
        "ok": true,
        "gateway": "opencode",
    })).into_response())
}

/// CORS middleware: перехватывает OPTIONS до маршрутизации → 204 + CORS-заголовки.
async fn cors_middleware(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    if req.method() == Method::OPTIONS {
        return with_cors(StatusCode::NO_CONTENT.into_response());
    }
    next.run(req).await
}

pub fn app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", axum::routing::get(gateway_health))
        .route("/api/bases", axum::routing::get(gateway_bases))
        // Вход в 1С из приложения: публичные роуты (до получения JWT).
        .route(
            "/api/auth/login",
            post(gateway_auth_login),
        )
        .route("/api/auth/me", get(gateway_auth_me))
        // Публичные роуты приложения (check/download/heartbeat) обрабатываются
        // в gateway_any ДО проверки допуска — клиент ходит без авторизации.
        .route("/onec/rpc", axum::routing::post(onec_rpc))
        // Свои FS-эндпоинты: прокси на OpenCode /api/experimental/fs/* с нужным
        // Content-Type (write — text/plain). Авторизация как у gateway_any.
        .merge(crate::opencode::fs::routes())
        // Всё остальное — прокси OpenCode API (REST + SSE).
        .fallback(any(gateway_any))
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024))
        .layer(axum::middleware::from_fn(cors_middleware))
        .with_state(state)
}
