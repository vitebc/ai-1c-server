# AI 1C Enterprise Server

Сервер на Rust (Axum + SQLite + Tokio) с React SPA-админкой.
Централизованное управление MCP-серверами, конфигурациями 1С
и развёртывание клиентов в команде разработчиков.

## Монорепо: две части, один репозиторий

| Часть | Что это | Как деплоится |
|---|---|---|
| Корень (`src/`, `admin-ui/`, `migrations/`, `mcp/`) | Rust-сервер: MCP-шлюз + админка (prod :9224, dev :9225) | `scripts/deploy.sh` → `~/.config/ai-1c-server/adminka` |
| `agent/` | Python-бэкенд ИИ-агента (**FROZEN** 2026-12-08) | `agent/scripts/deploy_prod.sh` → `~/.config/ai-1c-server/1c-chat`, порт 8000 (prod) / 8001 (dev) |

Правила для `agent/` — в `agent/AGENTS.md`, dev/prod бэкенда — в
`agent/DEV_PROD.md`.

Связка между частями: админка читает/пишет файлы агентов в `agent/` (через
`server_settings(agent_project_root)`, дефолт `~/project/ai-1c-server/agent`),
управляет его `docker compose` и проксирует live-эндпоинты (`/health`,
`/tools`, `/agents`, `/skills`). Общий секрет — `JWT_SECRET` (в `agent/.env`).
**Dev-бэкенд должен брать агрегатор с dev-инстанса** (`AGG_MCP_URL` → `:9225`),
иначе тулзы MCP-серверов, добавленных в dev-БД, не появятся в `GET /tools`.

**Контент агентов (agents/skills/patterns) живёт в prod и не синхронизируется деплоем** — прод-админка коммитит в git прода. Dev — зеркало, обновляется только командой `agent/scripts/sync_from_prod.sh --apply` (по умолчанию dry-run). Правка агента на dev в прод не попадает.

**Разделение dev/prod:** ветка `master` — разработка (dev-демон на :9225,
`data/`, админка из репо). **Prod** живёт в
`/home/test/.config/ai-1c-server/adminka` — бинарник, `dist/`, `migrations/`.
Выкатка — `scripts/deploy.sh`. Данные: SQLite в `adminka/data/db.sqlite`.

**Правило безопасности:** после каждого изменения — локальный коммит
(`git add -A && git commit`). Если файл в `.gitignore` (не коммитится: `data/`, `admin-ui/dist/`,
`server.log`, `*.jar`) — сделать бэкап вручную (например,
`cp adminka/data/db.sqlite /tmp/opencode/db.sqlite.bak-<ts>` для prod) перед
опасной операцией. Не делать «большой» коммит в конце сессии.

**Правило верстки:** для любой работы с UI/версткой админки (`admin-ui/`)
обязательно использовать скил `ui-ux-pro-max` — консультироваться по
типографике, spacing, цветам, доступности и паттернам компоновки.

**Правило документации:** после каждого коммита проверять, нужно ли обновить документацию проекта (`API.md`, `AGENTS.md`, `SETUP.md`). Если в коммите изменились роуты, поведение API, структура админки или развёртывание — соответствующий файл обновляется в том же или следующем коммите.

## Состояние проекта

Работающие блоки (все покрыты API + UI):

- **Ядро** — `src/main.rs` (clap CLI: `migrate` + `run` по умолчанию, флаги
  `--data-dir`, `--http-port`, `--admin-dir`), `src/db/` (SQLite rusqlite
  bundled + авто-применение миграций), `GET /health`, кольцевой буфер логов
  (`src/log_buffer.rs`, 1000 записей в RAM + персистентное хранение в SQLite
  через таблицу `logs`, миграция 020), `src/web/` (embedded `admin-ui/dist`
  через `rust-embed`).
