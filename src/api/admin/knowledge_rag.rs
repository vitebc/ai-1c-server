//! Knowledge RAG API — прокси к knowledge-rag MCP серверу (:8179).
//!
//! Заменяет старый Python RAG бэкенд. Эндпоинты зеркалируют прежний REST API
//! (/agent-backend/rag/*), но internally вызывают MCP tools через streamable-http.

use axum::{
    extract::{Path, Query},
    http::StatusCode,
    Json,
};
use serde_json::{json, Value};

/// Базовый URL knowledge-rag MCP сервера.
const KNOWLEDGE_RAG_URL: &str = "http://localhost:8179/mcp";

/// Таймаут для MCP запросов (секунды).
const MCP_TIMEOUT_SECS: u64 = 120;

// ─── MCP прокси ─────────────────────────────────────────────────────────────

/// Вызывает MCP tool на knowledge-rag сервере.
async fn call_mcp_tool(tool_name: &str, arguments: Value) -> Result<Value, (StatusCode, String)> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(MCP_TIMEOUT_SECS))
        .build()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("HTTP client error: {e}")))?;

    // 1. Initialize (для streamable-http нужна session).
    let init_body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "ai-1c-admin", "version": "1.0" }
        }
    });

    let init_resp = client
        .post(KNOWLEDGE_RAG_URL)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&init_body)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("Knowledge-rag unreachable: {e}")))?;

    // Извлекаем Mcp-Session-Id из заголовков ответа.
    let session_id = init_resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    // Читаем тело initialize ответа (не обязательно, но полезно для отладки).
    let _init_text = init_resp.text().await.unwrap_or_default();

    // 2. Tools/call с session ID.
    let call_body = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": arguments
        }
    });

    let mut req = client
        .post(KNOWLEDGE_RAG_URL)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");

    if !session_id.is_empty() {
        req = req.header("Mcp-Session-Id", &session_id);
    }

    let resp = req
        .json(&call_body)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("MCP call failed: {e}")))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Read response failed: {e}")))?;

    if !status.is_success() {
        return Err((
            StatusCode::BAD_GATEWAY,
            format!("Knowledge-rag returned {status}: {}", &text[..text.len().min(500)]),
        ));
    }

    // Парсим SSE или JSON ответ.
    // Streamable-http может вернуть text/event-stream с строками "data: {...}".
    let parsed: Value = if text.starts_with("event:") || text.contains("\ndata:") {
        // SSE формат: ищем последнюю строку "data: {...}".
        text.lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .last()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_else(|| json!({ "error": "Failed to parse SSE response" }))
    } else {
        serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }))
    };

    // Извлекаем result из JSON-RPC envelope.
    if let Some(error) = parsed.get("error") {
        let msg = error
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown MCP error");
        return Err((StatusCode::BAD_GATEWAY, format!("MCP error: {msg}")));
    }

    Ok(parsed.get("result").cloned().unwrap_or(parsed))
}

/// Извлекает текст из MCP tool result (content array).
fn extract_text(result: &Value) -> String {
    if let Some(content) = result.get("content").and_then(|c| c.as_array()) {
        content
            .iter()
            .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n")
    } else if let Some(text) = result.get("text").and_then(|t| t.as_str()) {
        text.to_string()
    } else {
        serde_json::to_string_pretty(result).unwrap_or_default()
    }
}

// ─── API handlers ───────────────────────────────────────────────────────────

/// GET /knowledge-rag/status — статус индекса.
pub async fn status() -> Result<Json<Value>, (StatusCode, String)> {
    let result = call_mcp_tool("get_index_stats", json!({})).await?;
    
    // Парсим текст как JSON (tool возвращает JSON строку).
    let text = extract_text(&result);
    let stats: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));

    Ok(Json(json!({
        "provider": "llamacpp",
        "documents": stats.get("document_count").and_then(|v| v.as_u64()).unwrap_or(0),
        "chunks": stats.get("chunk_count").and_then(|v| v.as_u64()).unwrap_or(0),
        "embedding_dim": stats.get("embedding_dim").and_then(|v| v.as_u64()).unwrap_or(2560),
        "kb_min_score": 0.3,
        "skill_match_threshold": 0.5,
        "kb_dir": "/app/documents",
        "kb_dir_exists": true,
        "collections": [],
        "raw": stats
    })))
}

#[derive(serde::Deserialize)]
pub struct DocumentsQuery {
    pub q: Option<String>,
    pub collection: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// GET /knowledge-rag/documents — список документов.
pub async fn documents(
    Query(q): Query<DocumentsQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut args = json!({});
    if let Some(limit) = q.limit {
        args["limit"] = json!(limit.min(200));
    }
    if let Some(offset) = q.offset {
        args["offset"] = json!(offset);
    }

    let result = call_mcp_tool("list_documents", args).await?;
    let text = extract_text(&result);
    
    // list_documents возвращает JSON с documents array.
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "documents": [] }));

    Ok(Json(json!({
        "items": parsed.get("documents").and_then(|d| d.as_array()).cloned().unwrap_or_default(),
        "total": parsed.get("total").and_then(|t| t.as_u64()).unwrap_or(0),
        "error": null
    })))
}

