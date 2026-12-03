//! Свои FS-эндпоинты шлюза: POST /api/fs/{server}/write?path= и
//! GET /api/fs/{server}/read?path=.
//!
//! Обёртка над экспериментальным FS-API OpenCode (/api/experimental/fs/*):
//! клиент не ходит на контейнер напрямую (контейнеры не опубликованы), а
//! шлюз резолвит сервер по имени/id из пути и проксирует запрос.
//!
//! Почему свои роуты, а не общий fallback-прокси: OpenCode fs/write принимает
//! ТОЛЬКО Content-Type: text/plain, а gateway_any форвардит тело с
//! application/json → апстрим отвечает «Unsupported content-type». Здесь шлюз
//! сам ставит нужный CT.
//!
//! Авторизация — та же, что у gateway_any: JWT пользователя 1С (Bearer или
//! ?onec_token=) ИЛИ статический X-AI1C-Token. Промаш сервера в пути → 404 с
//! known_servers, без fallback на default.

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json, Router,
};
use serde_json::json;
use std::sync::Arc;

use crate::api::AppState;
use crate::opencode::{basic_auth, gateway};

/// Авторизация шлюза: JWT 1С (Bearer / ?onec_token=) ИЛИ X-AI1C-Token.
/// Возвращает имя клиента для лога («sub» или «AI-1C»). None → 401.
async fn authorize(state: &Arc<AppState>, headers: &HeaderMap, query: &str) -> Result<String, Response> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string())
        .or_else(|| gateway::query_param_pub(query, "onec_token"));

    let db = state.db.lock().await;
    if let Some(t) = &bearer {
        if let Some((sub, _, _, _)) = gateway::decode_onec_jwt_pub(&db, t) {
            return Ok(sub);
        }
    }
    if let Some(expected) = crate::opencode::ai1c_token(&db) {
        if headers
            .get("x-ai1c-token")
            .and_then(|v| v.to_str().ok())
            .map(|p| gateway::constant_time_eq_pub(p, &expected))
            .unwrap_or(false)
        {
            return Ok("AI-1C".into());
        }
    }

    let reason = match &bearer {
        Some(_) => "неверный JWT",
        None => "нет маркера (JWT / X-AI1C-Token)",
    };
    tracing::warn!("gateway-fs: 401 — {reason}");
    Err(gateway::with_cors_pub(
        (StatusCode::UNAUTHORIZED, Json(json!({ "error": format!("доступ только для формы 1С / AI-1C ({reason})") }))).into_response(),
    ))
}

/// Сервер OpenCode по имени или id из пути {server}. Промаш → 404 + known_servers.
async fn resolve_server(state: &Arc<AppState>, name: &str) -> Result<gateway::ServerInfo, Response> {
    let db = state.db.lock().await;
    let (servers, _) = gateway::load_servers_pub(&db);
    match servers.iter().find(|s| s.name.eq_ignore_ascii_case(name) || &s.id == name) {
        Some(s) => Ok(s.clone()),
        None => {
            let known: Vec<String> = servers.iter().map(|s| s.name.clone()).collect();
            tracing::warn!("gateway-fs: 404 сервер {name} не найден (известны: {})", known.join(", "));
            Err(gateway::with_cors_pub((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "сервер OpenCode не найден", "known_servers": known })),
            ).into_response()))
        }
    }
}

/// POST /api/fs/{server}/write?path=... — тело = содержимое файла.
async fn fs_write(State(state): State<Arc<AppState>>, req: axum::extract::Request) -> Response {
    handle(&state, req, "write").await
}

/// GET /api/fs/{server}/read?path=... — ответ апстрима прокидывается как есть.
async fn fs_read(State(state): State<Arc<AppState>>, req: axum::extract::Request) -> Response {
    handle(&state, req, "read").await
}