- **MCP Gateway** — `src/mcp/`: менеджер сессий с двумя транспортами
  (`ManagedSession::Stdio` — subprocess + JSON-RPC через stdio,
  `ManagedSession::Http` — входящий Streamable HTTP-клиент для удалённых
  серверов, `src/mcp/http_session.rs`), авто-`initialize`, hot-reload при
  CRUD, `bsl_ls.rs` (BSL Language Server), `skill_loader.rs` (серверные
  скиллы → MCP-тулзы), `protocol.rs`, `session.rs`, `config.rs`.
- **MCP HTTP-шлюз** — `src/api/mcp_http.rs` + `src/api/mcp.rs`:
  `POST /api/mcp-aggregated/mcp` (все серверы, имена `server__tool`),
  `GET` там же — SSE, per-server `/api/mcp/{id|name}` (алиас `.../mcp`),
  REST-инвентарь тулзов (`/api/mcp`, `/api/mcp-aggregated/tools`,
  `/api/mcp/{id|name}/tools`). `src/api/mcp_skills.rs` — скиллы как MCP.
- **Auth / RBAC** — `src/auth/mod.rs`: users в БД (argon2id), JWT 12h/7d,
  legacy machine-token, 4 роли, 23 секции, матрица ролей, rate-limit логина.
- **Admin CRUD API** — `src/api/admin/`: mcp_servers, skills,
  config_profiles, app (релизы десктоп-клиента), status, dashboard, settings,
  logs, fs, users, model_providers, bsl_ls, agent_files, agent_backend.
- **Приложение (updater)** — `src/updater/mod.rs` + `src/api/admin/app.rs`:
  релизы Tauri-клиента в `app_releases`, файлы в `data/releases/`. Публичные
  роуты `/api/update/{check,download/*,heartbeat}` — **только на шлюзе :9020**
  (без JWT); админка — `/api/admin/app/*` (секция RBAC `app`).
- **Баг-репорты из приложения** — `src/api/admin/bug_reports.rs`: таблица
  `bug_reports` (миграция 017), вложения png/jpg/webp/gif в
  `data/bug_reports/<id>/`. Приём — публичный `POST /api/bug-reports` без JWT
  (шлюз :9020 рядом с heartbeat + продублирован на основном сервере; контекст
  клиента дополняется из `app_clients` по `client_id`). Админка —
  `/api/admin/app/bug-reports*` (секция `app`), вкладка «Баг-репорты» на
  странице Приложение.
- **Базы 1С (публикации)** — `src/api/admin/bases_published.rs`: отдельный
  реестр веб-публикаций (`bases_published`, миграция 016; Имя/Заголовок/URL/Статус),
  не связан с мапой bases.conf и search-мапой (раздел «Базы 1С»). CRUD —
  `/api/admin/bases-published*` (секция RBAC `bases-published`, operator/prompter
  по умолчанию). Публичный `GET /api/bases` (без JWT, только включённые) отдаётся
  и на основном сервере (:9224/:9225), и на шлюзе OpenCode (:9020/:9025) — один
  источник. Вход в 1С (`/api/auth/login` на шлюзе) использует этот реестр как
  единственный источник: база должна быть в `bases_published` (enabled,
  title ≠ пусто), URL базы — поле `url` этой записи (мапа bases.conf для
  входа не нужна).
