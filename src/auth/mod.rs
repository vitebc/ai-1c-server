//! Auth for the HTTP API: human users (login/password + JWT + RBAC)
//! and machine clients (legacy shared Bearer token).
//!
//! * Users live in the `users` table (argon2 password hash, role,
//!   optional per-section overrides). First boot with an empty table
//!   creates `admin` with a random password printed to the log **once**.
//! * `POST /api/admin/auth/login {username,password,remember?}` → JWT
//!   (12h, or 7d with `remember: true`). Secret in
//!   `server_settings(jwt_secret)`, generated on boot.
//! * `/api/admin/*` (except `/auth/login`) ALWAYS requires
//!   `Authorization: Bearer <jwt>` — login/password only, no exceptions.
//!   The legacy machine token is rejected here (401).
//! * MCP gateway (`/api/mcp*`, `/api/mcp-aggregated*`, `/api/mcp-skills*`)
//!   requires `Bearer <jwt|api_token>` only when token auth is ON
//!   (`server_settings(auth_required)` not falsy; default ON).
//!   When OFF the gateway is open to the LAN (guest identity).
//!   Legacy `api_token` keeps working for machine MCP clients.
//! * RBAC: request path → section (`section_for`), JWT identity must include
//!   the section; `viewer` is GET-only (except own password change).
//! * Login brute-force: >5 fails per IP in 10 min → 429 for 5 min.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{ConnectInfo, Extension, State},
    http::{Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::api::AppState;
use crate::db::Database;

// ─── legacy shared token (machine clients) ──────────────────────────

const HASH_KEY: &str = "api_token_hash";
const TOKEN_KEY: &str = "api_token";

fn hash_token(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    format!("{:x}", h.finalize())
}

/// MCP-gateway token auth is enforced by default. It is OFF only when
/// `server_settings(auth_required)` is explicitly set to a falsy value
/// (`0/false/no/off`). Absent setting (fresh installs) = ON.
/// NOTE: this flag gates ONLY the MCP gateway (`/api/mcp*`); the admin API
/// (`/api/admin/*`) always requires login/password (JWT).
pub fn is_auth_required(db: &Database) -> bool {
    let val: Result<String, _> = db.conn.query_row(
        "SELECT value FROM server_settings WHERE key = 'auth_required'",
        [],
        |row| row.get(0),
    );
    match val {
        Ok(v) => !matches!(
            v.trim().to_lowercase().as_str(),
            "" | "0" | "false" | "no" | "off"
        ),
        Err(_) => true,
    }
}

fn new_token() -> String {
    format!("ai1c_{}", uuid::Uuid::new_v4().simple())
}

fn get_setting(db: &Database, key: &str) -> Option<String> {
    db.conn
        .query_row(
            "SELECT value FROM server_settings WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .ok()
}

/// Ensure a token exists. Returns `Some(plaintext)` only when newly generated.
pub fn ensure_token(db: &Database) -> Result<Option<String>, Box<dyn std::error::Error>> {
    if get_setting(db, TOKEN_KEY).is_some() || get_setting(db, HASH_KEY).is_some() {
        return Ok(None);
    }
    let token = new_token();
    db.conn.execute(
        "INSERT INTO server_settings (key, value) VALUES (?1, ?2), (?3, ?4)",
        rusqlite::params![TOKEN_KEY, token, HASH_KEY, hash_token(&token)],
    )?;
    Ok(Some(token))
}

/// Current plaintext token, if stored (legacy installs: None until rotate).
pub fn current_token(db: &Database) -> Option<String> {
    get_setting(db, TOKEN_KEY).filter(|s| !s.trim().is_empty())
}

pub fn verify_token(db: &Database, bearer: &str) -> bool {
    if let Some(t) = current_token(db) {
        if t == bearer {
            return true;
        }
    }
    // Legacy hash fallback.
    match get_setting(db, HASH_KEY) {
        Some(h) => h == hash_token(bearer),
        None => false,
    }
}

/// Generate a replacement token, store it (plaintext + hash), return plaintext.
pub fn rotate(db: &Database) -> Result<String, Box<dyn std::error::Error>> {
    let token = new_token();
    db.conn.execute(
        "INSERT INTO server_settings (key, value) VALUES (?1, ?2), (?3, ?4)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![TOKEN_KEY, token, HASH_KEY, hash_token(&token)],
    )?;
    Ok(token)
}

// ─── users ──────────────────────────────────────────────────────────

pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_OPERATOR: &str = "operator";
pub const ROLE_VIEWER: &str = "viewer";
/// Prompt engineer: read-only like viewer, but may edit agent/skill/pattern
/// files (prompt bodies, tool/skill selections).
pub const ROLE_PROMPTER: &str = "prompter";

/// All sections known to the RBAC matrix (== admin UI areas + sensitive APIs).
pub const SECTIONS: &[&str] = &[
    "dashboard",
    "mcp-servers",
    "models",
    "agent-studio",
    "agent-agents",
    "agent-skills",
    "agent-patterns",
    "agent-changes",
    // "agent-backend", // REMOVED: agent backend disabled
    "agent-rag",
    // Агенты OpenCode (агрегированный список со всех серверов).
    "agents",
    // REMOVED: bases1c section removed (replaced by bases-published)
    // "bases1c",
    // Базы 1С (публикации): отдельный реестр веб-публикаций (таблица
    // bases_published), не связан с мапой bases.conf / search-мапой.
    "bases-published",
    "opencode",
    "skills",
    "bsl-ls",
    "configs",
    // Приложение (десктоп-клиент): релизы, клиенты, настройки обновления.
    // Старые секции client-versions/clients удалены — их заменила `app`.
    "app",
    "logs",
    "settings",
    "fs",
    "env",
    "users",
    "auth-manage",
];

/// Sections allowed to read shared agent diagnostics (overview, tools
/// reference, live backend view): any file area or backend control.
pub const AGENT_READ_SECTIONS: &[&str] = &[
    "agent-agents",
    "agent-skills",
    "agent-patterns",
    // "agent-backend", // REMOVED: agent backend disabled
];

fn base_sections(role: &str) -> Vec<String> {
    match role {
        ROLE_ADMIN => SECTIONS.iter().map(|s| s.to_string()).collect(),
        ROLE_OPERATOR => [
            "dashboard",
            "mcp-servers",
            "models",
            "agent-studio",
            "agent-agents",
            "agent-skills",
            "agent-patterns",
            "agent-changes",
            // "agent-backend", // REMOVED: agent backend disabled
            "agent-rag",
            // REMOVED: bases1c removed (replaced by bases-published)
            // "bases1c",
            "bases-published",
            "opencode",
            "skills",
            "bsl-ls",
            "configs",
            "app",
            "logs",
            "settings",
            "fs",
            "env",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        ROLE_VIEWER => [
            "dashboard",
            "mcp-servers",
            "models",
            "agent-agents",
            "agent-skills",
            "agent-patterns",
            "opencode",
            "skills",
            "bsl-ls",
            "configs",
            "app",
            "logs",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        ROLE_PROMPTER | _ => [
            "dashboard",
            "mcp-servers",
            "models",
            "agent-agents",
            "agent-skills",
            "agent-patterns",
            "agent-changes",
            "bases1c",
            "bases-published",
            "opencode",
            "skills",
            "bsl-ls",
            "configs",
            "app",
            "logs",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
    }
}

/// Roles whose default sections an admin may reconfigure (admin itself is
/// always full access and is not configurable).
pub const CONFIGURABLE_ROLES: &[&str] = &[ROLE_OPERATOR, ROLE_VIEWER, ROLE_PROMPTER];

/// Admin-configured role defaults from `server_settings(role_sections)`
/// (`{"viewer": [...]}`); unknown sections/roles are dropped.
fn custom_role_bases(db: &Database) -> HashMap<String, Vec<String>> {
    let raw: String = match db.conn.query_row(
        "SELECT value FROM server_settings WHERE key = 'role_sections'",
        [],
        |row| row.get(0),
    ) {
        Ok(v) => v,
        Err(_) => return HashMap::new(),
    };
    let parsed: HashMap<String, Vec<String>> = serde_json::from_str(&raw).unwrap_or_default();
    parsed
        .into_iter()
        .filter(|(role, _)| CONFIGURABLE_ROLES.contains(&role.as_str()))
        .map(|(role, secs)| {
            let mut clean: Vec<String> = secs
                .into_iter()
                .filter(|s| SECTIONS.contains(&s.as_str()))
                .collect();
            clean.sort();
            clean.dedup();
            (role, clean)
        })
        .collect()
}

/// Role base sections: admin-configured override wins, hardcoded matrix is
/// the fallback. Admin is always full access.
pub fn role_base_sections(db: &Database, role: &str) -> Vec<String> {
    if role == ROLE_ADMIN {
        return SECTIONS.iter().map(|s| s.to_string()).collect();
    }
    if let Some(custom) = custom_role_bases(db).remove(role) {
        return custom;
    }
    base_sections(role)
}

/// Effective sections = role base (admin-configurable, else hardcoded) with
/// per-user JSON overrides applied. Overrides only operate *within* the role
/// base: `false` removes, `true` re-grants — granting outside the role is
/// impossible (use the role matrix instead).
pub fn effective_sections(db: &Database, role: &str, overrides: Option<&str>) -> Vec<String> {
    let base = role_base_sections(db, role);
    let mut set: std::collections::HashSet<String> = base.iter().cloned().collect();
    if let Some(raw) = overrides {
        if let Ok(map) = serde_json::from_str::<HashMap<String, bool>>(raw) {
            for (k, v) in map {
                if !SECTIONS.contains(&k.as_str()) || !base.contains(&k) {
                    continue;
                }
                if v {
                    set.insert(k);
                } else {
                    set.remove(&k);
                }
            }
        }
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort();
    out
}

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub role: String,
    pub sections: Option<String>,
    pub enabled: bool,
}

pub fn is_valid_username(name: &str) -> bool {
    let n = name.trim();
    (3..=32).contains(&n.len())
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.-".contains(c))
}

pub fn hash_password(pw: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("hash: {e}"))
}

pub fn verify_password(hash: &str, pw: &str) -> bool {
    let parsed = match PasswordHash::new(hash) {
        Ok(p) => p,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(pw.as_bytes(), &parsed)
        .is_ok()
}

/// Friendly random password (hex, no ambiguous chars issues — server-side only).
pub fn random_password() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..20].to_string()
}

pub fn find_user(db: &Database, username: &str) -> Option<(UserRow, String)> {
    db.conn
        .query_row(
            "SELECT id, username, password_hash, role, sections, enabled FROM users WHERE username = ?1",
            [username.trim()],
            |row| {
                Ok((
                    UserRow {
                        id: row.get(0)?,
                        username: row.get(1)?,
                        role: row.get(3)?,
                        sections: row.get(4)?,
                        enabled: row.get::<_, i32>(5)? != 0,
                    },
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .ok()
}

pub fn find_user_by_id(db: &Database, id: &str) -> Option<UserRow> {
    db.conn
        .query_row(
            "SELECT id, username, role, sections, enabled FROM users WHERE id = ?1",
            [id],
            |row| {
                Ok(UserRow {
                    id: row.get(0)?,
                    username: row.get(1)?,
                    role: row.get(2)?,
                    sections: row.get(3)?,
                    enabled: row.get::<_, i32>(4)? != 0,
                })
            },
        )
        .ok()
}

/// Bootstrap: create `admin` with a random password if the table is empty.
/// Returns the plaintext password only when created.
pub fn ensure_admin(db: &Database) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let count: i64 = db
        .conn
        .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))?;
    if count > 0 {
        return Ok(None);
    }
    let password = random_password();
    let hash = hash_password(&password).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    db.conn.execute(
        "INSERT INTO users (id, username, password_hash, role) VALUES (?1, 'admin', ?2, 'admin')",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), hash],
    )?;
    Ok(Some(password))
}

// ─── JWT ───

const JWT_TTL_SECS: u64 = 12 * 3600;
const JWT_TTL_REMEMBER_SECS: u64 = 7 * 24 * 3600;

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    username: String,
    exp: usize,
}

/// JWT-секрет (для HMAC-токенов плагина OpenCode и т.п.).
pub fn jwt_secret_pub(db: &Database) -> String {
    jwt_secret(db).unwrap_or_default()
}

fn jwt_secret(db: &Database) -> Result<String, Box<dyn std::error::Error>> {
    if let Some(s) = get_setting(db, "jwt_secret") {
        if !s.trim().is_empty() {
            return Ok(s);
        }
    }
    // Единый ключ с бэкендом 1С-агента (JWT_SECRET в его .env): токен админки
    // принимается бэкендом для per-user RLS (live tools/list и т.п.).
    if let Ok(s) = std::env::var("JWT_SECRET") {
        if !s.trim().is_empty() {
            return Ok(s);
        }
    }
    let secret =
        uuid::Uuid::new_v4().simple().to_string() + &uuid::Uuid::new_v4().simple().to_string();
    db.conn.execute(
        "INSERT INTO server_settings (key, value) VALUES ('jwt_secret', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [&secret],
    )?;
    Ok(secret)
}

/// Синхронизировать JWT-ключ с бэкендом 1С-агента (env `JWT_SECRET`): токен
/// админки принимается бэкендом для per-user RLS. Обновляет сохранённый ключ,
/// если env задан и отличается; без env — не трогает (старый ключ работает).
pub fn ensure_jwt_secret(db: &Database) -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(s) = std::env::var("JWT_SECRET") {
        let s = s.trim();
        if !s.is_empty() {
            let stored: Option<String> = db
                .conn
                .query_row(
                    "SELECT value FROM server_settings WHERE key = 'jwt_secret'",
                    [],
                    |row| row.get(0),
                )
                .ok();
            if stored.as_deref() != Some(s) {
                db.conn.execute(
                    "INSERT INTO server_settings (key, value) VALUES ('jwt_secret', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [s],
                )?;
                tracing::info!("auth: jwt_secret synced from env JWT_SECRET");
            }
        }
    }
    Ok(())
}

