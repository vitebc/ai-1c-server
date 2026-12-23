//! File management for the `1c-ai-agent` project:
//! `backend/agents/<name>/AGENT.md`, `backend/skills/<name>/SKILL.md`,
//! `backend/patterns/<name>.md`.
//!
//! Mirrors the backend's flat-frontmatter rules (`app/frontmatter.py`):
//! file must start with `---`, `key: value` lines (strings or `[a, b]`
//! lists), `#` comments skipped. `name` must match the folder/file name
//! (`^[a-z0-9-]+$`). Broken files are reported, never fatal.
//!
//! Project root comes from `server_settings(agent_project_root)`,
//! default `/root/project/ai-1c-server/agent` (monorepo subdir). All paths
//! are jailed inside it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::{
    extract::{Extension, Path as AxPath, State},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::super::AppState;

/// Parse bases.conf format: "name=url;name2=url2" with comments (#) and validation.
pub fn parse_bases_lines_pub(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Сначала убираем комментарии (строки, начинающиеся с #), чтобы `;` внутри
    // комментария не разрезал данные.
    let no_comments: Vec<&str> = raw
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    for line in &no_comments {
        for chunk_raw in line.split(';') {
            let chunk = chunk_raw.trim();
            if chunk.is_empty() {
                continue;
            }
            if let Some((name, url)) = chunk.split_once('=') {
                let name = name.trim().to_lowercase();
                let url = url.trim();
                let name_ok =
                    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if name_ok && (url.starts_with("http://") || url.starts_with("https://")) {
                    out.push((name, url.to_string()));
                }
            }
        }
    }
    out
}

/// Default project root follows the server process owner:
/// `$HOME/project/ai-1c-server/agent` (e.g. `/root/...` or `/home/test/...`).
/// Monorepo: the `1c-ai-agent` project lives in the `agent/` subdirectory.
/// Overridable via `server_settings(agent_project_root)`.
pub fn default_root() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    PathBuf::from(home).join("project/ai-1c-server/agent")
}

/// Tool names known to the agent backend (mock + live + built-in).
/// Used for the editor multiselect; unknown names are only warned about.
pub const KNOWN_TOOLS: &[&str] = &[
    "execute_select",
    "get_counterparty",
    "get_metadata_structure",
    "get_pattern",
    "get_stock_balance",
    "list_metadata_objects",
    "run_skd_report",
    "search_knowledge_base",
    "validate_query",
];

pub fn project_root(db: &crate::db::Database) -> PathBuf {
    let custom: Option<String> = db
        .conn
        .query_row(
            "SELECT value FROM server_settings WHERE key = 'agent_project_root'",
            [],
            |row| row.get(0),
        )
        .ok();
    custom.map(PathBuf::from).unwrap_or_else(default_root)
}

fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn jail(root: &Path, rel: &Path) -> Result<PathBuf, String> {
    let joined = root.join(rel);
    // Lexical containment check (no symlink following needed: we never
    // create symlinks, and `..` components are rejected by name validation;
    // this is a second layer).
    let root_c = root.components().collect::<Vec<_>>();
    let mut cur: Vec<std::path::Component> = Vec::new();
    for comp in joined.components() {
        match comp {
            std::path::Component::ParentDir => {
                cur.pop();
            }
            std::path::Component::CurDir => {}
            c => cur.push(c),
        }
    }
    let norm: PathBuf = cur.iter().collect();
    if norm.starts_with(root) && norm != PathBuf::from(root_c.iter().collect::<PathBuf>()) {
        Ok(norm)
    } else {
        Err("path escapes project root".into())
    }
}

// ─── frontmatter (mirror of app/frontmatter.py) ─────────────────────

fn parse_value(raw: &str) -> Result<Value, String> {
    let raw = raw.trim();
    if let Some(inner) = raw.strip_prefix('[') {
        let inner = inner
            .strip_suffix(']')
            .ok_or_else(|| "list is missing closing ']'".to_string())?;
        let items: Vec<Value> = inner
            .split(',')
            .map(|p| p.trim().trim_matches(|c| c == '\'' || c == '"'))
            .filter(|p| !p.is_empty())
            .map(|p| Value::String(p.to_string()))
            .collect();
        return Ok(Value::Array(items));
    }
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        return Ok(Value::String(raw[1..raw.len() - 1].to_string()));
    }
    // YAML-bool (без кавычек): зеркалит app/frontmatter.py.
    if raw == "true" || raw == "false" {
        return Ok(Value::Bool(raw == "true"));
    }
    Ok(Value::String(raw.to_string()))
}