- **OpenCode Gateway** — `src/opencode/`: шлюз :9020 к серверам OpenCode
  (по одному на базу 1С). `admin.rs` — CRUD серверов + управление
  конфигами/агентами/скилами/тулзами (`/api/admin/opencode/*`, секция RBAC
  `opencode`). Вкладка «Проекты» (`admin.rs`: `/servers/{id}/projects*`)
  редактирует `projects/<server>/<project>/.opencode/opencode.jsonc` и ставит
  плагин `mcp-env-auth` (ассеты в `assets/opencode-plugins/mcp-env-auth/`,
  копия в `config_dir/plugins/mcp-env-auth/`); `.env` проекта не читается —
  только флаг `has_env`; `gateway.rs` — listener :9020 (прокси REST/SSE, реестр сессий,
  RLS-мост `/onec/rpc`). `GET /api/agent` агрегирует агентов всех включённых
   серверов: у каждого агента поля `server`/`server_title`/`server_id`,
   дубликаты имён сохраняются. Маршрутизация к серверу: реестр сессий →
   явный сервер (`X-OpenCode-Server` / `?server=`, имя или id) → база
   (`X-1C-Base` → `?base=` → claim JWT) → default. Вход в 1С из приложения (AI-1C): публичные
  `POST /api/auth/login` (Basic-запрос `POST {base}/hs/auth/token` — HTTP-сервис
  «Авторизация» `a1c_jwt`; проверка логина/пароля и выпуск токена на стороне 1С,
  шлюз отдаёт клиенту токен 1С как есть; база и URL — из реестра bases_published) и
  `GET /api/auth/me`; формат токена = как у формы 1С (`iss=1c-ai-chat`,
  `aud=mcp`, `sub=<логин>`, ключ = константа базы = `jwt_secret` шлюза). Инструменты 1С в OpenCode — штатный плагин v2
  (`Plugin.define` + `ctx.tool.transform`), генерируется кнопкой «Применить»
  (sync из 1С → generate index.ts → restart контейнера). RLS: JWT пользователя
  из формы подставляется шлюзом в запрос к `{base}/hs/mcp/rpc`. Вкладка Конфиг:
   все изменения — в textarea, файл пишется только по «Сохранить» (один PUT);
   имена провайдеров = имена с вкладки «Модели», default model — одна строка.
  **Статистика по сессиям** (`stats.rs`, секция RBAC `dashboard`): `GET
  /api/admin/opencode/stats/sessions` — список сессий через шлюз (фильтры
  период/сервер/агент/пользователь/база, сводки by_server/by_agent/by_user/
  by_base) + `.../stats/sessions/{server_id}/{session_id}` — деталь (токены,
  сообщения, tool-статистика по MCP-серверам, System & tools из context/usage,
  OpenCode ≥ 2.6). Привязка сессия→пользователь/база пишется шлюзом в
  `opencode_session_bindings` (миграция 022; backfill из `opencode_requests`
  при старте). Сводные `messages`/`mcp_calls`/`mcp_server_count` — из
  `opencode_session_msg_stats` (миграция 023): фоновый рефешер
  (`stats::spawn_msg_stats_refresher`, раз в 5 мин) обновляет сессии, у которых
  изменился `time.updated` на сервере OpenCode. Страница `/stats` в админке;
  старый `/opencode/stats` (запросы) оставлен для совместимости.
- **Admin UI** (React 19 + Vite 7 + Tailwind CSS v4 + react-router 7):
  Dashboard, MCP Servers, Models, Agent Studio, Skills, BSL LS, Configs,
  Приложение (Application), Logs, Users, OpenCode. Тёмная тема, i18n (ru),
  общие компоненты в `components/ui.tsx`.
- **Knowledge RAG** — прокси к独立ному MCP серверу knowledge-rag (Docker :8179)
   с LlamaCpp embeddings (Qwen3-Embedding-4B, 2560dim). Эндпоинты `/api/admin/knowledge-rag/*`:
   status, documents (CRUD), search, reingest (с ожиданием завершения). Заменяет старый
   Python RAG бэкенд (`/agent-backend/rag/*`). Документы монтируются из `~/.config/ai-1c-server/kb`.

Заглушки (модули есть, логики нет): `src/watcher/` (fsnotify-реиндекс).

## Сборка и разработка

