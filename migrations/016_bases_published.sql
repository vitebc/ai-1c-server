-- Базы 1С (публикации): отдельный реестр веб-публикаций баз.
-- Независим от мапы backend/bases.conf и search-мапы (раздел «Базы 1С»).
-- Публичный GET /api/bases отдаёт только строки с enabled = 1.

CREATE TABLE IF NOT EXISTS bases_published (
    id TEXT PRIMARY KEY,                          -- uuid v4
    name TEXT NOT NULL UNIQUE,                    -- Имя
    title TEXT NOT NULL DEFAULT '',               -- Заголовок
    url TEXT NOT NULL,                            -- URL публикации
    enabled INTEGER NOT NULL DEFAULT 1,           -- Статус: 1 = Включена, 0 = Выключена
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_bases_published_enabled
    ON bases_published(enabled);