fn parse_frontmatter(text: &str) -> Result<(HashMap<String, Value>, String), String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.first().map(|l| l.trim()) != Some("---") {
        return Err("file must start with '---'".into());
    }
    let end = lines
        .iter()
        .skip(1)
        .position(|l| l.trim() == "---")
        .ok_or_else(|| "missing closing '---'".to_string())?
        + 1;
    let mut meta = HashMap::new();
    for raw in &lines[1..end] {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let (k, v) = t
            .split_once(':')
            .ok_or_else(|| format!("frontmatter line without ':': {t:?}"))?;
        meta.insert(
            k.trim().to_string(),
            parse_value(v).map_err(|e| format!("key {:?}: {e}", k.trim()))?,
        );
    }
    Ok((meta, lines[end + 1..].join("\n").trim().to_string()))
}

fn render_list(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

/// Canonical AGENT.md field order: name, title, description, tools, skills, mcp, restricted, bases, users, model, provider.
fn render_agent_file(
    name: &str,
    title: &str,
    description: &str,
    tools: &[String],
    skills: &[String],
    mcp: &[String],
    restricted: bool,
    bases: &[String],
    users: &[String],
    model: &str,
    provider: &str,
    body: &str,
) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("name: {name}\n"));
    out.push_str(&format!("title: {title}\n"));
    out.push_str(&format!("description: {description}\n"));
    out.push_str(&format!("tools: {}\n", render_list(tools)));
    out.push_str(&format!("skills: {}\n", render_list(skills)));
    out.push_str(&format!("mcp: {}\n", render_list(mcp)));
    if restricted {
        out.push_str("restricted: true\n");
    }
    out.push_str(&format!("bases: {}\n", render_list(bases)));
    out.push_str(&format!("users: {}\n", render_list(users)));
    out.push_str(&format!("model: {model}\n"));
    out.push_str(&format!("provider: {provider}\n"));
    out.push_str("---\n");
    if body.trim().is_empty() {
        out.push('\n');
    } else {
        out.push_str(&format!("\n{}\n", body.trim()));
    }
    out
}
fn render_frontmatter(
    meta: &[(String, String)],
    lists: &HashMap<String, Vec<String>>,
    body: &str,
) -> String {
    let mut out = String::from("---\n");
    for (k, v) in meta {
        out.push_str(&format!("{k}: {v}\n"));
    }
    let mut keys: Vec<&String> = lists.keys().collect();
    keys.sort();
    for k in keys {
        let items = &lists[k];
        out.push_str(&format!("{k}: [{}]\n", items.join(", ")));
    }
    out.push_str("---\n");
    if body.trim().is_empty() {
        out.push('\n');
    } else {
        out.push_str(&format!("\n{}\n", body.trim()));
    }
    out
}

fn meta_str(meta: &HashMap<String, Value>, key: &str) -> String {
    meta.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn meta_list(meta: &HashMap<String, Value>, key: &str) -> Vec<String> {
    match meta.get(key) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn meta_bool(meta: &HashMap<String, Value>, key: &str) -> bool {
    match meta.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.trim() == "true",
        _ => false,
    }
}

/// `enabled` паттерна: ключа нет — включён, булево — как есть, строка — как в
/// `app/patterns/loader.py` ('false'/'0'/'no'/'off' — выключен). Парсер
/// frontmatter отдаёт безкавычное `enabled: false` как Bool, а не строку.
fn meta_enabled(meta: &HashMap<String, Value>) -> bool {
    match meta.get("enabled") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !matches!(
            s.trim().to_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        ),
        Some(_) => true,
    }
}

// ─── DTOs ───────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct AgentItem {
    pub name: String,
    pub title: String,
    pub description: String,
    pub tools: Vec<String>,
    pub skills: Vec<String>,
    pub mcp: Vec<String>,
    /// restricted=true — агент недоступен никому (переопределяет bases/users).
    #[serde(default)]
    pub restricted: bool,
    /// Ограничение доступности (пусто = всем): имена баз из мапы ONEC_BASES.
    #[serde(default)]
    pub bases: Vec<String>,
    /// Ограничение доступности (пусто = всем): пользователи 1С (onec_id).
    #[serde(default)]
    pub users: Vec<String>,
    pub model: String,
    pub provider: String,
    pub body: String,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SkillItem {
    pub name: String,
    pub description: String,
    pub tools: Vec<String>,
    pub body: String,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PatternItem {
    pub name: String,
    pub description: String,
    pub body: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub error: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub root: String,
    pub root_exists: bool,
    pub agents: Vec<AgentItem>,
    pub skills: Vec<SkillItem>,
    pub patterns: Vec<PatternItem>,
}

#[derive(Debug, Deserialize)]
pub struct AgentBody {
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    /// Accepts a single string (legacy UI / `mcp: default`), a comma
    /// string, or a list — mirrors the agent backend (`mcp: [a, b]`).
    #[serde(default, deserialize_with = "de_mcp")]
    pub mcp: Vec<String>,
    /// restricted=true — агент недоступен никому (переопределяет bases/users).
    #[serde(default)]
    pub restricted: bool,
    /// Доступность по базам (пусто = всем): имена из мапы ONEC_BASES.
    #[serde(default)]
    pub bases: Vec<String>,
    /// Доступность по пользователям 1С (пусто = всем): onec_id.
    #[serde(default)]
    pub users: Vec<String>,
    pub model: Option<String>,
    /// Model provider name (our model_providers table). The agent backend
    /// ignores unknown keys, so this is forward-compatible storage.
    pub provider: Option<String>,
    #[serde(default)]
    pub body: String,
}

/// String-or-list deserializer for the agent `mcp` field.
fn de_mcp<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let v = Option::<Value>::deserialize(deserializer)?;
    Ok(match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(s)) => split_mcp(&s),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str())
            .flat_map(|s| split_mcp(s))
            .collect(),
        _ => Vec::new(),
    })
}

