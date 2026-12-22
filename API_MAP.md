# API Map — ai-1c-server

Полная карта HTTP-маршрутов сервера, собранная из кода (актуально на 2026-12-22).
Подробности по телам запросов/ответов — в [API.md](API.md); роли и секции — в [RBAC.md](RBAC.md).

## Инстансы и порты

| Инстанс | Порт | Что обслуживает |
|---|---|---|
| Dev (основной сервер) | :9225 | API + админка, БД `<repo>/data` |
| Prod (старая админка, legacy) | :9224 | API + админка, БД `adminka/data/db.sqlite` |
| Prod (новая админка) | :9010 | тот же prod-бэкенд |
| OpenCode Gateway prod | :9020 | шлюз к серверам OpenCode (`src/opencode/gateway.rs`) |
| OpenCode Gateway dev | :9025 | то же для dev (env `OPENCODE_GATEWAY_PORT`) |

Порт основного сервера: env `PORT` или флаг `--http-port`. Тело запроса до 1 ГБ
(загрузка инсталляторов приложения). CORS — permissive.

## Авторизация (кратко)

| Зона | Правило |
|---|---|
| `/health`, статика (`/`, `/assets/*`, `/download.html`, `/icon.png`), публичные роуты ниже | открыто |
| `/api/admin/*` | всегда `Authorization: Bearer <JWT>`; machine-токен → 401; нет секции RBAC → 403 |
| MCP-шлюз (`/api/mcp*`, `/api/mcp-aggregated/*`, `/api/mcp-skills/*`) | при `auth_required=1` — Bearer JWT или API-токен; при `0` — открыто |
| OpenCode Gateway (:9020) | JWT пользователя 1С или `X-AI1C-Token`; публичные роуты (update/bug-reports/login/bases) — без авторизации |

Любой неизвестный `/api/*` на основном сервере → 404 (`src/api/mod.rs`).

## Публичные роуты (без JWT)

| Метод | Путь | Описание | Источник |
|---|---|---|---|
| GET | `/health` | «OK» | `src/api/mod.rs` |
| GET | `/api/bases` | список включённых веб-публикаций 1С (основной сервер **и** gateway :9020) | `admin/bases_published::public_list`, `gateway::gateway_bases` |
| GET | `/api/download` | JSON последнего релиза для страницы скачивания (основной + gateway) | `updater::download_page` |
| POST | `/api/bug-reports` | приём баг-репорта из приложения (основной + gateway); title 1..200, message ≤64КБ, вложения png/jpg/webp/gif ≤10МБ, ≤5 шт | `updater::create_bug_report` |
| GET | `/download.html` | HTML страницы скачивания (`admin_dir/download.html`) | `src/main.rs` |
| GET | `/icon.png` | иконка приложения | `src/main.rs` |
| GET/HEAD | `/api/update/check` | Tauri updater: flat-JSON актуального релиза (только gateway :9020) | `updater::check` |
| GET/HEAD | `/api/update/download/{file}` | статика релиза из `data/releases/` (gateway) | `updater::download` |
| POST | `/api/update/heartbeat` | факт жизни клиента → `app_clients` (gateway) | `updater::heartbeat` |
| POST | `/api/auth/login` | вход в 1С из приложения: Basic-запрос к `{base}/hs/auth/token`, ответ — токен 1С (gateway) | `gateway::gateway_auth_login` |
| GET | `/api/auth/me` | проверка/разбор JWT пользователя 1С (gateway) | `gateway::gateway_auth_me` |

## MCP-шлюз (`src/api/mcp_http.rs`, `mcp_skills.rs`)

Зона: `auth_required` (по умолчанию включён). Имена тулзов агрегатора — `server__tool`.

| Метод | Путь | Описание |
|---|---|---|
| GET | `/api/mcp` | список включённых MCP-серверов `{servers:[{id,name}]}` |
| POST / GET | `/api/mcp/{server_id}` | один сервер: POST — Streamable HTTP JSON-RPC, GET — SSE (алиас по id или name) |
| POST / GET | `/api/mcp/{server_id}/mcp` | алиас предыдущего |
| GET | `/api/mcp/{server_id}/tools` | тулзы одного сервера (404 нет/выключен, 502 не running) |
| POST / GET | `/api/mcp-aggregated/mcp` | единая точка: все серверы; GET — SSE для legacy-клиентов |
| GET | `/api/mcp-aggregated/tools` | инвентарь всех тулзов + `errors[]` |
| POST / GET | `/api/mcp-skills/rpc` | серверные скиллы как MCP-сервер |

## Admin API — `/api/admin/*` (`src/api/admin/mod.rs`)

