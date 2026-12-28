-- 023_opencode_session_msg_stats.sql
-- Агрегаты сообщений и tool-вызовов по сессиям OpenCode для общей статистики
-- (/stats, сводка). OpenCode отдаёт их только пер-сессией (GET /api/session/{id}/message),
-- поэтому фоновый рефешер (opencode::stats::spawn_msg_stats_refresher) собирает их
-- в эту таблицу: раз в несколько минут обновляет сессии, у которых изменился
-- time.updated на сервере OpenCode (или по которым агрегата ещё нет).
-- Эндпоинт списка /stats/sessions только читает таблицу — страница остаётся быстрой.

CREATE TABLE IF NOT EXISTS opencode_session_msg_stats (
    session_id TEXT PRIMARY KEY,          -- id сессии OpenCode (ses_...)
    server_id TEXT NOT NULL,              -- id сервера OpenCode (opencode_servers.id)
    user_msgs INTEGER NOT NULL DEFAULT 0,      -- сообщений пользователя
    assistant_msgs INTEGER NOT NULL DEFAULT 0, -- сообщений ассистента
    tool_calls INTEGER NOT NULL DEFAULT 0,     -- всего вызовов инструментов (mcp + builtin)
    mcp_calls INTEGER NOT NULL DEFAULT 0,      -- вызовов инструментов MCP-серверов
    builtin_calls INTEGER NOT NULL DEFAULT 0,  -- вызовов встроенных инструментов OpenCode
    mcp_servers TEXT NOT NULL DEFAULT '[]',    -- JSON-массив имён использованных MCP-серверов
    session_updated_ms INTEGER,                -- time.updated сессии на момент подсчёта (unix ms)
    fetched_at INTEGER NOT NULL                -- unix ms: когда посчитан агрегат
);
