-- Баг-репорты из десктоп-приложения (Tauri). Клиент шлёт POST /api/bug-reports
-- без JWT (паттерн heartbeat), админка ведёт реестр в разделе «Приложение».
-- Контекст клиента (version/platform/hostname/user_name) дублируется из тела
-- запроса — сервер кросс-проверяет по app_clients, но принимает и неизвестный client_id.

CREATE TABLE IF NOT EXISTS bug_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    client_id TEXT NOT NULL DEFAULT '',   -- uuid клиента (как в app_clients)
    version TEXT NOT NULL DEFAULT '',     -- версия приложения
    platform TEXT NOT NULL DEFAULT '',    -- linux | windows | darwin
    hostname TEXT NOT NULL DEFAULT '',
    user_name TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL,                  -- короткое описание (1..200)
    message TEXT NOT NULL,                -- полный текст проблемы (<=64КБ)
    attachments TEXT NOT NULL DEFAULT '[]',-- JSON-массив имён файлов в data/bug_reports/<id>/
    status TEXT NOT NULL DEFAULT 'new',   -- new | in_progress | resolved | closed | wontfix
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_bug_reports_status
    ON bug_reports(status, id DESC);
CREATE INDEX IF NOT EXISTS idx_bug_reports_client
    ON bug_reports(client_id);
