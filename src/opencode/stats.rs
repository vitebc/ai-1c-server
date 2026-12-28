//! Статистика использования серверов OpenCode по сессиям.
//!
//! Два эндпоинта для админки (`/api/admin/opencode/stats/*`, секция RBAC
//! `dashboard` — как и остальная статистика):
//!
//! * `GET /stats/sessions` — список сессий (фильтры: период, сервер, агент,
//!   пользователь, база) + сводки по серверам/агентам/пользователям/базам.
//!   Сессии берутся из API каждого включённого сервера OpenCode
//!   (`GET /api/session`, пагинация курсором), привязка пользователя/базы —
//!   из opencode_session_bindings (пишет шлюз). Показываются только сессии,
//!   прошедшие через шлюз (есть привязка); прямые сессии OpenCode UI/CLI
//!   отфильтровываются.
//! * `GET /stats/sessions/{server_id}/{session_id}` — детальная статистика
//!   сессии: токены, сообщения, использование инструментов (MCP) и блок
//!   «System & tools» из `/api/experimental/session/{id}/context/usage`
//!   (OpenCode ≥ 2.6; на старых версиях available=false).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::{Path as AxPath, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};

use crate::api::AppState;
use crate::opencode::gateway::load_servers_pub;

// ─── кэш списков сессий (TTL 30 c на сервер) ────────────────────────

const SESSIONS_CACHE_TTL: Duration = Duration::from_secs(30);

#[derive(Clone)]
struct CachedSessions {
    sessions: Vec<Value>, // Session.Info как есть (data-массив)
    fetched_at: std::time::Instant,
}

static SESSIONS_CACHE: std::sync::LazyLock<tokio::sync::Mutex<HashMap<String, CachedSessions>>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

// ─── хелперы OpenCode API ───────────────────────────────────────────

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

/// GET /api/session со всех страниц курсора (лимит 200/страница, максимум
/// max_pages). Ошибка одной страницы прерывает пагинацию — отдаём что есть.
async fn fetch_all_sessions(
    url: &str,
    username: &str,
    password: &str,
    max_pages: usize,
) -> Vec<Value> {
    let client = client();
    let mut out: Vec<Value> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..max_pages {
        let mut u = format!("{}/api/session?limit=200&order=desc", url.trim_end_matches('/'));
        if let Some(c) = &cursor {
            u.push_str(&format!("&cursor={}", urlencode(c)));
        }
        let v: Value = match client
            .get(&u)
            .basic_auth(username, Some(password))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => match r.json().await {
                Ok(v) => v,
                Err(_) => break,
            },
            _ => break,
        };
        let arr = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        out.extend(arr);
        cursor = v
            .get("cursor")
            .and_then(|c| c.get("next"))
            .and_then(|n| n.as_str())
            .map(str::to_string)
            .filter(|s| !s.is_empty());
        if cursor.is_none() {
            break;
        }
    }
    out
}

/// GET /api/session/{sid}/message со всех страниц курсора. Сообщения в ответе
/// идут от новых к старым — разворачиваем в хронологическом порядке.
async fn fetch_all_messages(
    url: &str,
    username: &str,
    password: &str,
    sid: &str,
    max_pages: usize,
) -> Vec<Value> {
    let client = client();
    let mut out: Vec<Value> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..max_pages {
        let mut u = format!(
            "{}/api/session/{}/message?limit=200&order=desc",
            url.trim_end_matches('/'),
            sid
        );
        if let Some(c) = &cursor {
            u.push_str(&format!("&cursor={}", urlencode(c)));
        }
        let v: Value = match client
            .get(&u)
            .basic_auth(username, Some(password))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => match r.json().await {
                Ok(v) => v,
                Err(_) => break,
            },
            _ => break,
        };
        let arr = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        out.extend(arr);
        cursor = v
            .get("cursor")
            .and_then(|c| c.get("next"))
            .and_then(|n| n.as_str())
            .map(str::to_string)
            .filter(|s| !s.is_empty());
        if cursor.is_none() {
            break;
        }
    }
    out.reverse(); // хронологический порядок user → assistant → …
    out
}

/// GET /api/experimental/session/{sid}/context/usage (OpenCode ≥ 2.6).
/// Возвращает Some(data) при успехе, None — 404/недоступно/ошибка.
async fn fetch_context_usage(
    url: &str,
    username: &str,
    password: &str,
    sid: &str,
) -> Option<Value> {
    let u = format!(
        "{}/api/experimental/session/{}/context/usage?includeText=true&topItems=50",
        url.trim_end_matches('/'),
        sid
    );
    match client().get(&u).basic_auth(username, Some(password)).send().await {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.ok(),
        _ => None,
    }
}

fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ─── привязки сессий ────────────────────────────────────────────────

/// session_id → (user_id, base, client, server_name). Из opencode_session_bindings.
fn bindings_map(db: &crate::db::Database) -> HashMap<String, (Option<String>, Option<String>, String, String)> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = db.conn.prepare(
        "SELECT session_id, user_id, base, client, server_name FROM opencode_session_bindings",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0, (row.1, row.2, row.3, row.4));
            }
        }
    }
    map
}