Все маршруты требуют JWT. Секция RBAC указана для группы; полная таблица маппинга — в RBAC.md.

### Auth / Users

| Метод | Путь | Секция |
|---|---|---|
| POST | `/auth/login` | публичный (rate-limit: >5 неудач с IP за 10 мин → 429) |
| GET | `/auth/me` | `__self` |
| POST | `/auth/password` | `__self` |
| GET | `/auth/token` | `auth-manage` |
| POST | `/auth/rotate` | `auth-manage` |
| GET / POST | `/users` | `users` |
| GET / PUT | `/users/roles` | `users` (матрица ролей, `server_settings.role_sections`) |
| PUT / DELETE | `/users/{id}` | `users` |
| POST | `/users/{id}/reset-password` | `users` |
| POST | `/users/{id}/password` | `users` |

### MCP-серверы (`mcp-servers`)

| Метод | Путь | Секция |
|---|---|---|
| GET / POST | `/mcp-servers` | `mcp-servers` |
| GET | `/mcp-servers/export` | `mcp-servers` |
| GET / PUT / DELETE | `/mcp-servers/{id}` | `mcp-servers` |
| POST | `/mcp-servers/{id}/restart` | `mcp-servers` |
| GET | `/mcp-servers/{id}/stats` | `mcp-servers` |
| GET | `/mcp-servers/{id}/tools` | `mcp-servers` |
| POST | `/mcp-servers/{id}/reindex` | `mcp-servers` |
| GET | `/mcp-servers/reindex/job/{job_id}` | `mcp-servers` (фон. переиндекс, `ReindexJob`) |
| POST | `/reindex` | `mcp-servers` (заглушка watcher) |

### Скиллы (`skills`)

| Метод | Путь | Секция |
|---|---|---|
| GET / POST | `/skills` | `skills` |
| GET / PUT / DELETE | `/skills/{id}` | `skills` |
| POST | `/skills/import` | `skills` |
| POST | `/skills/upload` | `skills` |
| GET | `/skills/export` | `skills` |

### Конфиги и клиенты

| Метод | Путь | Секция |
|---|---|---|
| GET / POST | `/config-profiles` | `configs` |
| GET / PUT / DELETE | `/config-profiles/{id}` | `configs` |
| GET / POST | `/client-versions` | `dashboard` (fallback) |
| GET / PUT / DELETE | `/client-versions/{id}` | `dashboard` (fallback) |
| GET | `/clients` | `dashboard` (fallback) |

### Базы 1С (`bases-published`, `bases1c`)

| Метод | Путь | Секция |
|---|---|---|
| GET / POST | `/bases-published` | `bases-published` |
| GET / PUT / DELETE | `/bases-published/{id}` | `bases-published` |
| GET / DELETE | `/onec-users` | `bases-published` (список/очистка) |
| POST | `/onec-users/sync` | `bases-published` |
| DELETE | `/onec-users/{id}` | `bases-published` |

### Приложение — десктоп-клиент (`app`)

| Метод | Путь | Секция |
|---|---|---|
| GET | `/app/overview` | `app` |
| GET / POST | `/app/releases` (POST — multipart загрузка) | `app` |
| GET / PUT / DELETE | `/app/releases/{id}` | `app` |
| POST | `/app/releases/{id}/publish` | `app` |
| GET / POST | `/app/clients` (POST — очистить heartbeat-реестр) | `app` |
| GET / PUT | `/app/settings` | `app` |
| GET | `/app/update-preview` | `app` |
| GET | `/app/bug-reports` | `app` |
| POST | `/app/bug-reports/clear` | `app` |
| GET / PUT / DELETE | `/app/bug-reports/{id}` | `app` |
| GET | `/app/bug-reports/{id}/files/{name}` | `app` (вложение) |

### Модельные провайдеры (`models`)

| Метод | Путь | Секция |
|---|---|---|
| GET / POST | `/model-providers` | `models` |
| GET | `/model-providers/options` | `__agent_files_any` |
| POST | `/model-providers/probe` | `models` (ad-hoc проверка) |
| GET / PUT / DELETE | `/model-providers/{id}` | `models` |
| POST | `/model-providers/{id}/probe` | `models` |

### Agent Studio — файлы агентов (`agent-files`)

Файлы лежат в `agent/` (`server_settings.agent_project_root`).