fn issue_jwt(db: &Database, user: &UserRow, remember: bool) -> Result<String, String> {
    let secret = jwt_secret(db).map_err(|e| e.to_string())?;
    let ttl = if remember {
        JWT_TTL_REMEMBER_SECS
    } else {
        JWT_TTL_SECS
    };
    let exp = (chrono::Utc::now().timestamp() as u64) + ttl;
    jsonwebtoken::encode(
        &Header::default(),
        &Claims {
            sub: user.id.clone(),
            username: user.username.clone(),
            exp: exp as usize,
        },
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| format!("jwt: {e}"))
}

fn decode_jwt(db: &Database, token: &str) -> Option<UserRow> {
    let secret = jwt_secret(db).ok()?;
    let data = jsonwebtoken::decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .ok()?;
    let user = find_user_by_id(db, &data.claims.sub)?;
    if !user.enabled || user.username != data.claims.username {
        return None;
    }
    Some(user)
}

// ─── identity + section mapping ─────────────────────────────────────

#[derive(Debug, Clone)]
pub struct AuthIdentity {
    pub user_id: String,
    pub username: String,
    pub role: String,
    pub sections: Vec<String>,
    /// Legacy shared token (machine client): bypasses section checks.
    pub system: bool,
}

impl AuthIdentity {
    pub fn system() -> Self {
        Self {
            user_id: "system".into(),
            username: "system".into(),
            role: ROLE_ADMIN.into(),
            sections: SECTIONS.iter().map(|s| s.to_string()).collect(),
            system: true,
        }
    }