fn split_mcp(s: &str) -> Vec<String> {
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Access lists (bases/users): trim, drop empties/duplicates. Empty result =
/// «доступно всем» — валидное состояние, не ошибка.
fn normalize_access_list(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for s in raw
        .iter()
        .flat_map(|x| x.split(',').map(|p| p.trim().to_string()))
    {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Provider name: single line, 0..64 chars (empty = backend default).
fn normalize_provider(raw: Option<String>) -> Result<String, String> {
    let p = raw.unwrap_or_default().trim().to_string();
    if p.contains('\n') || p.len() > 64 {
        return Err("invalid provider: single line, max 64 chars".into());
    }
    Ok(p)
}

/// Backend rule (`agents/loader.py`): each entry `^[a-z0-9]+(-[a-z0-9]+)*$`.
/// Empty selection falls back to `["default"]`.
fn normalize_mcp(raw: Vec<String>) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for m in raw.iter().flat_map(|s| split_mcp(s)) {
        let ok = !m.starts_with('-')
            && !m.ends_with('-')
            && m.split('-').all(|p| {
                !p.is_empty()
                    && p.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            });
        if !ok {
            return Err(format!("invalid mcp entry {m:?}: use [a-z0-9-]"));
        }
        if !out.contains(&m) {
            out.push(m);
        }
    }
    if out.is_empty() {
        out.push("default".into());
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct SkillBody {
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct PatternBody {
    pub name: String,
    pub description: Option<String>,
    /// enabled в frontmatter; None = не менять (toggle идёт отдельным эндпоинтом).
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub body: String,
}

/// Значение `enabled` для frontmatter паттерна (строка 'true'/'false').
fn pattern_enabled_value(enabled: bool) -> String {
    if enabled {
        "true".into()
    } else {
        "false".into()
    }
}

// ─── readers ────────────────────────────────────────────────────────

fn read_agent(dir: &Path) -> AgentItem {
    let name = dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let path = dir.join("AGENT.md");
    let blank = AgentItem {
        name: name.clone(),
        title: String::new(),
        description: String::new(),
        tools: Vec::new(),
        skills: Vec::new(),
        mcp: Vec::new(),
        restricted: false,
        bases: Vec::new(),
        users: Vec::new(),
        model: String::new(),
        provider: String::new(),
        body: String::new(),
        error: None,
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            let mut b = blank;
            b.error = Some(format!("unreadable: {e}"));
            return b;
        }
    };
    let (meta, body) = match parse_frontmatter(&text) {
        Ok(x) => x,
        Err(e) => {
            let mut b = blank;
            b.body = text;
            b.error = Some(e);
            return b;
        }
    };
    let fname = meta_str(&meta, "name");
    let mut item = AgentItem {
        title: meta_str(&meta, "title"),
        description: meta_str(&meta, "description"),
        tools: meta_list(&meta, "tools"),
        skills: meta_list(&meta, "skills"),
        mcp: meta_list(&meta, "mcp"),
        restricted: meta_bool(&meta, "restricted"),
        bases: meta_list(&meta, "bases"),
        users: meta_list(&meta, "users"),
        model: meta_str(&meta, "model"),
        provider: meta_str(&meta, "provider"),
        body,
        error: None,
        ..blank
    };
    if !fname.is_empty() && fname != name {
        item.error = Some(format!("frontmatter name {fname:?} != folder {name:?}"));
    }
    item
}

fn read_skill(dir: &Path) -> SkillItem {
    let name = dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let path = dir.join("SKILL.md");
    let blank = SkillItem {
        name: name.clone(),
        description: String::new(),
        tools: Vec::new(),
        body: String::new(),
        error: None,
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            let mut b = blank;
            b.error = Some(format!("unreadable: {e}"));
            return b;
        }
    };
    let (meta, body) = match parse_frontmatter(&text) {
        Ok(x) => x,
        Err(e) => {
            let mut b = blank;
            b.body = text;
            b.error = Some(e);
            return b;
        }
    };
    let fname = meta_str(&meta, "name");
    let mut item = SkillItem {
        description: meta_str(&meta, "description"),
        tools: meta_list(&meta, "tools"),
        body,
        error: None,
        ..blank
    };
    if !fname.is_empty() && fname != name {
        item.error = Some(format!("frontmatter name {fname:?} != folder {name:?}"));
    }
    item
}

fn read_pattern(path: &Path) -> PatternItem {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let blank = PatternItem {
        name: name.clone(),
        description: String::new(),
        body: String::new(),
        enabled: true, // дефолт — включён; реальный флаг ниже из frontmatter
        error: None,
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            let mut b = blank;
            b.error = Some(format!("unreadable: {e}"));
            return b;
        }
    };
    let (meta, body) = match parse_frontmatter(&text) {
        Ok(x) => x,
        Err(e) => {
            let mut b = blank;
            b.body = text;
            b.error = Some(e);
            return b;
        }
    };
    let fname = meta_str(&meta, "name");
    // enabled: парсер frontmatter читает безкавычное false как Bool (раньше
    // здесь ждали строку — флаг всегда выходил true, и тумблер «не работал»).
    let enabled = meta_enabled(&meta);
    let mut item = PatternItem {
        description: meta_str(&meta, "description"),
        body,
        enabled,
        error: None,
        ..blank
    };
    if !fname.is_empty() && fname != name {
        item.error = Some(format!("frontmatter name {fname:?} != file {name:?}"));
    }
    item
}

fn list_dirs_sorted(dir: &Path) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .map(|n| n.to_string_lossy().starts_with('.'))
                    .unwrap_or(true)
        })
        .collect();
    out.sort();
    out
}

