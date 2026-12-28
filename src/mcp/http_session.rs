//! Streamable HTTP MCP client (remote servers like `rlm-tools-bsl`).
//!
//! Speaks JSON-RPC over `POST {url}` with
//! `Accept: application/json, text/event-stream`:
//! the server answers either with a plain JSON response or with SSE
//! frames (`data: {...}`). Notifications (`notifications/initialized`)
//! are fire-and-forget (HTTP 202 with an empty body is fine).
//! For `http`/`sse` transports the `env` JSON map (`{"Header": "value"}`)
//! is sent as extra HTTP headers.
//!
//! When a request carries its own `Authorization` header, the session is
//! isolated per token: each distinct token gets its own upstream MCP session
//! (own `mcp-session-id`, own initialize state). This matters for stateful
//! servers like taskpad that bind `mcp-session-id` to a specific user.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, RwLock};

use super::config::McpServerConfig;
use super::protocol::{JsonRpcRequest, JsonRpcResponse};

/// Per-auth state: own session id, initialize guard and request counter.
struct AuthSession {
    session_id: Arc<Mutex<Option<String>>>,
    next_id: Arc<Mutex<u64>>,
    initialized: InitializeOnce,
}

impl AuthSession {
    fn new() -> Self {
        Self {
            session_id: Arc::new(Mutex::new(None)),
            next_id: Arc::new(Mutex::new(1)),
            initialized: InitializeOnce::new(),
        }
    }
}

/// Shared initialize-once guard: several concurrent callers (aggregated
/// gateway + REST tools endpoint) must not race `initialize` on the same
/// stateful server — only the first one initializes, the rest wait.
struct InitializeOnce {
    done: std::sync::atomic::AtomicBool,
    lock: Mutex<()>,
}

impl InitializeOnce {
    fn new() -> Self {
        Self {
            done: std::sync::atomic::AtomicBool::new(false),
            lock: Mutex::new(()),
        }
    }
}

pub struct HttpMcpSession {
    pub id: String,
    url: String,
    client: reqwest::Client,
    /// Static headers from config `env` (fallback when request has no Authorization).
    static_headers: HashMap<String, String>,
    /// Per-auth session pool. Key = SHA-256 hex of the incoming Authorization
    /// header value; "" for requests without Authorization (uses static headers).
    sessions: RwLock<HashMap<String, Arc<AuthSession>>>,
}