    /// Open-API guest: full sections, shown as "guest" in the UI.
    pub fn guest() -> Self {
        Self {
            user_id: "guest".into(),
            username: "guest".into(),
            role: ROLE_ADMIN.into(),
            sections: SECTIONS.iter().map(|s| s.to_string()).collect(),
            system: true,
        }
    }

    fn of(db: &Database, user: UserRow) -> Self {
        let sections = effective_sections(db, &user.role, user.sections.as_deref());
        Self {
            user_id: user.id,
            username: user.username,
            role: user.role,
            sections,
            system: false,
        }
    }
}

/// Map an `/api/...` path to its RBAC section. `None` = public/auth-self.
fn section_for(path: &str) -> Option<&'static str> {
    // Public + self-service first.
    if path == "/api/admin/auth/login" {
        return None;
    }
    if path == "/api/admin/auth/me" || path == "/api/admin/auth/password" {
        return Some("__self");
    }
    let rest = path.strip_prefix("/api/admin/").or_else(|| {
        path.strip_prefix("/api/mcp")
            .map(|_| "mcp-servers")
            .or_else(|| path.strip_prefix("/api/mcp-skills").map(|_| "mcp-servers"))
    });
    let rest = match rest {
        Some("mcp-servers") => return Some("mcp-servers"),
        Some(r) => r,
        None => return Some("dashboard"),
    };
    Some(if rest.starts_with("mcp-servers") {
        "mcp-servers"
    } else if rest == "model-providers/options" {
        "__agent_files_any"
    } else if rest.starts_with("model-providers") {
        "models"
    } else if rest.starts_with("agent-files/tools")
        || rest == "agent-files/mcp-options"
        || rest == "agent-files"
    {
        "__agent_files_any"
    } else if rest.starts_with("agent-backend/live") {
        "__agent_files_any"
    } else if rest.starts_with("agent-files/agents") {
        "agent-agents"
    } else if rest.starts_with("agent-files/skills") {
        "agent-skills"
    } else if rest.starts_with("agent-files/patterns") {
        "agent-patterns"
    } else if rest.starts_with("agent-files/base-users") {
        // Пользователи 1С для формы агента (вкладка «Доступ»): тот же раздел,
        // что и CRUD агентов, а не dashboard по умолчанию.
        "agent-agents"
    } else if rest.starts_with("agent-changes") {
        "agent-changes"
    } else if rest.starts_with("agent-backend/bases") {
        "bases1c"
    } else if rest.starts_with("agent-backend/search-maps") {
        "bases1c"
    } else if rest.starts_with("bases-published") {
        // Базы 1С (публикации): отдельная секция, не связана с bases1c.
        "bases-published"
    } else if rest.starts_with("agent-backend/stats") {
        "dashboard"
    } else if rest.starts_with("agent-backend/env") {
        "env"
    } else if rest.starts_with("agent-backend/rag") {
        // База знаний: отдельная секция — управление корпусом (загрузка,
        // переинжест, удаление) привилегированнее просмотра.
        "agent-rag"
    } else if rest.starts_with("agent-backend") {
        "agent-backend"
    } else if rest == "opencode/stats" || rest.starts_with("opencode/stats/") {
        // Статистика OpenCode (запросы и сессии) — как остальная статистика:
        // секция dashboard (есть у всех ролей), а не привилегированная opencode.
        "dashboard"
    } else if rest.starts_with("opencode/agent-access") || rest.starts_with("opencode/onec-users") {
        // Per-user agent access control: admin-only by default.
        "agents"
    } else if rest.starts_with("opencode") {
        // Шлюз OpenCode: чтение — всем с секцией, запись — по can_write.
        "opencode"
    } else if rest.starts_with("skills") {
        "skills"
    } else if rest.starts_with("bsl-ls") {
        "bsl-ls"
    } else if rest.starts_with("config-profiles") {
        "configs"
    } else if rest.starts_with("app/") || rest == "app" {
        // Приложение (десктоп-клиент): релизы, клиенты, настройки обновления.
        "app"
    } else if rest.starts_with("logs") {
        "logs"
    } else if rest == "fs/browse" {
        "fs"
    } else if rest == "settings" {
        "settings"
    } else if rest == "auth/token" || rest == "auth/rotate" {
        "auth-manage"
    } else if rest == "status" {
        "dashboard"
    } else if rest.starts_with("users") {
        "users"
    } else if rest == "reindex" {
        "mcp-servers"
    } else {
        "dashboard"
    })
}