fn list_patterns_sorted(dir: &Path) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().map(|x| x == "md").unwrap_or(false)
                && p.file_stem().map(|n| n != "README").unwrap_or(false)
        })
        .collect();
    out.sort();
    out
}

// ─── handlers ───────────────────────────────────────────────────────

pub async fn overview(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
) -> Json<Overview> {
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let can = |s: &str| ident.system || ident.sections.iter().any(|x| x == s);
    let agents_dir = root.join("backend/agents");
    let skills_dir = root.join("backend/skills");
    let patterns_dir = root.join("backend/patterns");
    Json(Overview {
        root: root.to_string_lossy().to_string(),
        root_exists: root.is_dir(),
        agents: if can("agent-agents") {
            list_dirs_sorted(&agents_dir)
                .iter()
                .filter(|p| {
                    p.file_name()
                        .map(|n| n != "AGENT.md" && !n.to_string_lossy().starts_with('.'))
                        .unwrap_or(false)
                })
                .map(|p| read_agent(p))
                .collect()
        } else {
            Vec::new()
        },
        skills: if can("agent-skills") {
            list_dirs_sorted(&skills_dir)
                .iter()
                .map(|p| read_skill(p))
                .collect()
        } else {
            Vec::new()
        },
        patterns: if can("agent-patterns") {
            list_patterns_sorted(&patterns_dir)
                .iter()
                .map(|p| read_pattern(p))
                .collect()
        } else {
            Vec::new()
        },
    })
}

pub async fn known_tools() -> Json<Vec<String>> {
    Json(KNOWN_TOOLS.iter().map(|s| s.to_string()).collect())
}

/// GET /agent-files/mcp-options — names + running flags of enabled MCP
/// servers for the agent editor multiselect. No commands/URLs/env leak;
/// readable by any agent file-area holder (`__agent_files_any`).
pub async fn mcp_options(State(state): State<Arc<AppState>>) -> Json<Value> {
    let rows: Vec<(String, String)> = {
        let db = state.db.lock().await;
        let prepared = db
            .conn
            .prepare("SELECT id, name FROM mcp_servers WHERE enabled = 1 ORDER BY name");
        match prepared {
            Ok(mut stmt) => stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map(|r| r.flatten().collect())
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    };
    let mut servers = Vec::new();
    for (id, name) in rows {
        servers.push(json!({ "name": name, "running": state.mcp.is_running(&id).await }));
    }
    Json(json!({ "servers": servers }))
}

fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
    }
    std::fs::write(path, content).map_err(|e| format!("write: {e}"))
}

// ─── agents CRUD ───