| Метод | Путь | Секция |
|---|---|---|
| GET | `/agent-files` | `__agent_files_any` (обзор) |
| GET | `/agent-files/tools` | `__agent_files_any` |
| GET | `/agent-files/mcp-options` | `__agent_files_any` |
| GET | `/agent-files/base-users` | `agent-agents` |
| POST | `/agent-files/agents` | `agent-agents` |
| PUT / DELETE | `/agent-files/agents/{name}` | `agent-agents` |
| POST | `/agent-files/skills` | `agent-skills` |
| PUT / DELETE | `/agent-files/skills/{name}` | `agent-skills` |
| POST | `/agent-files/patterns` | `agent-patterns` |
| PUT / DELETE | `/agent-files/patterns/{name}` | `agent-patterns` |
| POST | `/agent-files/patterns/{name}/toggle` | `agent-patterns` |

### Agent Studio — изменения (git-история, `agent-changes`)

| Метод | Путь | Секция |
|---|---|---|
| GET | `/agent-changes` | `agent-changes` |
| GET | `/agent-changes/distinct` | `agent-changes` |
| DELETE | `/agent-changes/purge` | `agent-changes` |
| GET | `/agent-changes/{id}/diff` | `agent-changes` |
| POST | `/agent-changes/{id}/revert` | `agent-changes` |

### Agent Backend — Python-бэкенд (`agent-backend`)

Управление docker compose бэкенда + прокси к его live-эндпоинтам.

| Метод | Путь | Секция |
|---|---|---|
| GET | `/agent-backend/status` | `agent-backend` |
| POST | `/agent-backend/up` / `stop` / `restart` | `agent-backend` |
| GET | `/agent-backend/logs` | `agent-backend` |
| GET / PUT | `/agent-backend/env` | `env` (.env бэкенда) |
| GET | `/agent-backend/live/agents` / `live/skills` / `live/tools` / `live/onec-tools` | `__agent_files_any` |
| GET / PUT | `/agent-backend/bases` | `bases1c` |
| PUT / DELETE | `/agent-backend/bases/{name}` | `bases1c` |
| GET | `/agent-backend/search-maps` | `bases1c` |
| POST | `/agent-backend/search-maps/convert` | `bases1c` |
| PUT / DELETE | `/agent-backend/search-maps/{key}` | `bases1c` |
| GET | `/agent-backend/stats/requests` / `stats/summary` / `stats/distinct` | `dashboard` |
| GET | `/agent-backend/sessions` | `agent-backend` (прокси) |
| GET | `/agent-backend/sessions/{session_id}/messages` / `rounds` / `stats` | `agent-backend` (прокси) |

### RAG — старый (Python, `agent-rag`) и новый (knowledge-rag MCP :8179)

| Метод | Путь | Секция |
|---|---|---|
| GET | `/agent-backend/rag/status` | `agent-rag` |
| GET / POST | `/agent-backend/rag/documents` | `agent-rag` |
| GET / DELETE | `/agent-backend/rag/documents/{document_id}` | `agent-rag` |
| POST | `/agent-backend/rag/search` | `agent-rag` |
| POST | `/agent-backend/rag/reingest` | `agent-rag` |
| DELETE | `/agent-backend/rag/collections/{name}` | `agent-rag` |
| GET | `/knowledge-rag/status` | `dashboard` (fallback) |
| GET / POST | `/knowledge-rag/documents` | `dashboard` (fallback) |
| GET / DELETE | `/knowledge-rag/documents/{id}` | `dashboard` (fallback) |
| POST | `/knowledge-rag/search` | `dashboard` (fallback) |
| POST | `/knowledge-rag/reingest` | `dashboard` (fallback) |

### BSL Language Server (`bsl-ls`)

| Метод | Путь | Секция |
|---|---|---|
| GET | `/bsl-ls` | `bsl-ls` (состояние) |
| POST | `/bsl-ls/config` | `bsl-ls` |
| POST | `/bsl-ls/restart` / `stop` | `bsl-ls` |
| POST | `/bsl-ls/install-java` | `bsl-ls` |
| GET | `/bsl-ls/logs` | `bsl-ls` |
| POST | `/bsl-ls/logs/clear` | `bsl-ls` |
| GET | `/bsl-ls/versions` | `bsl-ls` |
| POST | `/bsl-ls/download/{version}` | `bsl-ls` |

### Логи, статус, настройки, fs

| Метод | Путь | Секция |
|---|---|---|
| GET | `/dashboard` | `dashboard` (агрегированные числа) |
| GET | `/status` | `dashboard` |
| GET | `/logs` | `logs` (кольцевой буфер, 1000 записей + SQLite `logs`) |
| GET | `/logs/history` | `logs` |
| GET | `/logs/targets` | `logs` |
| POST | `/logs/clear` | `logs` |
| GET / PUT | `/settings` | `settings` (`server_settings`, upsert) |
| GET | `/fs/browse` | `fs` (файловый браузер) |

