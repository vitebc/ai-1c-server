use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::config::McpServerConfig;
use super::http_session::HttpMcpSession;
use super::protocol::{JsonRpcRequest, JsonRpcResponse};
use super::session::McpSession;

enum ManagedSession {
    Stdio(Arc<McpSession>),
    Http(Arc<HttpMcpSession>),
}

pub struct McpManager {
    sessions: RwLock<HashMap<String, Arc<ManagedSession>>>,
}

impl McpManager {
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
        }
    }

    pub async fn load_from_db(&self, db: &Arc<tokio::sync::Mutex<crate::db::Database>>) {
        let guard = db.lock().await;
        let configs = match McpServerConfig::load_all(&*guard) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("Failed to load MCP configs: {}", e);
                return;
            }
        };
        for config in &configs {
            if let Err(e) = self.start_server(config).await {
                tracing::error!("Failed to start MCP server '{}': {}", config.id, e);
            }
        }
    }

    pub async fn start_server(
        &self,
        config: &McpServerConfig,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Hot-reload safe: stop previous session for this id first.
        self.stop_server(&config.id).await;
        let session = match config.transport.as_str() {
            "stdio" => ManagedSession::Stdio(Arc::new(McpSession::start(config).await?)),
            "http" | "sse" => {
                let s = HttpMcpSession::start(config).await.map_err(|e| {
                    format!(
                        "MCP HTTP '{}' ({}): {e}",
                        config.id,
                        config.url.as_deref().unwrap_or("-")
                    )
                })?;
                ManagedSession::Http(Arc::new(s))
            }
            other => {
                tracing::warn!(
                    "MCP server '{}': transport '{}' not yet supported",
                    config.id,
                    other
                );
                return Ok(());
            }
        };
        self.sessions
            .write()
            .await
            .insert(config.id.clone(), Arc::new(session));
        tracing::info!("MCP server '{}' started ({})", config.id, config.transport);
        Ok(())
    }

    pub async fn stop_server(&self, id: &str) {
        // Снимаем с карты под write-lock, но убиваем subprocess уже после
        // освобождения: `shutdown` ждёт з reap'а процесса, и держать
        // write-lock на это время нельзя — он блокирует ВСЕ вызовы
        // ко всем серверам.
        let session = self.sessions.write().await.remove(id);
        if let Some(session) = session {
            if let ManagedSession::Stdio(s) = &*session {
                s.shutdown().await;
            }
            // Http sessions are stateless: dropping is enough.
            tracing::info!("MCP server '{}' stopped", id);
        }
    }

    /// True if the session exists AND actually answers a JSON-RPC ping.
    /// Stdio sessions are probed with `ping` (cheap, no side effects);
    /// Http/SSE sessions were already round-tripped at start (`initialize`),
    /// so presence in the map is enough — probing them would add latency to
    /// every dashboard refresh.
    pub async fn is_running(&self, id: &str) -> bool {
        // Клонируем `Arc` и отпускаем read-lock до сетевого/stdio-обмена:
        // иначе ping в дашборде заблокирует рестарт любого сервера.
        let session = self.sessions.read().await.get(id).cloned();
        match session {
            Some(session) => match &*session {
                ManagedSession::Stdio(s) => s.ping().await,
                ManagedSession::Http(_) => true,
            },
            None => false,
        }
    }

    /// Сессия есть в карте, но не отвечает на ping (мёртвый subprocess:
    /// pipe записывается в никуда без ошибки). Убираем труп и запускаем
    /// заново из конфига. Возвращает true, если перезапуск удался.
    pub async fn restart_if_dead(
        &self,
        db: &Arc<tokio::sync::Mutex<crate::db::Database>>,
        id: &str,
    ) -> bool {
        let dead = self.sessions.read().await.contains_key(id) && !self.is_running(id).await;
        if !dead {
            return false;
        }
        let cfg: Option<McpServerConfig> = {
            let guard = db.lock().await;
            guard
                .conn
                .query_row(
                    "SELECT id, name, description, server_type, transport, command, args, env, url, enabled, config
                     FROM mcp_servers WHERE id = ?1",
                    [id],
                    |row| {
                        Ok(McpServerConfig {
                            id: row.get(0)?,
                            name: row.get(1)?,
                            description: row.get(2)?,
                            server_type: row.get(3)?,
                            transport: row.get(4)?,
                            command: row.get(5)?,
                            args: row.get(6)?,
                            env: row.get(7)?,
                            url: row.get(8)?,
                            enabled: row.get::<_, i32>(9)? != 0,
                            config: row.get(10)?,
                        })
                    },
                )
                .ok()
        };
        let Some(cfg) = cfg else { return false };
        tracing::warn!("MCP server '{id}' session is dead — restarting from config");
        match self.start_server(&cfg).await {
            Ok(()) => true,
            Err(e) => {
                tracing::error!("MCP server '{id}' restart failed: {e}");
                false
            }
        }
    }

    /// Ask a running session for its tool list (used by the aggregated gateway).
    pub async fn list_tools(&self, server_id: &str) -> Result<Vec<serde_json::Value>, McpError> {
        let req = JsonRpcRequest::new("tools/list", serde_json::json!({}));
        let resp = self.call(server_id, req).await?;
        Ok(resp
            .result
            .and_then(|r| r.get("tools").cloned())
            .and_then(|t| t.as_array().cloned())
            .unwrap_or_default())
    }

    /// Ask a running session for its tool list, forwarding auth headers.
    pub async fn list_tools_with_headers(
        &self,
        server_id: &str,
        extra_headers: &HashMap<String, String>,
    ) -> Result<Vec<serde_json::Value>, McpError> {
        let mut req = JsonRpcRequest::new("tools/list", serde_json::json!({}));
        for (k, v) in extra_headers {
            req = req.with_header(k.clone(), v.clone());
        }
        let resp = self.call(server_id, req).await?;
        Ok(resp
            .result
            .and_then(|r| r.get("tools").cloned())
            .and_then(|t| t.as_array().cloned())
            .unwrap_or_default())
    }

    /// Call a single tool on a running session, return the raw `result`.
    pub async fn call_tool(
        &self,
        server_id: &str,
        tool: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, McpError> {
        let req = JsonRpcRequest::new(
            "tools/call",
            serde_json::json!({ "name": tool, "arguments": arguments }),
        );
        let resp = self.call(server_id, req).await?;
        if let Some(err) = resp.error {
            return Err(McpError::CallError(err.message));
        }
        Ok(resp.result.unwrap_or(serde_json::Value::Null))
    }

    pub async fn call(
        &self,
        server_id: &str,
        request: JsonRpcRequest,
    ) -> Result<JsonRpcResponse, McpError> {
        let client_id = request.id.clone();
        // Читаем карту и сразу отпускаем лок: сам вызов идёт уже без него.
        // Иначе `start_server`/`stop_server` (write-lock) ждали бы конца
        // каждого текущего вызова — глобальная блокировка шлюза.
        let session = self
            .sessions
            .read()
            .await
            .get(server_id)
            .cloned()
            .ok_or_else(|| McpError::NotFound(server_id.to_string()))?;
        let mut response = match &*session {
            ManagedSession::Stdio(s) => s
                .call(request)
                .await
                .map_err(|e| McpError::CallError(e.to_string()))?,
            ManagedSession::Http(s) => s
                .call(request)
                .await
                .map_err(|e| McpError::CallError(e.to_string()))?,
        };
        if let Some(cid) = client_id {
            response.id = cid;
        }
        Ok(response)
    }

    pub async fn shutdown_all(&self) {
        let sessions: Vec<Arc<ManagedSession>> = self
            .sessions
            .write()
            .await
            .drain()
            .map(|(_, s)| s)
            .collect();
        for session in sessions {
            if let ManagedSession::Stdio(s) = &*session {
                s.shutdown().await;
            }
        }
    }
}

#[derive(Debug)]
pub enum McpError {
    NotFound(String),
    CallError(String),
}

impl std::fmt::Display for McpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            McpError::NotFound(id) => write!(f, "MCP server '{}' not found", id),
            McpError::CallError(msg) => write!(f, "MCP call failed: {}", msg),
        }
    }
}

impl std::error::Error for McpError {}