```bash
# Демоны под user-level systemd (автоперезапуск + watchdog 60s):
systemctl --user status ai-1c-server-dev.service ai-1c-server-prod.service
systemctl --user restart ai-1c-server-{dev,prod}.service
journalctl --user -u ai-1c-server-{dev,prod}.service -f   # логи
# Установка/перевод под systemd: ./scripts/install-user-services.sh [dev|prod|all]

# Скриптовые запуски (legacy — systemd останавливает их сам при установке):
./scripts/start-dev.sh                                   # dev :9225
/home/test/.config/ai-1c-server/adminka/start.sh         # prod :9224 (CWD = adminka)

# Выкатка в prod (сборка + копирование + рестарт systemd-сервиса)
./scripts/deploy.sh      # ADM_DIR=... для переопределения пути prod

# Dev (раздельные процессы, hot-reload)
cd admin-ui && npm run dev          # Vite на :5173
cargo run -- --data-dir ./data      # Rust сервер на :9224 (локальная отладка)

# Admin UI отдельно
cd admin-ui && npm install && npm run build

# Сервис (systemd)
sudo ./scripts/install-service.sh   # + service-status.sh / service-logs.sh / uninstall-service.sh
```

- `start.sh` сам гоняет `migrate`, ждёт `/health` ~15 c, пишет `server.log`
  и `server.pid`; отказывается стартовать, если порт уже занят.
- Переопределяются env: `PORT`, `DATA_DIR` (дефолт `<dir>/data`).
- Миграции читаются из `./migrations` относительно CWD — prod-скрипты
  запускают бинарник с CWD = adminka, поэтому там лежит копия migrations.
- Бинарник: `ai-1c-server` (не `mini-ai-1c-server`).

### Обязательный цикл выката

```bash
# Dev: собрать и проверить на 9225
cd admin-ui && npm run build                        # НЕ коммитить при "error TS"
touch src/main.rs && cargo build --release --target x86_64-unknown-linux-gnu
git add -A && git commit -m "..."

# Prod (:9224): выкатка из корня
./scripts/deploy.sh
curl -s http://localhost:9224/ | grep -o 'index-[^"]*\.js'   # бандл обновился?
```

**Правило:** prod (`deploy.sh`) накатывать ТОЛЬКО после явного подтверждения
пользователя («накати прод», «деплой» и т.п.). После коммита и проверки на dev —
спросить, не запускать deploy самостоятельно.

`npm run build` не останавливается на ошибках tsc — при `error TS...`
в выводе коммит не делать и deploy.sh прервётся (иначе уедет сломанный
бандл в прод).

Перед добавлением нового модуля: создать `mod.rs` и зарегистрировать
в `main.rs`.

## Архитектура

```
main.rs           — точка входа, clap CLI
├── api/          — Axum route handlers
│   ├── admin/    — CRUD, RBAC-секции, agent-files/agent_backend
│   ├── mcp.rs, mcp_http.rs, mcp_skills.rs  — MCP HTTP/SSE шлюз
│   └── mod.rs    — сборка роутов, 404 для неизвестных /api/*
├── db/           — SQLite через rusqlite (bundled) + миграции
├── mcp/          — lifecycle сессий (stdio|http), JSON-RPC, BSL LS, скиллы
├── opencode/     — шлюз :9020 к серверам OpenCode (admin.rs + gateway.rs + stats.rs)
├── auth/         — argon2 + JWT + RBAC (роли, секции, rate-limit)
├── log_buffer.rs — кольцевой буфер логов + distinct targets
├── watcher/      — заглушка (fsnotify для авто-реиндекса)
├── updater/      — публичное API обновления клиента (check/download/heartbeat)
└── web/          — embedded admin-ui/dist (rust-embed)
```

Миграции: `001_initial.sql` (mcp_servers, skills, config_profiles,
client_versions, clients, server_settings, audit_log),
`002_add_instruction.sql`, `003_config_parent.sql`, `004_users.sql`,
`005_model_providers.sql`, `008_opencode.sql` (opencode_servers),
`015_app_releases.sql` (app_releases, app_clients — приложение),
`017_bug_reports.sql` (bug_reports — баг-репорты из приложения).