// ─── login rate limiting ───

#[derive(Debug, Clone)]
pub struct LoginAttempt {
    pub fails: u32,
    pub window_start: Instant,
    pub locked_until: Option<Instant>,
}

const LOGIN_MAX_FAILS: u32 = 5;
const LOGIN_WINDOW: Duration = Duration::from_secs(10 * 60);
const LOGIN_LOCK: Duration = Duration::from_secs(5 * 60);

/// Публичные обёртки лимитера логина (использует шлюз :9020 для входа в 1С).
/// Ключ — произвольная строка; админка использует IP, шлюз — `onec:<ip>`.
pub fn login_limit_check(
    limits: &std::sync::Mutex<HashMap<String, LoginAttempt>>,
    key: &str,
) -> Option<Duration> {
    login_locked(limits, key)
}

pub fn login_limit_fail(
    limits: &std::sync::Mutex<HashMap<String, LoginAttempt>>,
    key: &str,
) {
    login_fail(limits, key)
}

pub fn login_limit_ok(
    limits: &std::sync::Mutex<HashMap<String, LoginAttempt>>,
    key: &str,
) {
    login_ok(limits, key)
}

fn login_locked(
    limits: &std::sync::Mutex<HashMap<String, LoginAttempt>>,
    ip: &str,
) -> Option<Duration> {
    let guard = limits.lock().ok()?;
    let a = guard.get(ip)?;
    if let Some(until) = a.locked_until {
        let now = Instant::now();
        if now < until {
            return Some(until - now);
        }
    }
    None
}