pub async fn create_agent(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    Json(body): Json<AgentBody>,
) -> Result<Json<AgentItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    let name = body.name.trim().to_string();
    if !is_valid_name(&name) {
        return Err(
            super::BadRequest("name must match ^[a-z0-9-]+$ (max 64)".into()).into_response(),
        );
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let dir = jail(&root, &PathBuf::from(format!("backend/agents/{name}")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if dir.exists() {
        return Err(super::BadRequest(format!("agent {name:?} already exists")).into_response());
    }
    let mcp = normalize_mcp(body.mcp).map_err(|e| super::BadRequest(e).into_response())?;
    let provider =
        normalize_provider(body.provider).map_err(|e| super::BadRequest(e).into_response())?;
    let content = render_agent_file(
        &name,
        &body.title.unwrap_or_default(),
        &body.description.unwrap_or_default(),
        &body.tools,
        &body.skills,
        &mcp,
        body.restricted,
        &normalize_access_list(&body.bases),
        &normalize_access_list(&body.users),
        &body.model.unwrap_or_default(),
        &provider,
        &body.body,
    );
    write_file(&dir.join("AGENT.md"), &content)
        .map_err(|e| super::AppError::msg(e).into_response())?;
    tracing::info!("agent-files: created agent {name}");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "agent",
            &name,
            "create",
            &format!("backend/agents/{name}"),
        );
    }
    Ok(Json(read_agent(&dir)))
}

pub async fn update_agent(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
    Json(body): Json<AgentBody>,
) -> Result<Json<AgentItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let new_name = body.name.trim().to_string();
    if !is_valid_name(&new_name) {
        return Err(
            super::BadRequest("name must match ^[a-z0-9-]+$ (max 64)".into()).into_response(),
        );
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let dir = jail(&root, &PathBuf::from(format!("backend/agents/{name}")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !dir.join("AGENT.md").is_file() {
        return Err(super::NotFound.into_response());
    }
    // Rename = move directory (frontmatter name follows).
    let final_dir = if new_name != name {
        let target = jail(&root, &PathBuf::from(format!("backend/agents/{new_name}")))
            .map_err(|e| super::BadRequest(e).into_response())?;
        if target.exists() {
            return Err(
                super::BadRequest(format!("agent {new_name:?} already exists")).into_response(),
            );
        }
        std::fs::rename(&dir, &target)
            .map_err(|e| super::AppError::msg(format!("rename: {e}")).into_response())?;
        tracing::info!("agent-files: renamed agent {name} -> {new_name}");
        target
    } else {
        dir
    };
    let mcp = normalize_mcp(body.mcp).map_err(|e| super::BadRequest(e).into_response())?;
    let provider =
        normalize_provider(body.provider).map_err(|e| super::BadRequest(e).into_response())?;
    let content = render_agent_file(
        &new_name,
        &body.title.unwrap_or_default(),
        &body.description.unwrap_or_default(),
        &body.tools,
        &body.skills,
        &mcp,
        body.restricted,
        &normalize_access_list(&body.bases),
        &normalize_access_list(&body.users),
        &body.model.unwrap_or_default(),
        &provider,
        &body.body,
    );
    write_file(&final_dir.join("AGENT.md"), &content)
        .map_err(|e| super::AppError::msg(e).into_response())?;
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "agent",
            &new_name,
            "update",
            &format!("backend/agents/{new_name}"),
        );
    }
    Ok(Json(read_agent(&final_dir)))
}

pub async fn delete_agent(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let dir = jail(&root, &PathBuf::from(format!("backend/agents/{name}")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !dir.join("AGENT.md").is_file() {
        return Err(super::NotFound.into_response());
    }
    std::fs::remove_dir_all(&dir)
        .map_err(|e| super::AppError::msg(format!("delete: {e}")).into_response())?;
    tracing::warn!("agent-files: deleted agent {name}");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "agent",
            &name,
            "delete",
            &format!("backend/agents/{name}"),
        );
    }
    Ok(Json(json!({ "ok": true })))
}

// ─── skills CRUD ───

pub async fn create_skill(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    Json(body): Json<SkillBody>,
) -> Result<Json<SkillItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    let name = body.name.trim().to_string();
    if !is_valid_name(&name) {
        return Err(
            super::BadRequest("name must match ^[a-z0-9-]+$ (max 64)".into()).into_response(),
        );
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let dir = jail(&root, &PathBuf::from(format!("backend/skills/{name}")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if dir.exists() {
        return Err(super::BadRequest(format!("skill {name:?} already exists")).into_response());
    }
    let meta = vec![
        ("name".into(), name.clone()),
        ("description".into(), body.description.unwrap_or_default()),
    ];
    let mut lists = HashMap::new();
    lists.insert("tools".to_string(), body.tools);
    let content = render_frontmatter(&meta, &lists, &body.body);
    write_file(&dir.join("SKILL.md"), &content)
        .map_err(|e| super::AppError::msg(e).into_response())?;
    tracing::info!("agent-files: created skill {name}");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "skill",
            &name,
            "create",
            &format!("backend/skills/{name}"),
        );
    }
    Ok(Json(read_skill(&dir)))
}