// ─── MCP-группировка инструментов ───────────────────────────────────

/// Имена MCP-серверов сервера OpenCode из opencode.jsonc (mcp.servers.*).
/// Пустой Vec если конфиг не найден/не разобран.
fn mcp_server_names(config_dir: &str) -> Vec<String> {
    let path = std::path::Path::new(config_dir).join("opencode.jsonc");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    // JSONC: переиспользуем очистку из admin.rs (приватная — здесь упрощённо).
    let stripped = strip_jsonc_simple(&content);
    let Ok(v) = serde_json::from_str::<Value>(&stripped) else {
        return Vec::new();
    };
    v.get("mcp")
        .and_then(|m| m.get("servers"))
        .and_then(|s| s.as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

/// Минимальная очистка JSONC (комментарии + хвостовые запятые). Дублирует
/// логику admin.rs::strip_jsonc, но здесь нужна только для чтения mcp.servers.
fn strip_jsonc_simple(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                out.push(ch);
                if ch == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                i += 1;
                if ch == '"' {
                    break;
                }
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
        } else {
            out.push(c);
            i += 1;
        }
    }
    // Хвостовые запятые перед ] и }: убираем.
    let cc: Vec<char> = out.chars().collect();
    let mut result = String::with_capacity(cc.len());
    let mut j = 0;
    while j < cc.len() {
        if cc[j] == ',' {
            let mut k = j + 1;
            while k < cc.len() && cc[k].is_whitespace() {
                k += 1;
            }
            if k < cc.len() && (cc[k] == '}' || cc[k] == ']') {
                j += 1;
                continue;
            }
        }
        result.push(cc[j]);
        j += 1;
    }
    result
}

/// Группировка tool-вызовов: имя инструмента → (calls, succeeded, failed,
/// unfinished, durations_ms). MCP-группа определяется в group_tools_by_mcp.
#[derive(Default, Clone)]
struct ToolStat {
    calls: u64,
    succeeded: u64,
    failed: u64,
    unfinished: u64,
    durations_ms: Vec<u64>,
}

fn collect_tool_stats(messages: &[Value]) -> HashMap<String, ToolStat> {
    let mut by_name: HashMap<String, ToolStat> = HashMap::new();

    for m in messages {
        if m.get("type").and_then(|t| t.as_str()) != Some("assistant") {
            continue;
        }
        let Some(parts) = m.get("content").and_then(|c| c.as_array()) else { continue };
        for p in parts {
            if p.get("type").and_then(|t| t.as_str()) != Some("tool") {
                continue;
            }
            let Some(name) = p.get("name").and_then(|n| n.as_str()) else { continue };
            let status = p
                .get("state")
                .and_then(|s| s.get("status"))
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let dur = p
                .get("time")
                .and_then(|t| t.get("completed"))
                .and_then(|c| c.as_u64())
                .zip(p.get("time").and_then(|t| t.get("created")).and_then(|c| c.as_u64()))
                .map(|(c, cr)| c.saturating_sub(cr));

            let e = by_name.entry(name.to_string()).or_default();
            e.calls += 1;
            match status {
                "completed" => e.succeeded += 1,
                "error" => e.failed += 1,
                _ => e.unfinished += 1,
            }
            if let Some(d) = dur {
                e.durations_ms.push(d);
            }
        }
    }
    by_name
}

/// Агрегация tool-статей по MCP-серверам: для каждого имени инструмента
/// ищем longest-prefix среди known_mcp; не совпавшие — группа "builtin".
fn group_tools_by_mcp(
    by_name: &HashMap<String, ToolStat>,
    known_mcp: &[String],
) -> Vec<(String, ToolStat, Vec<(String, ToolStat)>)> {
    let mut mcp_sorted: Vec<&str> = known_mcp.iter().map(|s| s.as_str()).collect();
    mcp_sorted.sort_by_key(|b| std::cmp::Reverse(b.len()));

    // mcp_name → (итог, список инструментов)
    let mut groups: HashMap<String, (ToolStat, Vec<(String, ToolStat)>)> = HashMap::new();
    for (name, stat) in by_name {
        let matched = mcp_sorted.iter().find(|m| {
            name.starts_with(&format!("{m}_")) || name.starts_with(&format!("{m}__"))
        });
        let group = matched.map(|s| s.to_string()).unwrap_or_else(|| "builtin".to_string());
        let e = groups.entry(group).or_default();
        e.0.calls += stat.calls;
        e.0.succeeded += stat.succeeded;
        e.0.failed += stat.failed;
        e.0.unfinished += stat.unfinished;
        e.0.durations_ms.extend(stat.durations_ms.iter().copied());
        e.1.push((name.clone(), stat.clone()));
    }
    let mut out: Vec<(String, ToolStat, Vec<(String, ToolStat)>)> = groups
        .into_iter()
        .map(|(g, (tot, tools))| {
            let mut tools = tools;
            tools.sort_by(|a, b| b.1.calls.cmp(&a.1.calls));
            (g, tot, tools)
        })
        .collect();
    out.sort_by(|a, b| b.1.calls.cmp(&a.1.calls));
    out
}

