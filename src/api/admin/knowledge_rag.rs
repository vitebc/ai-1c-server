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

    // get_index_stats возвращает {"status": "...", "stats": {...}}
    let inner_stats = stats.get("stats").cloned().unwrap_or(stats.clone());

    Ok(Json(json!({
        "provider": "llamacpp",
        "documents": inner_stats.get("total_documents").and_then(|v| v.as_u64()).unwrap_or(0),
        "chunks": inner_stats.get("total_chunks").and_then(|v| v.as_u64()).unwrap_or(0),
        "embedding_dim": inner_stats.get("embedding_dim").and_then(|v| v.as_u64()).unwrap_or(2560),
        "kb_min_score": 0.3,
        "skill_match_threshold": 0.5,
        "kb_dir": "/app/documents",
        "kb_dir_exists": true,
        "collections": [],
        "raw": inner_stats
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
/// knowledge-rag идентифицирует документы путём (filepath), не id.
pub async fn document(Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, String)> {
    let result = call_mcp_tool("get_document", json!({ "filepath": id })).await?;
    let text = extract_text(&result);

    // get_document возвращает {"status": "...", "document": {...}}.
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let doc = parsed.get("document").cloned().unwrap_or(parsed);

    Ok(Json(json!({
        "id": doc.get("filename").and_then(|v| v.as_str()).unwrap_or(&id),
        "title": doc.get("filename").and_then(|v| v.as_str()).unwrap_or(""),
        "source": doc.get("source").and_then(|v| v.as_str()).unwrap_or(""),
        "content": doc.get("content").and_then(|v| v.as_str()).unwrap_or(&text),
        "chunks": doc.get("chunk_count").and_then(|v| v.as_u64()).unwrap_or(0),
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

    // search_knowledge возвращает JSON: {"status": "success"|"no_results"|"error", "results": [...]}.
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "results": [] }));

    // Явная ошибка от инструмента (пустой запрос, неверная категория и т.п.).
    if parsed.get("status").and_then(|s| s.as_str()) == Some("error") {
        let msg = parsed.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown search error");
        return Ok(Json(json!({
            "query": body.query,
            "min_score": body.min_score.unwrap_or(0.3),
            "found": false,
            "fragments": [],
            "error": msg
        })));
    }

    let fragments: Vec<Value> = parsed
        .get("results")
        .and_then(|f| f.as_array())
        .map(|arr| {
            arr.iter()
                .map(|f| {
                    json!({
                        "title": f.get("filename").and_then(|s| s.as_str())
                            .or_else(|| f.get("source").and_then(|s| s.as_str()))
                            .unwrap_or(""),
                        "text": f.get("content").and_then(|c| c.as_str()).unwrap_or(""),
                        "score": f.get("score").and_then(|s| s.as_f64()).unwrap_or(0.0),
                        "source": f.get("source").and_then(|s| s.as_str()).unwrap_or(""),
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
    #[allow(dead_code)]
    pub collection: Option<String>,
    /// Smart reindex: re-embed every file (по умолчанию false).
    pub force: Option<bool>,
    /// Nuclear rebuild (delete + re-embed) — после смены модели эмбеддингов.
    pub full_rebuild: Option<bool>,
    #[allow(dead_code)]
    pub resume: Option<bool>,
    #[allow(dead_code)]
    pub agent: Option<String>,
    #[allow(dead_code)]
    pub limit: Option<u32>,
}

/// POST /knowledge-rag/reingest — переинжест коллекции.
/// Запускает фоновый reindex и ЖДЁТ завершения (опрос get_reindex_status),
/// возвращая финальные цифры — как ожидает фронтенд.
pub async fn reingest(Json(body): Json<ReingestBody>) -> Result<Json<Value>, (StatusCode, String)> {
    let mut args = json!({});
    if let Some(force) = body.force {
        args["force"] = json!(force);
    }
    if let Some(full) = body.full_rebuild {
        args["full_rebuild"] = json!(full);
    }

    let result = call_mcp_tool("reindex_documents", args).await?;
    let text = extract_text(&result);
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "status": text }));

    let status = parsed.get("status").and_then(|s| s.as_str()).unwrap_or("started");

    // already_running / started — ждём завершения в фоне.
    if status == "started" || status == "already_running" {
        wait_reindex_done().await?;
    }

    // Финальные цифры из get_reindex_status → last_result.
    let stats_result = call_mcp_tool("get_reindex_status", json!({})).await?;
    let stats_text = extract_text(&stats_result);
    let stats: Value = serde_json::from_str(&stats_text).unwrap_or_default();
    let last = stats
        .get("reindex")
        .and_then(|r| r.get("last_result"))
        .cloned()
        .unwrap_or_default();

    // Итоговое состояние индекса (документы/чанки).
    let index_stats = call_mcp_tool("get_index_stats", json!({})).await.ok();
    let idx: Value = index_stats
        .as_ref()
        .map(|r| {
            serde_json::from_str(&extract_text(r)).unwrap_or_default()
        })
        .unwrap_or_default();
    let inner_stats = idx.get("stats").cloned().unwrap_or(idx);

    Ok(Json(json!({
        "ok": true,
        "status": status,
        "documents": last.get("indexed").and_then(|v| v.as_u64())
            .or_else(|| inner_stats.get("total_documents").and_then(|v| v.as_u64()))
            .unwrap_or(0),
        "chunks": last.get("chunks_added").and_then(|v| v.as_u64())
            .or_else(|| inner_stats.get("total_chunks").and_then(|v| v.as_u64()))
            .unwrap_or(0),
        "files": last.get("total_files").and_then(|v| v.as_u64()).unwrap_or(0),
        "removed": last.get("deleted").and_then(|v| v.as_u64()).unwrap_or(0),
        "updated": last.get("updated").and_then(|v| v.as_u64()).unwrap_or(0),
        "skipped": last.get("skipped").and_then(|v| v.as_u64()).unwrap_or(0),
        "errors": last.get("errors").and_then(|v| v.as_u64()).unwrap_or(0),
        "error": null
    })))
}

/// Опрашивает get_reindex_status, пока reindex.active == true.
/// Максимум ~10 минут (300 итераций × 2 c).
async fn wait_reindex_done() -> Result<(), (StatusCode, String)> {
    for _ in 0..300 {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let ok = call_mcp_tool("get_reindex_status", json!({})).await;
        if let Ok(result) = ok {
            let text = extract_text(&result);
            if let Ok(stats) = serde_json::from_str::<Value>(&text) {
                let active = stats
                    .get("reindex")
                    .and_then(|r| r.get("active"))
                    .and_then(|a| a.as_bool())
                    .unwrap_or(false);
                if !active {
                    return Ok(());
                }
            }
        }
    }
    Err((
        StatusCode::GATEWAY_TIMEOUT,
        "Reindex did not finish within 10 minutes".to_string(),
    ))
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
    let filename = body.filename.clone().unwrap_or_else(|| format!("{}.md", body.title));

    // add_document(content, filepath, category) — filepath относительно documents_dir.
    let result = call_mcp_tool("add_document", json!({
        "content": body.content,
        "filepath": filename
    }))
    .await?;

    let text = extract_text(&result);
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));

    Ok(Json(json!({
        "ok": true,
        "id": parsed.get("filepath").and_then(|v| v.as_str()).unwrap_or(&filename),
        "chunks": parsed.get("chunks_created").and_then(|v| v.as_u64()).unwrap_or(0),
        "title": body.title,
        "error": null
    })))
}

/// DELETE /knowledge-rag/documents/{id} — удаление документа.
pub async fn delete_document(
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let result = call_mcp_tool("remove_document", json!({ "filepath": id })).await?;
    let text = extract_text(&result);

    Ok(Json(json!({
        "ok": true,
        "message": text,
        "error": null
    })))
}