pub async fn update_skill(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
    Json(body): Json<SkillBody>,
) -> Result<Json<SkillItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let new_name = body.name.trim().to_string();
    if !is_valid_name(&new_name) {
        return Err(
            super::BadRequest("name must match ^[a-z0-9-]+$ (max 64)".into()).into_response(),
        );
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let dir = jail(&root, &PathBuf::from(format!("backend/skills/{name}")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !dir.join("SKILL.md").is_file() {
        return Err(super::NotFound.into_response());
    }
    let final_dir = if new_name != name {
        let target = jail(&root, &PathBuf::from(format!("backend/skills/{new_name}")))
            .map_err(|e| super::BadRequest(e).into_response())?;
        if target.exists() {
            return Err(
                super::BadRequest(format!("skill {new_name:?} already exists")).into_response(),
            );
        }
        std::fs::rename(&dir, &target)
            .map_err(|e| super::AppError::msg(format!("rename: {e}")).into_response())?;
        tracing::info!("agent-files: renamed skill {name} -> {new_name}");
        target
    } else {
        dir
    };
    let meta = vec![
        ("name".into(), new_name.clone()),
        ("description".into(), body.description.unwrap_or_default()),
    ];
    let mut lists = HashMap::new();
    lists.insert("tools".to_string(), body.tools);
    let content = render_frontmatter(&meta, &lists, &body.body);
    write_file(&final_dir.join("SKILL.md"), &content)
        .map_err(|e| super::AppError::msg(e).into_response())?;
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "skill",
            &new_name,
            "update",
            &format!("backend/skills/{new_name}"),
        );
    }
    Ok(Json(read_skill(&final_dir)))
}

pub async fn delete_skill(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let dir = jail(&root, &PathBuf::from(format!("backend/skills/{name}")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !dir.join("SKILL.md").is_file() {
        return Err(super::NotFound.into_response());
    }
    std::fs::remove_dir_all(&dir)
        .map_err(|e| super::AppError::msg(format!("delete: {e}")).into_response())?;
    tracing::warn!("agent-files: deleted skill {name}");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "skill",
            &name,
            "delete",
            &format!("backend/skills/{name}"),
        );
    }
    Ok(Json(json!({ "ok": true })))
}

// ─── patterns CRUD (single .md files) ───

pub async fn create_pattern(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    Json(body): Json<PatternBody>,
) -> Result<Json<PatternItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    let name = body.name.trim().to_string();
    if !is_valid_name(&name) {
        return Err(
            super::BadRequest("name must match ^[a-z0-9-]+$ (max 64)".into()).into_response(),
        );
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let path = jail(&root, &PathBuf::from(format!("backend/patterns/{name}.md")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if path.exists() {
        return Err(super::BadRequest(format!("pattern {name:?} already exists")).into_response());
    }
    let enabled = body.enabled.unwrap_or(true);
    let meta = vec![
        ("name".into(), name.clone()),
        ("description".into(), body.description.unwrap_or_default()),
        ("enabled".into(), pattern_enabled_value(enabled)),
    ];
    let content = render_frontmatter(&meta, &HashMap::new(), &body.body);
    write_file(&path, &content).map_err(|e| super::AppError::msg(e).into_response())?;
    tracing::info!("agent-files: created pattern {name} (enabled={enabled})");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "pattern",
            &name,
            "create",
            &format!("backend/patterns/{name}.md"),
        );
    }
    Ok(Json(read_pattern(&path)))
}

pub async fn update_pattern(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
    Json(body): Json<PatternBody>,
) -> Result<Json<PatternItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let new_name = body.name.trim().to_string();
    if !is_valid_name(&new_name) {
        return Err(
            super::BadRequest("name must match ^[a-z0-9-]+$ (max 64)".into()).into_response(),
        );
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let path = jail(&root, &PathBuf::from(format!("backend/patterns/{name}.md")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !path.is_file() {
        return Err(super::NotFound.into_response());
    }
    let final_path = if new_name != name {
        let target = jail(
            &root,
            &PathBuf::from(format!("backend/patterns/{new_name}.md")),
        )
        .map_err(|e| super::BadRequest(e).into_response())?;
        if target.exists() {
            return Err(
                super::BadRequest(format!("pattern {new_name:?} already exists")).into_response(),
            );
        }
        std::fs::rename(&path, &target)
            .map_err(|e| super::AppError::msg(format!("rename: {e}")).into_response())?;
        tracing::info!("agent-files: renamed pattern {name} -> {new_name}");
        target
    } else {
        path
    };
    let enabled = match body.enabled {
        Some(e) => e,
        None => read_pattern(&final_path).enabled, // не передан — как есть в файле
    };
    let meta = vec![
        ("name".into(), new_name.clone()),
        ("description".into(), body.description.unwrap_or_default()),
        ("enabled".into(), pattern_enabled_value(enabled)),
    ];
    let content = render_frontmatter(&meta, &HashMap::new(), &body.body);
    write_file(&final_path, &content).map_err(|e| super::AppError::msg(e).into_response())?;
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "pattern",
            &new_name,
            "update",
            &format!("backend/patterns/{new_name}.md"),
        );
    }
    Ok(Json(read_pattern(&final_path)))
}