fn median(values: &[u64]) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_unstable();
    Some(v[v.len() / 2])
}

// ─── фоновая агрегация сообщений и MCP-вызовов ──────────────────────
//
// Общей статистике (/stats, сводка) нужны количество сообщений и вызовов
// инструментов по сессиям, но OpenCode отдаёт их только пер-сессией (messages).
// Чтобы страница не ждала десятки HTTP-запросов на каждый рендер, фоновый
// рефешер собирает агрегаты в opencode_session_msg_stats (миграция 023):
// раз в MSG_STATS_INTERVAL обновляет сессии, у которых на сервере OpenCode
// изменился time.updated (или по которым агрегата ещё нет). Эндпоинт списка
// только читает таблицу.

const MSG_STATS_INTERVAL: Duration = Duration::from_secs(300);
/// Страниц сообщений на сессию (200 сообщений на страницу).
const MSG_STATS_MAX_PAGES: usize = 50;
/// Параллельных запросов messages — чтобы не грузить серверы OpenCode.
const MSG_STATS_CONCURRENCY: usize = 6;

/// Запустить фоновый рефешер агрегатов (вызывается из main.rs при старте).
pub fn spawn_msg_stats_refresher(state: Arc<AppState>) {
    tokio::spawn(async move {
        loop {
            match refresh_msg_stats(&state).await {
                Ok(n) if n > 0 => tracing::info!("msg stats: обновлено сессий: {n}"),
                Ok(_) => {}
                Err(e) => tracing::warn!("msg stats refresh failed: {e}"),
            }
            tokio::time::sleep(MSG_STATS_INTERVAL).await;
        }
    });
}

/// Один проход рефешера: обновить агрегаты изменившихся сессий. Возвращает
/// число обновлённых сессий.
async fn refresh_msg_stats(state: &Arc<AppState>) -> Result<usize, String> {
    let (server_list, _default) = {
        let db = state.db.lock().await;
        load_servers_pub(&db)
    };

    // Привязки: session_id → server_id (только сессии через шлюз).
    let bindings: Vec<(String, String)> = {
        let db = state.db.lock().await;
        let mut out = Vec::new();
        if let Ok(mut stmt) = db.conn.prepare("SELECT session_id, server_id FROM opencode_session_bindings") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                out.extend(rows.flatten());
            }
        }
        out
    };
    if bindings.is_empty() {
        return Ok(0);
    }

    // Существующие агрегаты: session_id → session_updated_ms.
    let cached: HashMap<String, i64> = {
        let db = state.db.lock().await;
        let mut m = HashMap::new();
        if let Ok(mut stmt) = db.conn.prepare(
            "SELECT session_id, COALESCE(session_updated_ms, 0) FROM opencode_session_msg_stats",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                m.extend(rows.flatten());
            }
        }
        m
    };

    let sem = Arc::new(tokio::sync::Semaphore::new(MSG_STATS_CONCURRENCY));
    let mut tasks = Vec::new();
    for s in &server_list {
        let bind: Vec<(String, String)> = bindings.iter().filter(|(_, sid)| *sid == s.id).cloned().collect();
        if bind.is_empty() {
            continue;
        }
        let (url, username, password, config_dir) =
            (s.url.clone(), s.username.clone(), s.password.clone(), s.config_dir.clone());
        let server_id = s.id.clone();
        let cached = cached.clone();
        let sem = sem.clone();
        let st = state.clone();
        tasks.push(tokio::spawn(async move {
            // Список сессий сервера: id → time.updated. Сервер недоступен —
            // пропускаем до следующего цикла (fetch вернёт пустой список).
            let sessions = fetch_all_sessions(&url, &username, &password, 20).await;
            let updated: HashMap<&str, i64> = sessions
                .iter()
                .filter_map(|s| {
                    let id = s.get("id").and_then(|v| v.as_str())?;
                    let upd = s.get("time").and_then(|t| t.get("updated")).and_then(|v| v.as_i64()).unwrap_or(0);
                    Some((id, upd))
                })
                .collect();
            let known_mcp = mcp_server_names(&config_dir);
            let mut count = 0usize;
            for (sid, _) in &bind {
                let Some(&upd) = updated.get(sid.as_str()) else { continue };
                if cached.get(sid).copied() == Some(upd) {
                    continue; // ничего не изменилось
                }
                let _permit = sem.acquire().await.unwrap();
                let messages = fetch_all_messages(&url, &username, &password, sid, MSG_STATS_MAX_PAGES).await;
                let (user_msgs, assistant_msgs, mcp_calls, builtin_calls, mcp_servers) =
                    count_msg_stats(&messages, &known_mcp);
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let servers_json = serde_json::to_string(&mcp_servers).unwrap_or_else(|_| "[]".into());
                let db = st.db.lock().await;
                let _ = db.conn.execute(
                    "INSERT INTO opencode_session_msg_stats
                       (session_id, server_id, user_msgs, assistant_msgs, tool_calls, mcp_calls, builtin_calls, mcp_servers, session_updated_ms, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(session_id) DO UPDATE SET
                       server_id = excluded.server_id,
                       user_msgs = excluded.user_msgs,
                       assistant_msgs = excluded.assistant_msgs,
                       tool_calls = excluded.tool_calls,
                       mcp_calls = excluded.mcp_calls,
                       builtin_calls = excluded.builtin_calls,
                       mcp_servers = excluded.mcp_servers,
                       session_updated_ms = excluded.session_updated_ms,
                       fetched_at = excluded.fetched_at",
                    rusqlite::params![sid, server_id, user_msgs, assistant_msgs, mcp_calls + builtin_calls, mcp_calls, builtin_calls, servers_json, upd, now_ms],
                );
                count += 1;
            }
            count
        }));
    }

    let mut total = 0usize;
    for t in tasks {
        match t.await {
            Ok(n) => total += n,
            Err(e) => return Err(format!("задача рефешера: {e}")),
        }
    }
    Ok(total)
}