## RBAC (кратко; полная документация — `RBAC.md`, код — `src/auth/mod.rs`)

- 21 секция: `dashboard, mcp-servers, models, agent-studio, agent-agents,
  agent-skills, agent-patterns, agent-changes, agent-backend, agent-rag,
  bases1c, opencode, skills, bsl-ls, configs, app, logs, settings, fs, env,
  users, auth-manage` (полный список — `RBAC.md`).
- 4 роли: `admin` (всегда full, не настраивается), `operator` (все
  рабочие разделы), `viewer` (read-only), `prompter` (read-only, но пишет
  `agent-files/agents|skills|patterns`).
- Дефолты ролей переопределяются админом через `server_settings.role_sections`
  (матрица ролей, `GET/PUT /users/roles`).
- Per-user `sections` — только ВЫчитание из секций своей роли; выдача вне
  роли делается только через матрицу ролей.
- Свой пароль может менять кто угодно; свою роль/enable — нельзя; свои
  секции — нельзя никому, кроме admin.
- `auth_required` (по умолчанию 1) гейтит **только** MCP-шлюз; админка
  всегда логин/пароль (machine-токен → 401).

## Prod (adminka)

- **Prod (:9224):** `/home/test/.config/ai-1c-server/adminka` —
  бинарник `ai-1c-server`, `admin-ui/dist/`, `migrations/`, `data/` (SQLite).
  systemd-user сервис `ai-1c-server-prod.service`. Выкатка — `scripts/deploy.sh`.
- **БД:** SQLite в `adminka/data/db.sqlite`.
  Dev пишет в `<repo>/data`, prod — в `adminka/data`.

## Ключевые факты

- **`data/` в `.gitignore`** — runtime dev-демона (БД, индексы, сборки,
  BSL LS JAR); у prod своя `data/` в adminka.
- **`admin-ui/dist/`** вшивается в бинарник через `rust-embed`; в git не
  попадает (`.gitignore`), собирается всегда перед `cargo build`.
- **Тесты отсутствуют** (ни Rust, ни JS). Проверка фичи = временный объект
  через API (юзер/провайдер/агент), проверка кодов 200/400/403/404,
  удаление, восстановление состояния, затем commit+push.
- **Все MCP-серверы клиента** (1c-help, 1c-search, 1c-naparnik, 1c-metadata,
  BSL LS) живут на этом сервере; клиенты ходят по HTTP/WS. На клиенте
  остаётся EditorBridge (.NET named pipes).
- **Скиллы/агенты бэкендом перечитываются на каждый запрос** — рестарт
  сервера и бэкенда не нужен. В UI у скилла есть live-точка видимости
  (зелёная — бэкенд видит, жёлтая — доступен, но не в live-списке).
- **Дашборд** — один `GET /dashboard` вместо шести запросов; числа видны
  всем залогиненным (секция `dashboard` есть у всех ролей).
- **Пользовательские правки в `admin-ui`** (тёмная тема, i18n, `ui.tsx`,
  `errors.ts`, рескин страниц) лежат в дереве отдельными коммитами —
  не перетирать при правках.
- **Известный долг**: в `AgentStudio.tsx` / `McpServers.tsx` встречаются
  склеенные строки (мои правки без отступов) — работает, но неаккуратно.