/// POST /agent-files/patterns/{name}/toggle — быстро переключить enabled,
/// не трогая остальной frontmatter и тело. Агент видит только включённые.
pub async fn toggle_pattern(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
) -> Result<Json<PatternItem>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let path = jail(&root, &PathBuf::from(format!("backend/patterns/{name}.md")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !path.is_file() {
        return Err(super::NotFound.into_response());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| super::AppError::msg(format!("read: {e}")).into_response())?;
    let new_line = if read_pattern(&path).enabled {
        "enabled: false"
    } else {
        "enabled: true"
    };
    let text = match text
        .lines()
        .position(|l| l.trim_start().starts_with("enabled:"))
    {
        Some(i) => {
            let mut lines: Vec<&str> = text.lines().collect();
            lines[i] = new_line;
            let mut out = lines.join("\n");
            if text.ends_with('\n') {
                out.push('\n');
            }
            out
        }
        None => {
            // Флага нет — вставляем после строки description (или name).
            let mut out = String::new();
            let mut inserted = false;
            for l in text.lines() {
                out.push_str(l);
                out.push('\n');
                if !inserted && l.trim_start().starts_with("description:") {
                    out.push_str(new_line);
                    out.push('\n');
                    inserted = true;
                }
            }
            if !inserted {
                // description нет — после name.
                let mut lines: Vec<&str> = text.lines().collect();
                out.clear();
                for (i, l) in lines.iter().enumerate() {
                    out.push_str(l);
                    out.push('\n');
                    if !inserted && l.trim_start().starts_with("name:") {
                        out.push_str(new_line);
                        out.push('\n');
                        inserted = true;
                        let _ = i;
                    }
                }
            }
            out
        }
    };
    write_file(&path, &text).map_err(|e| super::AppError::msg(e).into_response())?;
    tracing::info!("agent-files: toggled pattern {name} -> {new_line}");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "pattern",
            &name,
            "toggle",
            &format!("backend/patterns/{name}.md"),
        );
    }
    Ok(Json(read_pattern(&path)))
}

pub async fn delete_pattern(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(name): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !is_valid_name(&name) {
        return Err(super::BadRequest("invalid name".into()).into_response());
    }
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };
    let path = jail(&root, &PathBuf::from(format!("backend/patterns/{name}.md")))
        .map_err(|e| super::BadRequest(e).into_response())?;
    if !path.is_file() {
        return Err(super::NotFound.into_response());
    }
    std::fs::remove_file(&path)
        .map_err(|e| super::AppError::msg(format!("delete: {e}")).into_response())?;
    tracing::warn!("agent-files: deleted pattern {name}");
    {
        let db = state.db.lock().await;
        super::agent_audit::commit_and_record(
            &state,
            &db,
            &ident.user_id,
            &ident.username,
            "pattern",
            &name,
            "delete",
            &format!("backend/patterns/{name}.md"),
        );
    }
    Ok(Json(json!({ "ok": true })))
}

// ─── base-users: пользователи 1С из базы (тулза get_users) ──────────────

/// Кэш ответов get_users на базу: имя/URL → (время, список). TTL 5 минут —
/// состав пользователей в базе меняется редко, а запрос идёт к живой 1С.
static BASE_USERS_CACHE: std::sync::LazyLock<
    std::sync::Mutex<HashMap<String, (std::time::Instant, Vec<String>)>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

const BASE_USERS_TTL: std::time::Duration = std::time::Duration::from_secs(300);

fn dotenv_value(root: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(root.join(".env")).ok()?;
    for line in text.lines() {
        let t = line.trim().strip_prefix("export ").unwrap_or(line.trim());
        if let Some((k, v)) = t.split_once('=') {
            if k.trim() == key {
                let mut v = v.trim().to_string();
                if v.len() >= 2
                    && ((v.starts_with('"') && v.ends_with('"'))
                        || (v.starts_with('\'') && v.ends_with('\'')))
                {
                    v = v[1..v.len() - 1].to_string();
                }
                return if v.is_empty() { None } else { Some(v) };
            }
        }
    }
    None
}

/// Public wrapper for dotenv_value to use from other modules.
pub fn dotenv_value_pub(root: &Path, key: &str) -> Option<String> {
    dotenv_value(root, key)
}

/// Разобрать "имя=url;..." (формат ONEC_BASES). Мусорные записи пропускаются.
fn parse_bases_env(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in raw.split(';') {
        if let Some((name, url)) = part.trim().split_once('=') {
            let name = name.trim().to_lowercase();
            let url = url.trim().to_string();
            if !name.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
                out.push((name, url));
            }
        }
    }
    out
}