/// Подсчёт по сообщениям сессии: пользовательские/ассистентские сообщения,
/// вызовы MCP- и встроенных инструментов, список использованных MCP-серверов.
fn count_msg_stats(messages: &[Value], known_mcp: &[String]) -> (i64, i64, i64, i64, Vec<String>) {
    let mut user_msgs = 0i64;
    let mut assistant_msgs = 0i64;
    for m in messages {
        match m.get("type").and_then(|t| t.as_str()) {
            Some("user") => user_msgs += 1,
            Some("assistant") => assistant_msgs += 1,
            _ => {}
        }
    }
    let by_name = collect_tool_stats(messages);
    let grouped = group_tools_by_mcp(&by_name, known_mcp);
    let mut mcp_calls = 0i64;
    let mut builtin_calls = 0i64;
    let mut servers: Vec<String> = Vec::new();
    for (gname, tot, _) in &grouped {
        if gname == "builtin" {
            builtin_calls += tot.calls as i64;
        } else {
            mcp_calls += tot.calls as i64;
            servers.push(gname.clone());
        }
    }
    servers.sort();
    (user_msgs, assistant_msgs, mcp_calls, builtin_calls, servers)
}

/// Кэш агрегатов сообщений: session_id → (messages, mcp_calls, mcp_servers).
fn msg_stats_map(db: &crate::db::Database) -> HashMap<String, (i64, i64, Vec<String>)> {
    let mut m = HashMap::new();
    if let Ok(mut stmt) = db.conn.prepare(
        "SELECT session_id, COALESCE(user_msgs, 0) + COALESCE(assistant_msgs, 0), COALESCE(mcp_calls, 0), mcp_servers FROM opencode_session_msg_stats",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
        }) {
            for row in rows.flatten() {
                let servers: Vec<String> = serde_json::from_str(&row.3).unwrap_or_default();
                m.insert(row.0, (row.1, row.2, servers));
            }
        }
    }
    m
}

// ─── handlers ───────────────────────────────────────────────────────