/// GET /knowledge-rag/documents/{id} — детали документа.
pub async fn document(Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, String)> {
    let result = call_mcp_tool("get_document", json!({ "document_id": id })).await?;
    let text = extract_text(&result);

    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "content": text }));

    Ok(Json(json!({
        "id": parsed.get("id").and_then(|v| v.as_str()).unwrap_or(&id),
        "title": parsed.get("title").and_then(|v| v.as_str()).unwrap_or(""),
        "source": parsed.get("source").and_then(|v| v.as_str()).unwrap_or(""),
        "content": parsed.get("content").and_then(|v| v.as_str()).unwrap_or(&text),
        "chunks": parsed.get("chunk_count").and_then(|v| v.as_u64()).unwrap_or(0),
        "error": null
    })))
}

#[derive(serde::Deserialize)]
pub struct SearchBody {
    pub query: String,
    pub top_k: Option<u32>,
    pub min_score: Option<f64>,
}

/// POST /knowledge-rag/search — поиск по базе знаний.
pub async fn search(Json(body): Json<SearchBody>) -> Result<Json<Value>, (StatusCode, String)> {
    let mut args = json!({ "query": body.query });
    if let Some(top_k) = body.top_k {
        args["top_k"] = json!(top_k.min(20));
    }
    if let Some(min_score) = body.min_score {
        args["min_score"] = json!(min_score);
    }

    let result = call_mcp_tool("search_knowledge", args).await?;
    let text = extract_text(&result);

    // search_knowledge возвращает JSON с fragments array.
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "fragments": [] }));

    let fragments: Vec<Value> = parsed
        .get("fragments")
        .and_then(|f| f.as_array())
        .map(|arr| {
            arr.iter()
                .map(|f| {
                    json!({
                        "title": f.get("source").and_then(|s| s.as_str()).unwrap_or(""),
                        "text": f.get("content").and_then(|c| c.as_str())
                            .or_else(|| f.get("snippet").and_then(|s| s.as_str()))
                            .unwrap_or(""),
                        "score": f.get("score").and_then(|s| s.as_f64()).unwrap_or(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(Json(json!({
        "query": body.query,
        "min_score": body.min_score.unwrap_or(0.3),
        "found": !fragments.is_empty(),
        "fragments": fragments,
        "error": null
    })))
}

#[derive(serde::Deserialize)]
pub struct ReingestBody {
    pub collection: Option<String>,
    pub replace: Option<bool>,
    pub profile: Option<String>,
    pub agent: Option<String>,
    pub limit: Option<u32>,
}

/// POST /knowledge-rag/reingest — переинжест коллекции.
pub async fn reingest(Json(body): Json<ReingestBody>) -> Result<Json<Value>, (StatusCode, String)> {
    let mut args = json!({});
    if let Some(ref collection) = body.collection {
        args["collection"] = json!(collection);
    }
    if let Some(replace) = body.replace {
        args["force"] = json!(replace);
    }

    let result = call_mcp_tool("reindex_documents", args).await?;
    let text = extract_text(&result);

    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "status": text }));

    Ok(Json(json!({
        "ok": true,
        "message": "Reindex started in background",
        "status": parsed.get("status").and_then(|s| s.as_str()).unwrap_or("started"),
        "error": null
    })))
}

#[derive(serde::Deserialize)]
pub struct UploadBody {
    pub title: String,
    pub content: String,
    pub collection: Option<String>,
    #[allow(dead_code)]
    pub access_profile: Option<String>,
    #[allow(dead_code)]
    pub agent_name: Option<String>,
    pub filename: Option<String>,
}

/// POST /knowledge-rag/documents — загрузка документа.
pub async fn upload_document(
    Json(body): Json<UploadBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let filename = body.filename.unwrap_or_else(|| format!("{}.md", body.title));

    let result = call_mcp_tool("add_document", json!({
        "title": body.title,
        "content": body.content,
        "filename": filename
    }))
    .await?;

    let text = extract_text(&result);
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));

    Ok(Json(json!({
        "ok": true,
        "id": parsed.get("document_id").and_then(|v| v.as_str()).unwrap_or(""),
        "chunks": parsed.get("chunk_count").and_then(|v| v.as_u64()).unwrap_or(0),
        "title": body.title,
        "error": null
    })))
}

/// DELETE /knowledge-rag/documents/{id} — удаление документа.
pub async fn delete_document(
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let result = call_mcp_tool("remove_document", json!({ "document_id": id })).await?;
    let text = extract_text(&result);

    Ok(Json(json!({
        "ok": true,
        "message": text,
        "error": null
    })))
}