/// GET /agent-files/base-users?base={name|url} — уникальные пользователи 1С
/// из базы через её тулзу `get_users` (Basic auth MCP_ONEC_USERNAME/PASSWORD
/// из .env проекта). Дедуп: trim + case-insensitive, регистр первого вхождения.
pub async fn base_users(
    State(state): State<Arc<AppState>>,
    Extension(_ident): Extension<crate::auth::AuthIdentity>,
    axum::extract::Query(qs): axum::extract::Query<HashMap<String, String>>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let base = qs
        .get("base")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let base = match base {
        Some(b) => b,
        None => {
            return Err(
                super::BadRequest("нужен параметр ?base={имя из мапы или URL}".into())
                    .into_response(),
            )
        }
    };
    let root = {
        let db = state.db.lock().await;
        project_root(&db)
    };

    // Кэш: сначала по имени, потом по URL (одна база — один ответ).
    {
        let cache = BASE_USERS_CACHE.lock().unwrap();
        if let Some((at, users)) = cache.get(&base) {
            if at.elapsed() < BASE_USERS_TTL {
                return Ok(Json(
                    json!({ "base": base, "cached": true, "users": users }),
                ));
            }
        }
    }

    // Резолв: имя из мапы (bases.conf → ONEC_BASES из .env) или прямой URL.
    let resolve = || -> Result<String, String> {
        if base.starts_with("http://") || base.starts_with("https://") {
            return Ok(base.clone());
        }
        let conf = root.join("backend").join("bases.conf");
        if conf.is_file() {
            let text = std::fs::read_to_string(&conf).unwrap_or_default();
            for (name, url) in super::agent_files::parse_bases_lines_pub(&text) {
                if name == base.to_lowercase() {
                    return Ok(url);
                }
            }
        }
        if let Some(raw) = dotenv_value(&root, "ONEC_BASES") {
            for (name, url) in parse_bases_env(&raw) {
                if name == base.to_lowercase() {
                    return Ok(url);
                }
            }
        }
        Err(format!(
            "база {base:?} не найдена в мапе ONEC_BASES (bases.conf / .env)"
        ))
    };
    let url = match resolve() {
        Ok(u) => u,
        Err(e) => return Err(super::BadRequest(e).into_response()),
    };

    let username = dotenv_value(&root, "MCP_ONEC_USERNAME").unwrap_or_default();
    let password = dotenv_value(&root, "MCP_ONEC_PASSWORD").unwrap_or_default();
    if username.is_empty() || password.is_empty() {
        return Err(super::BadRequest(
            "в .env проекта нет MCP_ONEC_USERNAME/MCP_ONEC_PASSWORD".into(),
        )
        .into_response());
    }

    let rpc_url = format!("{}/hs/mcp/rpc", url.trim_end_matches('/'));
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "get_users", "arguments": {} },
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| super::BadRequest(format!("http client: {e}")).into_response())?;
    let resp = client
        .post(&rpc_url)
        .basic_auth(username, Some(password))
        .json(&payload)
        .send()
        .await
        .map_err(|e| {
            super::BadRequest(format!("база недоступна ({rpc_url}): {e}")).into_response()
        })?;
    let status = resp.status();
    let body: Value = resp.json().await.map_err(|e| {
        super::BadRequest(format!("база вернула не-JSON (HTTP {status}): {e}")).into_response()
    })?;
    if !status.is_success() {
        return Err(
            super::BadRequest(format!("база вернула HTTP {status}: {}", body.to_string()))
                .into_response(),
        );
    }
    // JSON-RPC: result.content[0].text → {"users": "a, b, c"} (строка).
    let text = body
        .get("result")
        .and_then(|r| r.get("content"))
        .and_then(|c| c.get(0))
        .and_then(|b| b.get("text"))
        .and_then(|t| t.as_str())
        .ok_or_else(|| {
            super::BadRequest("в ответе get_users нет result.content[0].text".into())
                .into_response()
        })?;
    let inner: Value = serde_json::from_str(text)
        .map_err(|e| super::BadRequest(format!("ответ get_users не JSON: {e}")).into_response())?;
    let raw_users = inner.get("users").and_then(|u| u.as_str()).ok_or_else(|| {
        super::BadRequest("в ответе get_users нет поля users".into()).into_response()
    })?;
    // Дедуп: trim + case-insensitive (регистр первого вхождения сохраняется).
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut users: Vec<String> = Vec::new();
    for part in raw_users.split(',') {
        let u = part.trim().to_string();
        if u.is_empty() {
            continue;
        }
        if seen.insert(u.to_lowercase()) {
            users.push(u);
        }
    }
    users.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    {
        let mut cache = BASE_USERS_CACHE.lock().unwrap();
        for key in [base.clone(), url.clone()] {
            cache.insert(key, (std::time::Instant::now(), users.clone()));
        }
    }
    tracing::info!(
        "agent-files: base-users {base}: {} уникальных пользователей",
        users.len()
    );
    Ok(Json(
        json!({ "base": base, "cached": false, "users": users }),
    ))
}
