-- 022_opencode_session_bindings.sql
-- Постоянная привязка сессий OpenCode → пользователь 1С / база / сервер.
-- Пишется шлюзом (:9020) при создании сессии (POST /api/session) и при каждом
-- запросе к /api/session/{id}/... — переживает рестарт шлюза и истечение JWT,
-- в отличие от реестра в памяти. Нужна для статистики по сессиям (/stats).

CREATE TABLE IF NOT EXISTS opencode_session_bindings (
    session_id TEXT PRIMARY KEY,          -- id сессии OpenCode (ses_...)
    server_id TEXT NOT NULL,              -- id сервера OpenCode (opencode_servers.id)
    server_name TEXT NOT NULL,            -- имя сервера на момент записи
    base TEXT,                            -- база 1С (claim/header/?) или NULL
    user_id TEXT,                         -- sub из JWT пользователя 1С (NULL для AI-1C)
    client TEXT NOT NULL DEFAULT 'onec',  -- 'onec' | 'ai1c'
    created_at TEXT NOT NULL,             -- ISO UTC: когда привязка впервые записана
    updated_at TEXT NOT NULL              -- ISO UTC: последнее обновление
);

CREATE INDEX IF NOT EXISTS idx_oc_session_bindings_server ON opencode_session_bindings(server_name);
CREATE INDEX IF NOT EXISTS idx_oc_session_bindings_user ON opencode_session_bindings(user_id);
CREATE INDEX IF NOT EXISTS idx_oc_session_bindings_base ON opencode_session_bindings(base);