fn login_fail(limits: &std::sync::Mutex<HashMap<String, LoginAttempt>>, ip: &str) {
    if let Ok(mut guard) = limits.lock() {
        let now = Instant::now();
        let a = guard.entry(ip.to_string()).or_insert(LoginAttempt {
            fails: 0,
            window_start: now,
            locked_until: None,
        });
        if now.duration_since(a.window_start) > LOGIN_WINDOW {
            a.fails = 0;
            a.window_start = now;
            a.locked_until = None;
        }
        a.fails += 1;
        if a.fails >= LOGIN_MAX_FAILS {
            a.locked_until = Some(now + LOGIN_LOCK);
            tracing::warn!("auth: login locked for {ip} after {} fails", a.fails);
        }
    }
}

fn login_ok(limits: &std::sync::Mutex<HashMap<String, LoginAttempt>>, ip: &str) {
    if let Ok(mut guard) = limits.lock() {
        guard.remove(ip);
    }
}

// ─── middleware ───

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "unauthorized: login or valid Bearer token required" })),
    )
        .into_response()
}

fn forbidden() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "error": "forbidden: insufficient permissions" })),
    )
        .into_response()
}

pub async fn bearer_auth(
    State(state): State<Arc<AppState>>,
    mut req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    if !path.starts_with("/api/") || req.method() == axum::http::Method::OPTIONS {
        return next.run(req).await;
    }
    // NOTE: db guards are dropped BEFORE next.run — downstream handlers
    // lock the same mutex (deadlock otherwise).

    // Public login endpoint: always reachable (rate-limited inside the handler).
    if path == "/api/admin/auth/login" {
        return next.run(req).await;
    }

    // Публичный приём баг-репортов из приложения (без JWT, как heartbeat на шлюзе).
    if path == "/api/bug-reports" && req.method() == axum::http::Method::POST {
        return next.run(req).await;
    }

    // Страница скачивания: публичный JSON последнего релиза (без JWT).
    if path == "/api/download" {
        return next.run(req).await;
    }

    // Карта API: публичный список маршрутов с примерами (без JWT, как /api/bases).
    if path == "/api/api-map" {
        return next.run(req).await;
    }

    // OpenAPI документация: Swagger UI, спецификация (публичные, без JWT).
    if path == "/api/docs" || path == "/api/openapi.json" || path == "/api/openapi.yaml" {
        return next.run(req).await;
    }

    // Статические ассеты Swagger UI (вшиты в бинарник, публичные).
    if path.starts_with("/assets/docs/") {
        return next.run(req).await;
    }

    let bearer: Option<String> = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string());

    // Admin API: ALWAYS login/password (JWT). The legacy machine token
    // is for MCP clients only and is rejected here.
    if path.starts_with("/api/admin/") {
        let t = match bearer {
            Some(t) => t,
            None => return unauthorized(),
        };
        let db = state.db.lock().await;
        match decode_jwt(&db, &t) {
            Some(user) => {
                let ident = AuthIdentity::of(&db, user);
                tracing::debug!("auth: identity role={} user={}", ident.role, ident.username);
                drop(db);
                if let Some(deny) = check_access(&ident, &path, &req.method()) {
                    return deny;
                }
                req.extensions_mut().insert(ident);
                next.run(req).await
            }
            None => unauthorized(),
        }
    } else {
        // MCP gateway: open when token auth is OFF, Bearer (JWT or legacy
        // machine token) when ON.
        let mcp_open = {
            let db = state.db.lock().await;
            !is_auth_required(&db)
        };
        if mcp_open {
            req.extensions_mut().insert(AuthIdentity::guest());
            return next.run(req).await;
        }
        let t = match bearer {
            Some(t) => t,
            None => return unauthorized(),
        };
        let db = state.db.lock().await;
        let is_legacy = verify_token(&db, &t);
        let identity: Option<AuthIdentity> = if is_legacy {
            Some(AuthIdentity::system())
        } else {
            decode_jwt(&db, &t).map(|u| AuthIdentity::of(&db, u))
        };
        drop(db);
        let identity = match identity {
            Some(i) => i,
            None => return unauthorized(),
        };
        if let Some(deny) = check_access(&identity, &path, &req.method()) {
            return deny;
        }
        req.extensions_mut().insert(identity);
        next.run(req).await
    }
}

