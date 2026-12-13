-- Пользователи 1С — уникальные логины из тулзы get_users опубликованных баз.
-- Синхронизируется вручную кнопкой «Синхронизировать» на вкладке «Пользователи 1С».

CREATE TABLE IF NOT EXISTS onec_users (
    id TEXT PRIMARY KEY,                          -- uuid v4
    username TEXT NOT NULL,                       -- логин (как вернула тулза)
    source_base TEXT NOT NULL DEFAULT '',         -- имя базы из bases_published, которая вернула
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Уникальность по LOWER(username): один логин — одна запись.
CREATE UNIQUE INDEX IF NOT EXISTS idx_onec_users_username_lower
    ON onec_users(LOWER(username));