## OpenCode Admin — `/api/admin/opencode/*` (`src/opencode/admin.rs`, секция `opencode`)

### Серверы OpenCode

| Метод | Путь |
|---|---|
| GET / POST | `/servers` |
| GET | `/servers/next-port` (превью свободного порта) |
| GET / PUT / DELETE | `/servers/{id}` |
| POST | `/servers/{id}/up` / `stop` / `restart` |
| GET | `/servers/{id}/logs` |

### Конфиг, агенты, скиллы сервера

| Метод | Путь |
|---|---|
| GET / PUT | `/servers/{id}/config` (`opencode.jsonc`) |
| GET | `/servers/{id}/config/models` |
| GET | `/servers/{id}/mcp-options` |
| GET | `/servers/{id}/agents` |
| PUT / DELETE | `/servers/{id}/agents/{name}` |
| GET | `/servers/{id}/skills` |
| PUT / DELETE | `/servers/{id}/skills/{name}` |

### Тулзы 1С (плагин v2)

| Метод | Путь |
|---|---|
| POST | `/servers/{id}/tools/sync` (sync из 1С → index.ts) |
| GET | `/servers/{id}/tools/catalog` |
| POST | `/servers/{id}/tools/generate` |
| POST | `/servers/{id}/tools/apply` (generate + restart контейнера) |
| POST | `/servers/{id}/tools/install-deps` |
| POST | `/servers/{id}/tools/test` |
| GET | `/servers/{id}/plugin/token` |

### Сессии, доступ, прочее

| Метод | Путь |
|---|---|
| GET | `/sessions` (реестр сессий всех серверов) |
| POST | `/sessions/drop` |
| GET | `/servers/{id}/sessions` |
| GET | `/servers/{id}/sessions/{sid}/messages` |
| GET / PUT | `/ai1c/token` (токен плагина 1С) |
| GET | `/logs`, `/stats`, `/status` |
| GET | `/agent-access` |
| GET / PUT / DELETE | `/agent-access/{user_login}` |
| GET | `/onec-users` |
| POST | `/onec-users/sync` |

## OpenCode Gateway — :9020 prod / :9025 dev (`src/opencode/gateway.rs`)

Отдельный listener. Авторизация: JWT пользователя 1С или `X-AI1C-Token`, иначе 401
(кроме публичных роутов в таблице выше). CORS preflight (OPTIONS) — 204 без токена.
Лимит тела — 10 МБ.

| Маршрут | Поведение |
|---|---|
| `GET /health` | `{ok:true, gateway:"opencode"}` |
| `GET /api/bases` | публичный список баз (тот же источник, что и на :9224/:9225) |
| `POST /api/auth/login`, `GET /api/auth/me` | вход в 1С (см. «Публичные роуты») |
| `POST /onec/rpc` | RLS-мост: JWT пользователя подставляется в `{base}/hs/mcp/rpc` |
| `GET /api/fs/{server}/read`, `/list`; `POST /api/fs/{server}/write`, `/mkdir` | FS-прокси на OpenCode `/api/experimental/fs/*` (`src/opencode/fs.rs`) |
| `GET /api/update/check`, `/api/update/download/{file}`, `POST /api/update/heartbeat`, `POST /api/bug-reports`, `GET /api/download` | публичные роуты приложения, обрабатываются до проверки допуска |
| `GET /api/mcp/{server_name}/tools` | прокси к бэкенду через env `BACKEND_PORT` (default :9225) |
| **fallback (всё остальное)** | прокси REST + SSE на сервер OpenCode; маршрутизация: реестр сессий → явный сервер (`X-OpenCode-Server` / `?server=`) → база (`X-1C-Base` → `?base=` → claim JWT) → default |

## Сводка источников кода

| Область | Файл |
|---|---|
| Сборка корневых роутов, 404 для `/api/*` | `src/api/mod.rs` |
| Admin CRUD (всё `/api/admin/*` кроме opencode) | `src/api/admin/*.rs`, сборка — `admin/mod.rs:254` |
| MCP HTTP/SSE шлюз | `src/api/mcp_http.rs`, `src/api/mcp_skills.rs` |
| OpenCode admin CRUD | `src/opencode/admin.rs:3298` |
| OpenCode gateway :9020 + FS-прокси | `src/opencode/gateway.rs:1909`, `src/opencode/fs.rs:384` |
| Публичный апдейтер (check/download/heartbeat/bug-reports) | `src/updater/mod.rs` |
| Auth handlers (`/api/admin/auth/*`, bearer middleware) | `src/auth/mod.rs` |
| Статика, `/download.html`, `/icon.png`, SPA fallback | `src/main.rs:182-249` |
