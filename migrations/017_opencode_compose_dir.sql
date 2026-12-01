-- Каталог docker-compose.yml для сервера (пусто = глобальный корень 1C-opencode).
ALTER TABLE opencode_servers ADD COLUMN compose_dir TEXT NOT NULL DEFAULT '';