/// RBAC section check + viewer read-only rule.
/// Returns `Some(403)` on denial, `None` when allowed.
/// Which roles may mutate (non-GET) a path. Admin/operator write anywhere
/// their sections allow; prompter only edits agent/skill/pattern files;
/// viewer (and unknown roles) are read-only.
fn can_write(role: &str, path: &str) -> bool {
    match role {
        ROLE_ADMIN | ROLE_OPERATOR => true,
        ROLE_PROMPTER => {
            path.starts_with("/api/admin/agent-files/agents")
                || path.starts_with("/api/admin/agent-files/skills")
                || path.starts_with("/api/admin/agent-files/patterns")
                // Шлюз OpenCode: prompter правит только агентов и скилы.
                || (path.starts_with("/api/admin/opencode/")
                    && (path.contains("/agents/") || path.contains("/skills/")))
        }
        _ => false,
    }
}

fn check_access(
    identity: &AuthIdentity,
    path: &str,
    method: &axum::http::Method,
) -> Option<Response> {
    // Section check.
    let section = section_for(path).unwrap_or("dashboard");
    if !identity.system {
        let allowed = if section == "__self" {
            true
        } else if section == "__agent_files_any" {
            // Overview, tools reference, live backend view: any file-area
            // subsection or backend control suffices.
            AGENT_READ_SECTIONS
                .iter()
                .any(|s| identity.sections.iter().any(|x| x == *s))
        } else {
            identity.sections.iter().any(|s| s == section)
        };
        if !allowed {
            return Some(forbidden());
        }
        // Restricted roles: mutations need a matching can_write rule.
        // Section overrides can only *remove* sections, never grant write.
        let is_get = *method == axum::http::Method::GET;
        let self_pw = path == "/api/admin/auth/password";
        if !is_get && !self_pw && !can_write(&identity.role, path) {
            return Some(forbidden());
        }
    }
    None
}