/// GET /api/fs/{server}/list?path=... — список файлов/каталогов.
async fn fs_list(State(state): State<Arc<AppState>>, req: axum::extract::Request) -> Response {
    let (parts, _body) = req.into_parts();
    let headers = parts.headers.clone();
    let path = parts.uri.path().to_string();
    let query = parts.uri.query().map(|q| q.to_string()).unwrap_or_default();

    // server из пути: /api/fs/{server}/list
    let server_name = path
        .strip_prefix("/api/fs/")
        .and_then(|rest| rest.split('/').next())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let Some(server_name) = server_name else {
        return gateway::with_cors_pub((StatusCode::BAD_REQUEST, Json(json!({ "error": "нет имени сервера в пути" }))).into_response());
    };

    // path из query (необязателен — по умолчанию базовый каталог).
    let dir_path = gateway::query_param_pub(&query, "path");

    let client = match authorize(&state, &headers, &query).await {
        Ok(c) => c,
        Err(resp) => return resp,
    };

    let server = match resolve_server(&state, &server_name).await {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    // Базовый каталог проекта из /api/location.
    let base_dir = match get_base_dir(&server).await {
        Ok(d) => d,
        Err(resp) => return resp,
    };

    // Если path задан — склеиваем с base_dir, иначе используем base_dir как есть.
    let full_path = match &dir_path {
        Some(p) if !p.is_empty() => join_path(&base_dir, p),
        _ => base_dir.clone(),
    };

    tracing::info!(
        "gateway-fs: GET /api/fs/list?path={} — клиент={} → {}",
        full_path, client, server_name
    );

    // Проксируем на OpenCode /api/fs/list (не experimental).
    let resp = gateway::proxy_raw_pub(
        &reqwest::Client::new(),
        axum::http::Method::GET,
        &server.url,
        "/api/fs/list",
        &format!("path={}", urlencoded(&full_path)),
        &basic_auth(&server.username, &server.password),
        None,
        None,
    )
    .await;
    gateway::with_cors_pub(resp)
}

/// POST /api/fs/{server}/mkdir?path=... — создать пустой каталог (с файлом .keep).
async fn fs_mkdir(State(state): State<Arc<AppState>>, req: axum::extract::Request) -> Response {
    use axum::body::to_bytes;
    let (parts, body) = req.into_parts();
    let headers = parts.headers.clone();
    let path = parts.uri.path().to_string();
    let query = parts.uri.query().map(|q| q.to_string()).unwrap_or_default();

    // server из пути: /api/fs/{server}/mkdir
    let server_name = path
        .strip_prefix("/api/fs/")
        .and_then(|rest| rest.split('/').next())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let Some(server_name) = server_name else {
        return gateway::with_cors_pub((StatusCode::BAD_REQUEST, Json(json!({ "error": "нет имени сервера в пути" }))).into_response());
    };

    // path из query (обязателен).
    let dir_path = match gateway::query_param_pub(&query, "path") {
        Some(p) if !p.is_empty() => p,
        _ => {
            return gateway::with_cors_pub((StatusCode::BAD_REQUEST, Json(json!({ "error": "нет параметра path" }))).into_response());
        }
    };

    let client = match authorize(&state, &headers, &query).await {
        Ok(c) => c,
        Err(resp) => return resp,
    };

    let server = match resolve_server(&state, &server_name).await {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    // Базовый каталог проекта из /api/location.
    let base_dir = match get_base_dir(&server).await {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let full_dir = join_path(&base_dir, &dir_path);
    // Создаём файл .keep внутри каталога — OpenCode сам создаст родительские.
    let keep_file = format!("{}/.keep", full_dir.trim_end_matches('/'));

    tracing::info!(
        "gateway-fs: POST /api/experimental/fs/write?path={} (mkdir) — клиент={} → {}",
        keep_file, client, server_name
    );

    // Тело пустое (mkdir не принимает body).
    let _ = to_bytes(body, 10 * 1024 * 1024).await; // сливаем body, чтобы не было ошибки

    let resp = gateway::proxy_raw_pub(
        &reqwest::Client::new(),
        axum::http::Method::POST,
        &server.url,
        "/api/experimental/fs/write",
        &format!("path={}", urlencoded(&keep_file)),
        &basic_auth(&server.username, &server.password),
        Some(bytes::Bytes::new()), // пустое тело
        Some("application/octet-stream"),
    )
    .await;
    gateway::with_cors_pub(resp)
}

/// Общая логика: авторизация → резолв сервера → прокси на OpenCode.
async fn handle(state: &Arc<AppState>, req: axum::extract::Request, op: &str) -> Response {
    use axum::body::to_bytes;
    let (parts, body) = req.into_parts();
    let headers = parts.headers.clone();
    let path = parts.uri.path().to_string();
    let query = parts.uri.query().map(|q| q.to_string()).unwrap_or_default();

    // server из пути: /api/fs/{server}/{op}
    let server_name = path
        .strip_prefix("/api/fs/")
        .and_then(|rest| rest.split('/').next())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let Some(server_name) = server_name else {
        return gateway::with_cors_pub((StatusCode::BAD_REQUEST, Json(json!({ "error": "нет имени сервера в пути" }))).into_response());
    };

    // path из query (обязателен).
    let file_path = match gateway::query_param_pub(&query, "path") {
        Some(p) if !p.is_empty() => p,
        _ => {
            return gateway::with_cors_pub((StatusCode::BAD_REQUEST, Json(json!({ "error": "нет параметра path" }))).into_response());
        }
    };

    let client = match authorize(state, &headers, &query).await {
        Ok(c) => c,
        Err(resp) => return resp,
    };

    tracing::info!(
        "gateway-fs: {} /api/experimental/fs/{op}?path={} — клиент={} → {}",
        if op == "write" { "POST" } else { "GET" },
        file_path, client, server_name
    );

    let server = match resolve_server(state, &server_name).await {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    // Базовый каталог проекта из /api/location — путь относим к нему.
    let base_dir = match get_base_dir(&server).await {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let full_path = join_path(&base_dir, &file_path);

    tracing::info!(
        "gateway-fs: {} /api/experimental/fs/{op}?path={} (base={}) — клиент={} → {}",
        if op == "write" { "POST" } else { "GET" },
        full_path, base_dir, client, server_name
    );

    // write: тело = содержимое файла. read: без тела.
    let body_bytes = if op == "write" {
        match to_bytes(body, 10 * 1024 * 1024).await {
            Ok(b) => Some(b),
            Err(_) => {
                return gateway::with_cors_pub((StatusCode::PAYLOAD_TOO_LARGE, "body too large").into_response());
            }
        }
    } else {
        None
    };

    // OpenCode fs/write принимает ТОЛЬКО application/octet-stream (проверено:
    // text/plain и application/json → 415 Unsupported content-type).
    let ct = if op == "write" { Some("application/octet-stream") } else { None };
    let method = if op == "write" { axum::http::Method::POST } else { axum::http::Method::GET };
    let upstream = format!("/api/experimental/fs/{op}");

    let resp = gateway::proxy_raw_pub(
        &reqwest::Client::new(),
        method,
        &server.url,
        &upstream,
        &format!("path={}", urlencoded(&full_path)),
        &basic_auth(&server.username, &server.password),
        body_bytes,
        ct,
    )
    .await;
    gateway::with_cors_pub(resp)
}

/// URL-кодирование значения query (path может содержать спецсимволы).
fn urlencoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Базовый каталог проекта OpenCode из /api/location (поле directory).
/// Запрашивается каждый раз — каталог может меняться.
async fn get_base_dir(server: &gateway::ServerInfo) -> Result<String, Response> {
    let client = reqwest::Client::new();
    let url = format!("{}/api/location", server.url);
    let resp = client
        .get(&url)
        .header("Authorization", basic_auth(&server.username, &server.password))
        .send()
        .await
        .map_err(|e| {
            gateway::with_cors_pub((
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("OpenCode location: {e}") })),
            ).into_response())
        })?;

    if !resp.status().is_success() {
        return Err(gateway::with_cors_pub((
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": format!("OpenCode location: HTTP {}", resp.status()) })),
        ).into_response()));
    }

    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| {
            gateway::with_cors_pub((
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("OpenCode location: invalid JSON: {e}") })),
            ).into_response())
        })?;

    v.get("directory")
        .and_then(|d| d.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            gateway::with_cors_pub((
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "OpenCode location: нет поля directory" })),
            ).into_response())
        })
}

/// Склеивает базовый каталог и относительный путь.
/// Если path начинается с `/` — относим к base_dir как есть (без дублирования слеша).
/// Если path без `/` — просто конкатенация со слешем.
fn join_path(base_dir: &str, rel_path: &str) -> String {
    let base = base_dir.trim_end_matches('/');
    if rel_path.starts_with('/') {
        format!("{base}{}", rel_path)
    } else {
        format!("{base}/{}", rel_path)
    }
}

/// Preflight OPTIONS → 204 + CORS (до проверки токена).
async fn cors_preflight() -> Response {
    gateway::with_cors_pub(StatusCode::NO_CONTENT.into_response())
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/fs/{server}/write",
            axum::routing::post(fs_write).options(cors_preflight),
        )
        .route(
            "/api/fs/{server}/read",
            axum::routing::get(fs_read).options(cors_preflight),
        )
        .route(
            "/api/fs/{server}/list",
            axum::routing::get(fs_list).options(cors_preflight),
        )
        .route(
            "/api/fs/{server}/mkdir",
            axum::routing::post(fs_mkdir).options(cors_preflight),
        )
}