/// GET /api/admin/opencode/stats/sessions — список сессий + сводки.
pub async fn sessions(
    State(state): State<Arc<AppState>>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Json<Value> {
    let from = q.get("from").cloned().filter(|v| !v.is_empty());
    let to = q.get("to").cloned().filter(|v| !v.is_empty());
    let f_server = q.get("server").cloned().filter(|v| !v.is_empty() && v != "all");
    let f_agent = q.get("agent").cloned().filter(|v| !v.is_empty() && v != "all");
    let f_user = q.get("user").cloned().filter(|v| !v.is_empty() && v != "all");
    let f_base = q.get("base").cloned().filter(|v| !v.is_empty() && v != "all");
    let limit: usize = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(50).clamp(1, 500);
    let offset: usize = q.get("offset").and_then(|v| v.parse().ok()).unwrap_or(0);
    let refresh = q.get("refresh").map(|v| v == "1" || v == "true").unwrap_or(false);

    // Границы периода → unix ms (ISO UTC или ISO с T).
    let from_ms: Option<i64> = from.as_deref().and_then(parse_iso_to_ms);
    let to_ms: Option<i64> = to.as_deref().and_then(parse_iso_to_ms);

    let servers = {
        let db = state.db.lock().await;
        load_servers_pub(&db)
    };
    let (server_list, _default) = servers;

    // Кэш списков сессий на сервер (TTL 30 c). Параллельно по серверам.
    let mut tasks = Vec::new();
    for s in &server_list {
        let cache_key = s.id.clone();
        let url = s.url.clone();
        let username = s.username.clone();
        let password = s.password.clone();
        tasks.push(tokio::spawn(async move {
            // Кэш.
            if !refresh {
                let g = SESSIONS_CACHE.lock().await;
                if let Some(c) = g.get(&cache_key) {
                    if c.fetched_at.elapsed() < SESSIONS_CACHE_TTL {
                        return (cache_key, c.sessions.clone(), None::<String>);
                    }
                }
            }
            let sessions = fetch_all_sessions(&url, &username, &password, 20).await;
            // Кэшируем и пустой результат: сервер доступен, но сессий нет —
            // иначе при каждом запросе ходили бы впустую. Ошибку сети не
            // кэшируем (fetch_all_sessions на ошибке вернёт пустой список, но
            // это редкий случай; TTL 30 c ограничит повторные попытки).
            let mut g = SESSIONS_CACHE.lock().await;
            g.insert(
                cache_key.clone(),
                CachedSessions { sessions: sessions.clone(), fetched_at: std::time::Instant::now() },
            );
            (cache_key, sessions, None::<String>)
        }));
    }

    let mut server_sessions: HashMap<String, Vec<Value>> = HashMap::new();
    let mut server_errors: Vec<Value> = Vec::new();
    for t in tasks {
        match t.await {
            Ok((sid, sessions, err)) => {
                if let Some(e) = err {
                    server_errors.push(json!({ "server": sid, "error": e }));
                } else {
                    server_sessions.insert(sid, sessions);
                }
            }
            Err(e) => server_errors.push(json!({ "server": "?", "error": e.to_string() })),
        }
    }

    // Привязки: session_id → (user, base, client, server_name).
    let bindings = {
        let db = state.db.lock().await;
        bindings_map(&db)
    };
    // Агрегаты сообщений/MCP-вызовов (opencode_session_msg_stats, миграция 023;
    // наполняет фоновый рефешер spawn_msg_stats_refresher).
    let msg_stats = {
        let db = state.db.lock().await;
        msg_stats_map(&db)
    };
    let server_name_by_id: HashMap<&str, &str> = server_list.iter().map(|s| (s.id.as_str(), s.name.as_str())).collect();

    // Собираем строки сессий (только с привязкой — через шлюз).
    #[derive(Clone)]
    struct Row {
        id: String,
        server_id: String,
        server_name: String,
        title: Option<String>,
        agent: Option<String>,
        model: Option<String>,
        created_ms: i64,
        updated_ms: Option<i64>,
        outcome: Option<String>,
        tokens_in: i64,
        tokens_out: i64,
        cache_read: i64,
        cache_write: i64,
        cost: f64,
        user: Option<String>,
        base: Option<String>,
        client: String,
        messages: i64,
        mcp_calls: i64,
        mcp_servers: Vec<String>,
    }

    let mut rows: Vec<Row> = Vec::new();
    for (sid, sessions) in &server_sessions {
        let sname = server_name_by_id.get(sid.as_str()).copied().unwrap_or(sid.as_str());
        for s in sessions {
            let Some(id) = s.get("id").and_then(|v| v.as_str()) else { continue };
            let Some((user, base, client, _bserver)) = bindings.get(id) else {
                continue; // нет привязки — сессия не через шлюз
            };
            let tokens = s.get("tokens");
            let cache = tokens.and_then(|t| t.get("cache"));
            let (messages, mcp_calls, mcp_servers) = msg_stats.get(id).cloned().unwrap_or((0, 0, Vec::new()));
            rows.push(Row {
                id: id.to_string(),
                server_id: sid.clone(),
                server_name: sname.to_string(),
                title: s.get("title").and_then(|v| v.as_str()).map(str::to_string),
                agent: s.get("agent").and_then(|v| v.as_str()).map(str::to_string),
                model: s.get("model").and_then(|m| m.get("id")).and_then(|v| v.as_str()).map(str::to_string),
                created_ms: s.get("time").and_then(|t| t.get("created")).and_then(|v| v.as_i64()).unwrap_or(0),
                updated_ms: s.get("time").and_then(|t| t.get("updated")).and_then(|v| v.as_i64()),
                outcome: s.get("outcome").and_then(|v| v.as_str()).map(str::to_string),
                tokens_in: tokens.and_then(|t| t.get("input")).and_then(|v| v.as_i64()).unwrap_or(0),
                tokens_out: tokens.and_then(|t| t.get("output")).and_then(|v| v.as_i64()).unwrap_or(0),
                cache_read: cache.and_then(|c| c.get("read")).and_then(|v| v.as_i64()).unwrap_or(0),
                cache_write: cache.and_then(|c| c.get("write")).and_then(|v| v.as_i64()).unwrap_or(0),
                cost: s.get("cost").and_then(|v| v.as_f64()).unwrap_or(0.0),
                user: user.clone(),
                base: base.clone(),
                client: client.clone(),
                messages,
                mcp_calls,
                mcp_servers,
            });
        }
    }

    // Фильтры. `rows` остаётся для опций фильтров (distinct по всем сессиям).
    let filtered: Vec<Row> = rows
        .iter()
        .filter(|r| {
            if let Some(f) = &f_server {
                if r.server_id != *f && r.server_name != *f {
                    return false;
                }
            }
            if let Some(f) = &f_agent {
                if r.agent.as_deref() != Some(f.as_str()) {
                    return false;
                }
            }
            if let Some(f) = &f_user {
                if r.user.as_deref() != Some(f.as_str()) {
                    return false;
                }
            }
            if let Some(f) = &f_base {
                if r.base.as_deref() != Some(f.as_str()) {
                    return false;
                }
            }
            if let Some(f) = from_ms {
                if r.created_ms < f {
                    return false;
                }
            }
            // `to` — включительно: конец дня, если передана только дата.
            if let Some(t) = to_ms {
                let t = if to.as_deref().map(|s| s.trim().len() == 10).unwrap_or(false) {
                    t + 86_399_999 // 23:59:59.999 того же дня
                } else {
                    t
                };
                if r.created_ms > t {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();

    // Сортировка: новые сначала.
    let mut sorted = filtered.clone();
    sorted.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then(b.id.cmp(&a.id)));
    let total = sorted.len();
    let page: Vec<Value> = sorted
        .iter()
        .skip(offset)
        .take(limit)
        .map(|r| {
            json!({
                "id": r.id.clone(),
                "server_id": r.server_id,
                "server_name": r.server_name,
                "title": r.title,
                "agent": r.agent,
                "model": r.model,
                "created": r.created_ms,
                "updated": r.updated_ms,
                "outcome": r.outcome,
                "tokens_in": r.tokens_in,
                "tokens_out": r.tokens_out,
                "cache_read": r.cache_read,
                "cache_write": r.cache_write,
                "cost": r.cost,
                "user": r.user,
                "base": r.base,
                "client": r.client,
                "messages": r.messages,
            })
        })
        .collect();

    // Сводки по измерениям (по всем отфильтрованным строкам).
    fn agg(rows: &[&Row]) -> Value {
        let sessions = rows.len() as i64;
        let users: HashSet<&str> = rows.iter().filter_map(|r| r.user.as_deref()).collect();
        let sum = |f: fn(&&Row) -> i64| rows.iter().map(f).sum::<i64>();
        json!({
            "sessions": sessions,
            "users": users.len(),
            "tokens_in": sum(|r| r.tokens_in),
            "tokens_out": sum(|r| r.tokens_out),
            "cache_read": sum(|r| r.cache_read),
            "cache_write": sum(|r| r.cache_write),
            "cost": rows.iter().map(|r| r.cost).sum::<f64>(),
            "messages": sum(|r| r.messages),
            "mcp_calls": sum(|r| r.mcp_calls),
        })
    }

    fn group_agg(rows: &[Row], key: fn(&Row) -> String) -> Vec<Value> {
        let mut map: HashMap<String, Vec<&Row>> = HashMap::new();
        for r in rows {
            map.entry(key(r)).or_default().push(r);
        }
        let mut out: Vec<(String, Value)> = map
            .into_iter()
            .map(|(k, v)| {
                let refs: &[&Row] = &v;
                (k, agg(refs))
            })
            .collect();
        out.sort_by(|a, b| b.1["sessions"].as_i64().unwrap_or(0).cmp(&a.1["sessions"].as_i64().unwrap_or(0)));
        out.into_iter()
            .map(|(k, v)| {
                let mut obj = v;
                if let Value::Object(m) = &mut obj {
                    m.insert("key".to_string(), json!(k));
                }
                obj
            })
            .collect()
    }

    let by_server = group_agg(&sorted, |r| r.server_name.clone());
    let by_agent = group_agg(&sorted, |r| r.agent.clone().unwrap_or_else(|| "—".into()));
    let by_user = group_agg(&sorted, |r| r.user.clone().unwrap_or_else(|| "—".into()));
    let by_base = group_agg(&sorted, |r| r.base.clone().unwrap_or_else(|| "—".into()));
    // Опции фильтров (distinct по всем строкам, не только отфильтрованным).
    let mut f_servers: Vec<String> = rows.iter().map(|r| r.server_name.clone()).collect::<HashSet<_>>().into_iter().collect();
    f_servers.sort();
    let mut f_agents: Vec<String> = rows.iter().filter_map(|r| r.agent.clone()).collect::<HashSet<_>>().into_iter().collect();
    f_agents.sort();
    let mut f_users: Vec<String> = rows.iter().filter_map(|r| r.user.clone()).collect::<HashSet<_>>().into_iter().collect();
    f_users.sort();
    let mut f_bases: Vec<String> = rows.iter().filter_map(|r| r.base.clone()).collect::<HashSet<_>>().into_iter().collect();
    f_bases.sort();

    // Число различных MCP-серверов, использованных в отфильтрованных сессиях.
    let mut mcp_union: HashSet<String> = HashSet::new();
    for r in &sorted {
        for sname in &r.mcp_servers {
            mcp_union.insert(sname.clone());
        }
    }
    let mut summary = agg(&sorted.iter().collect::<Vec<&Row>>());
    if let Value::Object(m) = &mut summary {
        m.insert("mcp_server_count".to_string(), json!(mcp_union.len()));
    }

    Json(json!({
        "ok": true,
        "data": {
            "total": total,
            "items": page,
            "summary": summary,
            "by_server": by_server,
            "by_agent": by_agent,
            "by_user": by_user,
            "by_base": by_base,
            "filters": {
                "servers": f_servers,
                "agents": f_agents,
                "users": f_users,
                "bases": f_bases,
            },
            "server_errors": server_errors,
        }
    }))
}

/// GET /api/admin/opencode/stats/sessions/{server_id}/{session_id} — деталь.
pub async fn session_detail(
    State(state): State<Arc<AppState>>,
    AxPath((server_id, session_id)): AxPath<(String, String)>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;

    // Сервер: url/credentials.
    let (url, username, password, config_dir) = {
        let db = state.db.lock().await;
        let row: Option<(String, String, String, String)> = db.conn.query_row(
            "SELECT url, username, password, config_dir FROM opencode_servers WHERE id = ?1 OR name = ?1",
            [&server_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).ok();
        match row {
            Some(r) => (r.0.trim_end_matches('/').to_string(), r.1, r.2, r.3),
            None => return Err((StatusCode::NOT_FOUND, "сервер OpenCode не найден").into_response()),
        }
    };

    // Привязка (для мета-данных; может отсутствовать — тогда user/base null).
    let binding = {
        let db = state.db.lock().await;
        db.conn.query_row(
            "SELECT user_id, base, client, server_name FROM opencode_session_bindings WHERE session_id = ?1",
            [&session_id],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
        ).ok()
    };

    // Параллельно: Session.Info + messages + context usage.
    let sid = session_id.clone();
    let (info_fut, msgs_fut, ctx_fut) = {
        let (u1, un1, p1) = (url.clone(), username.clone(), password.clone());
        let (u2, un2, p2) = (url.clone(), username.clone(), password.clone());
        let (u3, un3, p3) = (url.clone(), username.clone(), password.clone());
        let sid1 = sid.clone();
        let sid2 = sid.clone();
        let sid3 = sid;
        (
            tokio::spawn(async move { fetch_session_info(&u1, &un1, &p1, &sid1).await }),
            tokio::spawn(async move { fetch_all_messages(&u2, &un2, &p2, &sid2, 50).await }),
            tokio::spawn(async move { fetch_context_usage(&u3, &un3, &p3, &sid3).await }),
        )
    };

    let info = info_fut.await.ok().flatten();
    let messages = msgs_fut.await.unwrap_or_default();
    let context_usage = ctx_fut.await.ok().flatten();

    // Сессия не найдена на сервере.
    let Some(info) = info else {
        return Err((StatusCode::NOT_FOUND, "сессия не найдена на сервере OpenCode").into_response());
    };

    // Мета.
    let tokens = info.get("tokens");
    let cache = tokens.and_then(|t| t.get("cache"));
    let meta = json!({
        "id": session_id,
        "server_id": server_id,
        "title": info.get("title"),
        "agent": info.get("agent"),
        "model": info.get("model").and_then(|m| m.get("id")),
        "provider": info.get("model").and_then(|m| m.get("providerID")),
        "outcome": info.get("outcome"),
        "created": info.get("time").and_then(|t| t.get("created")),
        "updated": info.get("time").and_then(|t| t.get("updated")),
        "idle": info.get("time").and_then(|t| t.get("idle")),
        "tokens_in": tokens.and_then(|t| t.get("input")).and_then(|v| v.as_i64()).unwrap_or(0),
        "tokens_out": tokens.and_then(|t| t.get("output")).and_then(|v| v.as_i64()).unwrap_or(0),
        "tokens_reasoning": tokens.and_then(|t| t.get("reasoning")).and_then(|v| v.as_i64()).unwrap_or(0),
        "cache_read": cache.and_then(|c| c.get("read")).and_then(|v| v.as_i64()).unwrap_or(0),
        "cache_write": cache.and_then(|c| c.get("write")).and_then(|v| v.as_i64()).unwrap_or(0),
        "cost": info.get("cost").and_then(|v| v.as_f64()).unwrap_or(0.0),
        "user": binding.as_ref().map(|b| b.0.clone()).flatten(),
        "base": binding.as_ref().map(|b| b.1.clone()).flatten(),
        "client": binding.as_ref().map(|b| b.2.clone()),
    });

    // Сообщения: счётчики + tool-статистика.
    let mut user_msgs = 0u64;
    let mut assistant_msgs = 0u64;
    for m in &messages {
        match m.get("type").and_then(|t| t.as_str()) {
            Some("user") => user_msgs += 1,
            Some("assistant") => assistant_msgs += 1,
            _ => {}
        }
    }
    let known_mcp = mcp_server_names(&config_dir);
    let by_name = collect_tool_stats(&messages);
    let grouped = group_tools_by_mcp(&by_name, &known_mcp);

    let mut total_calls = 0u64;
    let mut total_ok = 0u64;
    let mut total_fail = 0u64;
    let mut total_unfinished = 0u64;
    let by_mcp: Vec<Value> = grouped
        .iter()
        .map(|(gname, tot, tools)| {
            total_calls += tot.calls;
            total_ok += tot.succeeded;
            total_fail += tot.failed;
            total_unfinished += tot.unfinished;
            let tools_json: Vec<Value> = tools
                .iter()
                .map(|(tname, tstat)| {
                    json!({
                        "name": tname,
                        "calls": tstat.calls,
                        "succeeded": tstat.succeeded,
                        "failed": tstat.failed,
                        "unfinished": tstat.unfinished,
                        "duration_p50_ms": median(&tstat.durations_ms),
                    })
                })
                .collect();
            json!({
                "name": gname,
                "calls": tot.calls,
                "succeeded": tot.succeeded,
                "failed": tot.failed,
                "unfinished": tot.unfinished,
                "duration_p50_ms": median(&tot.durations_ms),
                "tools": tools_json,
            })
        })
        .collect();

    let by_tool: Vec<Value> = {
        let mut v: Vec<Value> = by_name
            .iter()
            .map(|(name, st)| {
                json!({
                    "name": name,
                    "calls": st.calls,
                    "succeeded": st.succeeded,
                    "failed": st.failed,
                    "unfinished": st.unfinished,
                    "duration_p50_ms": median(&st.durations_ms),
                })
            })
            .collect();
        v.sort_by(|a, b| b["calls"].as_u64().unwrap_or(0).cmp(&a["calls"].as_u64().unwrap_or(0)));
        v
    };

    // System & tools из context/usage (OpenCode ≥ 2.6).
    let system_tools = match &context_usage {
        Some(v) => {
            let data = v.get("data").cloned().unwrap_or_else(|| v.clone());
            let prompt = data.get("prompt");
            let sys: Vec<Value> = prompt
                .and_then(|p| p.get("system"))
                .and_then(|s| s.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|p| {
                            json!({
                                "label": p.get("label"),
                                "source": p.get("source"),
                                "chars": p.get("chars").and_then(|v| v.as_i64()),
                                "tokens": p.get("tokens").and_then(|v| v.as_i64()),
                                "text": p.get("text").and_then(|v| v.as_str()),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let tools: Vec<Value> = prompt
                .and_then(|p| p.get("tools"))
                .and_then(|s| s.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|p| {
                            json!({
                                "label": p.get("label"),
                                "source": p.get("source"),
                                "chars": p.get("chars").and_then(|v| v.as_i64()),
                                "tokens": p.get("tokens").and_then(|v| v.as_i64()),
                                "text": p.get("text").and_then(|v| v.as_str()),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let buckets: Vec<Value> = data
                .get("buckets")
                .and_then(|b| b.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|b| {
                            json!({
                                "id": b.get("id"),
                                "tokens": b.get("tokens").and_then(|v| v.as_i64()),
                                "count": b.get("count").and_then(|v| v.as_i64()),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "available": true,
                "estimated_total": data.get("estimatedTotal").and_then(|v| v.as_i64()),
                "compacted": data.get("compacted").and_then(|v| v.as_bool()),
                "compaction_count": data.get("compactionCount").and_then(|v| v.as_i64()),
                "window": {
                    "measured": data.get("window").and_then(|w| w.get("measured")).and_then(|v| v.as_i64()),
                    "limit": data.get("window").and_then(|w| w.get("limit")).and_then(|v| v.as_i64()),
                },
                "system": sys,
                "tools": tools,
                "buckets": buckets,
            })
        }
        None => json!({
            "available": false,
            "reason": "эндпоинт context/usage недоступен (OpenCode < 2.6 или ошибка запроса)",
        }),
    };

    Ok(Json(json!({
        "ok": true,
        "data": {
            "meta": meta,
            "messages": {
                "user": user_msgs,
                "assistant": assistant_msgs,
                "total": user_msgs + assistant_msgs,
            },
            "tools": {
                "total_calls": total_calls,
                "succeeded": total_ok,
                "failed": total_fail,
                "unfinished": total_unfinished,
                "by_mcp": by_mcp,
                "by_tool": by_tool,
            },
            "system_tools": system_tools,
        }
    })))
}

/// GET /api/session/{sid} — Session.Info (data или объект целиком).
async fn fetch_session_info(url: &str, username: &str, password: &str, sid: &str) -> Option<Value> {
    let u = format!("{}/api/session/{}", url.trim_end_matches('/'), sid);
    match client().get(&u).basic_auth(username, Some(password)).send().await {
        Ok(r) if r.status().is_success() => {
            let v: Value = r.json().await.ok()?;
            Some(v.get("data").cloned().unwrap_or(v))
        }
        _ => None,
    }
}

/// ISO-8601 (UTC) → unix ms. Поддерживает "YYYY-MM-DD" и полный ISO с T/Z.
fn parse_iso_to_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() == 10 {
        // Только дата: конец дня (23:59:59.999) для `to`, начало — для `from`.
        // Здесь парсим как начало дня; вызывающий код сам добавляет сутки при
        // необходимости (в UI `to` = 23:59:59).
        return chrono::DateTime::parse_from_rfc3339(&format!("{s}T00:00:00Z"))
            .ok()
            .map(|d| d.timestamp_millis());
    }
    // Полный ISO: нормализуем суффикс.
    let normalized = if s.ends_with('Z') {
        s.to_string()
    } else if s.contains('T') && !s.contains('+') {
        format!("{s}Z")
    } else {
        s.to_string()
    };
    chrono::DateTime::parse_from_rfc3339(&normalized)
        .ok()
        .map(|d| d.timestamp_millis())
}

// ─── routes ─────────────────────────────────────────────────────────

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/stats/sessions", get(sessions))
        .route("/stats/sessions/{server_id}/{session_id}", get(session_detail))
}