// ─── handlers ───

#[derive(Debug, Deserialize)]
pub struct LoginBody {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub remember: bool,
}

/// POST /api/admin/auth/login — username/password → JWT. Rate-limited per IP.
pub async fn login_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<LoginBody>,
) -> Response {
    let ip = addr.ip().to_string();
    if let Some(wait) = login_locked(&state.login_limits, &ip) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": format!("too many attempts, retry in {}s", wait.as_secs()) })),
        )
            .into_response();
    }
    let (ok, token, identity) = {
        let db = state.db.lock().await;
        match find_user(&db, &body.username) {
            Some((user, hash)) if user.enabled && verify_password(&hash, &body.password) => {
                let ident = AuthIdentity::of(&db, user.clone());
                match issue_jwt(&db, &user, body.remember) {
                    Ok(t) => (true, Some(t), Some(ident)),
                    Err(e) => {
                        tracing::error!("auth: jwt issue failed: {e}");
                        (false, None, None)
                    }
                }
            }
            _ => (false, None, None),
        }
    };
    if !ok {
        login_fail(&state.login_limits, &ip);
        tracing::warn!("auth: failed login for {:?} from {ip}", body.username);
        // Same message either way (no user enumeration).
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid username or password" })),
        )
            .into_response();
    }
    login_ok(&state.login_limits, &ip);
    let ident = identity.unwrap();
    tracing::info!("auth: login {} ({})", ident.username, ident.role);
    (
        StatusCode::OK,
        Json(json!({
            "token": token.unwrap(),
            "username": ident.username,
            "role": ident.role,
            "sections": ident.sections,
        })),
    )
        .into_response()
}