- **OpenCode Gateway** — шлюз: **prod держит :9020, dev — :9025** (порт из
  env `OPENCODE_GATEWAY_PORT` в `~/.config/ai-1c-server/{dev,prod}.env`,
  БД не читает; порядок перезапуска: сначала prod, потом dev). Авторизация:
  JWT пользователя 1С или `X-AI1C-Token` (AI-1C анонимно), иначе 401.
  Логи обращений — общий LogBuffer (target `ai_1c_server::opencode::gateway`),
  читаются из prod-админки: `GET /api/admin/opencode/logs?limit=`.
  Серверы OpenCode живут в **`/home/test/project/1C-opencode`** (docker compose,
  порты 4040–4043; регистр `1C` важен — Linux case-sensitive). Конфиги сервера
  (`opencode.jsonc`, `agents/`, `skills/`, `tools/`, `plugins/`) лежат в
  `1C-opencode/config/<name>/` и монтируются в контейнер как
  `/root/.config/opencode`; поле `config_dir` в `opencode_servers` должно
  указывать именно туда (была ошибка: `1c-opencode` вместо `1C-opencode` →
  админка не видела конфиг/агентов). Инструменты 1С — штатный плагин v2
  (`Plugin.define` + `ctx.tool.transform`), генерируется кнопкой «Применить»
  (sync из 1С → generate index.ts → restart). RLS: JWT пользователя из формы
  подставляется шлюзом в `{base}/hs/mcp/rpc`. Кастомные тулзы из `tools/` и
  плагин v1 (`{id, server}`) в OpenCode 2.1.4 не работают — не использовать.

## Документация

- `API.md` — HTTP API (актуально, обновляется вместе с роутами).
- `docs/openapi.yaml` — **каноническая OpenAPI 3.1 спецификация** (179 путей, 236 операций).
  Генерируется из `api-map.json` + инвентаря кода скриптом `scripts/docs/generate_openapi.py`.
- `openapi.json` — сгенерированный JSON (вшивается в бинарник через `include_str!`).
- `API_MAP.md` — markdown-карта всех маршрутов, **перегенерируется из OpenAPI**
  скриптом `scripts/docs/generate_markdown.py`. Отдаётся публичным эндпоинтом
  `GET /api/api-map` (markdown; `?format=json` — OpenAPI JSON).
- **OpenAPI эндпоинты** (публичные, без JWT):
  - `GET /api/docs` — интерактивная Scalar API Reference страница (Try it out, Authorize)
  - `GET /api/openapi.json` — спецификация OpenAPI 3.1 (JSON)
  - `GET /api/openapi.yaml` — спецификация OpenAPI 3.1 (YAML)
- `assets/docs/` — Scalar API Reference 1.89.0 (CSS + JS bundle, вшиты в бинарник).
- `SETUP.md` — установка/развёртывание на VPS, systemd, MCP-клиенты.

**Правило:** после каждого коммита проверять необходимость обновления
документации проекта (`API.md`, `AGENTS.md`, `SETUP.md`) — если в коммите
изменились роуты, поведение API, структура админки или развёртывание,
соответствующий файл обновляется в том же или следующем коммите.

**Генерация OpenAPI:** при изменении маршрутов запустить:
```bash
python3 scripts/docs/extract_routes.py > /tmp/opencode/routes_inventory.json
python3 scripts/docs/generate_openapi.py      # → docs/openapi.yaml + openapi.json
python3 scripts/docs/generate_markdown.py     # → API_MAP.md
```

## Backup & Recovery

### Автоматическое резервное копирование

Проект автоматически пушится в GitHub и копируется в `~/zhvv/Backup/ai-1c-server`
**после каждого коммита** через git hook (`.git/hooks/post-commit`, скилл
`~/zhvv/skills/git-backup-hook`, адаптирован под Linux):

**Что делает hook:**
1. Пушит изменения в GitHub (`git push origin master`)
2. Создаёт архив проекта (`git archive HEAD`, исключает `.git`, `target/`, `node_modules/`, `dist/`)
3. Копирует архив `ai-1c-server-YYYYMMDD-HHMMSS.tar.gz` в `~/zhvv/Backup/ai-1c-server`
4. Ротирует старые бэкапы (оставляет 10 последних)

**Важно:** hook локальный (не в репозитории), нужно настроить на каждой машине отдельно.

### Восстановление проекта

Если проект потерян:
1. Склонируй из GitHub: `git clone https://github.com/vitebc/ai-1c-server.git`
2. Или восстанови из последнего бэкапа в `~/zhvv/Backup/ai-1c-server`