impl HttpMcpSession {
    pub async fn start(config: &McpServerConfig) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let url = config
            .url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or("mcp.url is required for http/sse transport")?;
        let mut static_headers = HashMap::new();
        if let Some(env_json) = config.env.as_deref().filter(|s| !s.trim().is_empty()) {
            if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(env_json) {
                static_headers = map;
            }
        }
        let session = Self {
            id: config.id.clone(),
            url: url.to_string(),
            // 120s — достаточно для тяжёлых tool-call'ов (semantic_find, glob search
            // по индексам >1GB). Было 35s, что вызывало TaskGroup errors в Python SDK.
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(120))
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(90))
                .build()?,
            static_headers,
            sessions: RwLock::new(HashMap::new()),
        };
        Ok(session)
    }

    /// Get or create the per-auth session for this request.
    async fn get_auth_session(&self, extra_headers: &HashMap<String, String>) -> Arc<AuthSession> {
        let key = auth_key(extra_headers);
        // Fast path: already exists.
        if let Some(s) = self.sessions.read().await.get(&key) {
            tracing::trace!("MCP HTTP '{}': reusing auth session, key={}", self.id, &key[..8]);
            return s.clone();
        }
        // Slow path: create under write lock.
        let mut map = self.sessions.write().await;
        let is_new = !map.contains_key(&key);
        let session = map.entry(key.clone()).or_insert_with(|| Arc::new(AuthSession::new())).clone();
        if is_new {
            tracing::debug!("MCP HTTP '{}': new auth session created, key={}, pool_size={}", self.id, &key[..8], map.len());
        }
        session
    }

    /// First call performs `initialize` + `notifications/initialized`;
    /// concurrent callers on the same auth session wait instead of racing.
    async fn ensure_initialized(
        &self,
        auth_session: &AuthSession,
        extra_headers: &HashMap<String, String>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if auth_session.initialized.done.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        let _guard = auth_session.initialized.lock.lock().await;
        if auth_session.initialized.done.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(()); // somebody else finished while we waited
        }
        match self.do_initialize(auth_session, extra_headers).await {
            Ok(()) => {
                auth_session
                    .initialized
                    .done
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(())
            }
            Err(e) => Err(e), // not marked done: the next call retries
        }
    }

    async fn do_initialize(
        &self,
        auth_session: &AuthSession,
        extra_headers: &HashMap<String, String>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        tracing::debug!("MCP HTTP '{}': initializing new session", self.id);
        let mut req = JsonRpcRequest::new(
            "initialize",
            serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "ai-1c-server", "version": "0.1.0" }
            }),
        );
        // Forward auth headers to the initialize request too.
        for (k, v) in extra_headers {
            req = req.with_header(k.clone(), v.clone());
        }
        // call_inner: initialize must not re-enter ensure_initialized (cycle).
        self.call_inner(auth_session, req).await?;
        // Notification: no id, server answers 202/empty — ignore the outcome.
        let notif = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        let _ = self.post(auth_session, &notif, extra_headers).await;
        Ok(())
    }

    pub async fn call(
        &self,
        request: JsonRpcRequest,
    ) -> Result<JsonRpcResponse, Box<dyn std::error::Error + Send + Sync>> {
        let extra_headers = request.headers.clone();
        let auth_session = self.get_auth_session(&extra_headers).await;
        // Thin wrapper: guarantees one-shot initialize before the real work.
        self.ensure_initialized(&auth_session, &extra_headers).await?;
        self.call_inner(&auth_session, request).await
    }

    async fn call_inner(
        &self,
        auth_session: &AuthSession,
        mut request: JsonRpcRequest,
    ) -> Result<JsonRpcResponse, Box<dyn std::error::Error + Send + Sync>> {
        let extra_headers = request.headers.clone();
        let req_id = {
            let mut n = auth_session.next_id.lock().await;
            let id = *n;
            *n += 1;
            id
        };
        request.id = Some(serde_json::json!(req_id));
        let body = serde_json::to_value(&request)?;
        let target = serde_json::json!(req_id);

        // The session id must be known before the first non-initialize call,
        // but initialize itself is what provides it — so post() captures it.
        let value = match self.post(auth_session, &body, &extra_headers).await {
            Ok(v) => v,
            Err(e) if session_not_found(&e.to_string()) => {
                *auth_session.session_id.lock().await = None;
                Box::pin(self.ensure_initialized(auth_session, &extra_headers)).await?;
                return match self.post(auth_session, &body, &extra_headers).await {
                    Ok(v2) => Ok(serde_json::from_value::<JsonRpcResponse>(v2)?),
                    Err(_) => Err(e),
                };
            }
            Err(e) => return Err(e),
        };
        // Plain JSON-RPC response.
        if value.get("id").map_or(false, |id| id == &target) {
            return Ok(serde_json::from_value(value)?);
        }
        Err(format!("MCP HTTP: no response with id {req_id} from {}", self.url).into())
    }

    /// POST one JSON-RPC message, parse JSON or SSE (`data:`) response.
    /// Returns `Null` for empty (202 notification ack).
    async fn post(
        &self,
        auth_session: &AuthSession,
        body: &serde_json::Value,
        extra_headers: &HashMap<String, String>,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        let mut req = self
            .client
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .json(body);

        // Merge: static headers first, then extra (request) headers override them.
        let mut merged = self.static_headers.clone();
        for (k, v) in extra_headers {
            merged.insert(k.clone(), v.clone());
        }
        for (k, v) in &merged {
            req = req.header(k.as_str(), v.as_str());
        }

        let session_id = auth_session.session_id.lock().await.clone();
        if let Some(sid) = &session_id {
            req = req.header("mcp-session-id", sid);
        }

        tracing::debug!(
            "MCP HTTP '{}': POST {} with {} headers, session_id={:?}",
            self.id,
            self.url,
            merged.len(),
            session_id.as_deref().map(|s| &s[..8.min(s.len())])
        );

        let resp = req.send().await?;
        // Streamable HTTP servers may open a session on `initialize`: remember
        // the id and echo it back on every subsequent request.
        if let Some(sid) = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            if !sid.is_empty() {
                *auth_session.session_id.lock().await = Some(sid.to_string());
            }
        }
        if !resp.status().is_success() {
            let code = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let head = text.chars().take(300).collect::<String>();
            tracing::warn!("MCP HTTP '{}': {} -> {}: {}", self.id, self.url, code, head);
            return Err(format!("MCP HTTP {} -> {code}: {head}", self.url).into());
        }
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        // SSE framing: collect `data:` payloads, prefer the one matching our id.
        if text.contains("data:") {
            let want_id = body.get("id").cloned();
            let mut fallback: Option<serde_json::Value> = None;
            for line in text.lines() {
                let payload = line.strip_prefix("data:").map(str::trim).unwrap_or("");
                if payload.is_empty() || payload == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) {
                    if let Some(w) = &want_id {
                        if v.get("id").map_or(false, |id| id == w) {
                            return Ok(v);
                        }
                    }
                    if fallback.is_none() && (v.get("result").is_some() || v.get("error").is_some())
                    {
                        fallback = Some(v);
                    }
                }
            }
            if let Some(v) = fallback {
                return Ok(v);
            }
            return Err(format!("MCP HTTP: unparseable SSE response from {}", self.url).into());
        }
        Ok(serde_json::from_str(&text)?)
    }
}

/// Compute a stable session-pool key from the Authorization header.
/// Returns "" (empty string) when no Authorization is present — that means
/// "use static headers only".
fn auth_key(headers: &HashMap<String, String>) -> String {
    // Find Authorization case-insensitively.
    let auth_value = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
        .map(|(_, v)| v.as_str());

    match auth_value {
        Some(v) => {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(v.as_bytes());
            hex::encode(hasher.finalize())
        }
        None => String::new(),
    }
}

fn session_not_found(err: &str) -> bool {
    let lower = err.to_lowercase();
    // 404 "Session not found" — штатный ответ при stale session id.
    (err.contains("404") && lower.contains("session not found"))
        // 422 "Unexpected message, expect initialize request" — bsl-indexer serve
        // отвечает так, когда получает запрос с неактуальным session id.
        || (err.contains("422") && lower.contains("expect initialize"))
        // 400 "Server not initialized" — taskpad/MCP SDK сбрасывает сессию после
        // рестарта сервера; агрегатор должен переподключиться с initialize.
        || (err.contains("400") && lower.contains("not initialized"))
}