/// GET /api/admin/auth/me — who am I (sections for menu filtering).
pub async fn me_handler(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<AuthIdentity>,
) -> Response {
    // Re-read from DB so disabled users / changed roles apply immediately.
    if ident.system {
        return Json(json!({ "username": ident.username, "role": "admin", "sections": SECTIONS, "system": true }))
            .into_response();
    }
    let username = ident.username.clone();
    let db = state.db.lock().await;
    match find_user(&db, &username) {
        Some((u, _)) if u.enabled => {
            let ident = AuthIdentity::of(&db, u);
            Json(json!({
                "username": ident.username,
                "role": ident.role,
                "sections": ident.sections,
                "system": false,
            }))
            .into_response()
        }
        _ => unauthorized(),
    }
}

#[derive(Debug, Deserialize)]
pub struct PasswordBody {
    pub old_password: String,
    pub new_password: String,
}

/// POST /api/admin/auth/password — change own password.
pub async fn password_handler(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<AuthIdentity>,
    Json(body): Json<PasswordBody>,
) -> Response {
    if ident.system {
        return unauthorized();
    }
    if body.new_password.len() < 6 || body.new_password.len() > 128 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "new password must be 6..128 chars" })),
        )
            .into_response();
    }
    let db = state.db.lock().await;
    let hash: String = match find_user(&db, &ident.username) {
        Some((u, h)) if u.enabled && verify_password(&h, &body.old_password) => {
            match hash_password(&body.new_password) {
                Ok(h) => h,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": e })),
                    )
                        .into_response()
                }
            }
        }
        _ => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "invalid old password" })),
            )
                .into_response()
        }
    };
    if db
        .conn
        .execute(
            "UPDATE users SET password_hash = ?1, updated_at = datetime('now') WHERE username = ?2",
            rusqlite::params![hash, ident.username],
        )
        .is_err()
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "update failed" })),
        )
            .into_response();
    }
    tracing::info!("auth: password changed for {}", ident.username);
    Json(json!({ "ok": true })).into_response()
}

/// POST /api/admin/auth/rotate — replace legacy API token (admin only).
pub async fn rotate_handler(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<AuthIdentity>,
) -> Response {
    // Admin-only is enforced by the section map; double-check for safety.
    if !(ident.system || ident.sections.iter().any(|s| s == "auth-manage")) {
        return forbidden();
    }
    let db = state.db.lock().await;
    match rotate(&db) {
        Ok(token) => {
            tracing::warn!("API token rotated");
            Json(json!({ "token": token })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

/// GET /api/admin/auth/token — current machine token (admin only) +
/// MCP-gateway enforcement flag (`auth_required` gates the MCP gateway only;
/// the admin API always requires login).
pub async fn token_handler(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<AuthIdentity>,
) -> Response {
    let db = state.db.lock().await;
    let required = is_auth_required(&db);
    let is_admin = ident.system || ident.sections.iter().any(|s| s == "auth-manage");
    if required && !is_admin {
        return forbidden();
    }
    Json(json!({
        "token": if is_admin { current_token(&db) } else { None::<String> },
        "auth_required": required,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rag_routes_map_to_agent_rag_section() {
        // Управление корпусом — привилегированная операция, отдельная секция.
        assert_eq!(
            section_for("/api/admin/agent-backend/rag/status"),
            Some("agent-rag")
        );
        assert_eq!(
            section_for("/api/admin/agent-backend/rag/documents"),
            Some("agent-rag")
        );
        assert_eq!(
            section_for("/api/admin/agent-backend/rag/reingest"),
            Some("agent-rag")
        );
    }

    #[test]
    fn other_agent_backend_routes_keep_their_sections() {
        // Соседние маршруты не должны уехать в секцию RAG.
        assert_eq!(
            section_for("/api/admin/agent-backend/status"),
            Some("agent-backend")
        );
        assert_eq!(section_for("/api/admin/agent-backend/env"), Some("env"));
        assert_eq!(
            section_for("/api/admin/agent-backend/stats/summary"),
            Some("dashboard")
        );
    }

    #[test]
    fn agent_rag_is_a_known_section() {
        assert!(SECTIONS.contains(&"agent-rag"));
        // Секция в базе оператора — по умолчанию.
        assert!(base_sections(ROLE_OPERATOR).contains(&"agent-rag".to_string()));
        // Viewer и prompter корпусом не управляют.
        assert!(!base_sections(ROLE_VIEWER).contains(&"agent-rag".to_string()));
        assert!(!base_sections(ROLE_PROMPTER).contains(&"agent-rag".to_string()));
    }
}
