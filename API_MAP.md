# API Map — ai-1c-server (подробная)

Полная карта HTTP-маршрутов сервера с параметрами запросов и ответов, собранная
из кода (актуально на 2026-12-22). Общее описание и curl-примеры — в [API.md](API.md);
роли/секции — в [RBAC.md](RBAC.md).

**Обозначения:** `*` — обязательное поле, `?` — опциональное. Тело запросов — JSON
(`Content-Type: application/json`), если не указано иное. Ответы по умолчанию — JSON;
`null`-ответ = пустое тело JSON (`null`). Ошибки валидации — 400 с текстом или
`{"error": "..."}`.

## 1. Инстансы и порты

| Инстанс | Порт | Что обслуживает |
|---|---|---|
| Dev (основной сервер) | :9225 | API + админка, БД `<repo>/data` |
| Prod (старая админка, legacy) | :9224 | API + админка, БД `adminka/data/db.sqlite` |
| Prod (новая админка) | :9010 | тот же prod-бэкенд |
| OpenCode Gateway prod | :9020 | шлюз к серверам OpenCode (`src/opencode/gateway.rs`) |
| OpenCode Gateway dev | :9025 | то же для dev (env `OPENCODE_GATEWAY_PORT`) |

Порт основного сервера: env `PORT` или флаг `--http-port`. Лимит тела запроса —
1 ГБ (инсталляторы приложения); на шлюзе OpenCode — 10 МБ. CORS — permissive
(шлюз: OPTIONS → 204 до маршрутизации).

## 2. Авторизация и доступ

| Зона | Правило |
|---|---|
| `/health`, статика (`/`, `/assets/*`, `/download.html`, `/icon.png`), публичные роуты (§3) | открыто |
| `/api/admin/*` | всегда `Authorization: Bearer <JWT>` (логин/пароль). Machine-токен → 401. Нет RBAC-секции → 403 |
| MCP-шлюз (`/api/mcp*`, `/api/mcp-aggregated/*`, `/api/mcp-skills/*`) | при `auth_required=1` (по умолчанию) — Bearer JWT или API-токен; при `0` — открыто для LAN |
| OpenCode Gateway (:9020/:9025) | JWT пользователя 1С (`Bearer`, aud=`mcp`) или `X-AI1C-Token`; публичные роуты (§3) — без авторизации |

- JWT админки: 12 ч (7 дн с `remember: true`), HS256, ключ в `server_settings`.
- Rate-limit логина: >5 неудач с одного IP за 10 мин → лок 5 мин (429).
- Режим технических работ шлюза (`server_settings.opencode_maintenance_mode=1`):
  клиентский трафик → 503 + текст из `opencode_maintenance_message`. Не блокируются:
  `/health`, `/api/bases`, публичные роуты приложения.
- Любой неизвестный `/api/*` на основном сервере → 404 (`src/api/mod.rs`).

## 3. Публичные роуты (без JWT)

### GET /health
Ответ: `200 OK`, текст `OK`. На шлюзе OpenCode — JSON `{ok: true, gateway: "opencode"}`.

### GET /api/bases  *(основной сервер + gateway)*
Список включённых веб-публикаций 1С (таблица `bases_published`, только `enabled=1`).
Ответ — плоский массив:
```json
[{ "name": "ca2_ai", "title": "CA2_ai", "url": "http://.../ca2_ai" }]
```

### GET /api/download  *(основной сервер + gateway)*
Публичный JSON последнего опубликованного релиза текущего канала — для страницы
скачивания `/download.html`.
```json
{
  "version": "1.2.3", "channel": "stable", "notes": "...",
  "pub_date": "2026-12-01T10:00:00Z",
  "releases": [
    {"platform": "windows", "arch": "x86_64", "file_name": "app.msi",
     "original_name": "...", "size": 123456, "sha256": "...",
     "url": "{base_url}/api/update/download/app.msi"}
  ]
}
```
Пустой `releases: []`, если опубликованных релизов нет.

### POST /api/bug-reports  *(основной сервер + gateway)*
Приём баг-репорта из десктоп-приложения. Тело:
```json
{
  "client_id": "uuid?",        // ≤128 символов
  "title": "строка*",          // 1..200
  "message": "текст*",         // ≤64 КБ
  "version": "?", "platform": "?", "hostname": "?", "user_name": "?",
  "attachments": ["a.png"],    // имена: ≤64, без / и \, не с точки; ext png/jpg/jpeg/webp/gif; ≤5 шт
  "files": {"a.png": "<base64>"} // каждое вложение ≤10 МБ
}
```
Ответ: `{"id": N}`. Файлы сохраняются в `data/bug_reports/{id}/`. Контекст клиента
дополняется из `app_clients` по `client_id`. Ошибки валидации → 400 (текст).

### GET /download.html, GET /icon.png
Статика из `admin_dir` (`download.html`, `icon.png`); 404 если файла нет.

### Только на gateway (:9020/:9025)

#### POST /api/auth/login — вход в 1С из приложения
Тело: `{ "base": "имя базы*", "login": "...*", "password": "...*" }`.
Шлюз делает Basic-запрос `POST {base}/hs/auth/token` (HTTP-сервис «Авторизация»);
проверку пароля и выпуск токена выполняет сама 1С. База и URL — строго из
`bases_published` (enabled, title ≠ пусто).
Ответ 200:
```json
{"access_token": "<HS256 JWT от 1С>", "token_type": "Bearer",
 "expires_in": 28800, "user": "<логин>", "base": "<имя>"}
```
Токен: `iss=1c-ai-chat, aud=mcp, sub=<логин>, exp=now+8ч, base`; работает в шлюзе,
бэкенде агента и напрямую в `{base}/hs/mcp/rpc`. Пароль не сохраняется/не логируется.
Ошибки: 400 `bad_request`; 401 `invalid_credentials`; 403 `token_not_enabled`
(в 1С не включена «Аутентификация по токену доступа»); 404 `base_not_found`;
423 `account_locked`; 429 `too_many_attempts` (5 неудач/10 мин на IP);
502 `onec_unreachable`; 503 `base_url_not_configured` / режим техработ.

#### GET /api/auth/me
С Bearer-токеном: `{user, base, exp}`. Без токена/неверный → 401 `{error: "invalid_token"}`.

#### GET /api/update/check — Tauri updater
Query: `version?` (текущая версия клиента), `platform?`, `arch?` (иначе из User-Agent),
`channel?` (дефолт из настроек, обычно `stable`).
Логика: если `app_update_enabled` выкл или обновления нет → **204 No Content**.
Иначе 200 (flat-JSON Tauri):
```json
{"version": "1.2.4", "notes": "...", "pub_date": "2026-12-20T07:29:10Z",
 "url": "{base_url}/api/update/download/<file>", "signature": "...", "required": false}
```
Semver-сравнение с `version`; берётся лучший опубликованный релиз; счётчик
`downloads` инкрементируется.

#### GET | HEAD /api/update/download/{file}
Файл релиза из `data/releases/` (env `AI1C_RELEASES_DIR`). Заголовки:
`Content-Type` по расширению, `Content-Length`, `Content-Disposition: attachment`.
HEAD — только заголовки. Счётчик загрузок по `file_name`. 404 для имён с `/`, `\`,
`..` или начинающихся с точки.

#### POST /api/update/heartbeat
Тело: `{ "client_id": "uuid*", (≤128), "version"?, "platform"?, "hostname"?, "user_name"? }`.
Upsert в `app_clients` (`last_seen_at = now`). Ответ: `{ok: true}`; 400 `invalid client_id`.

#### GET /api/mcp/{server_name}/tools
Публичный прокси тулзов одного MCP-сервера в бэкенд: `http://localhost:{BACKEND_PORT|9225}/api/mcp/{name}/tools`.
Ответ — как у основного сервера (§4), без авторизации.

## 4. MCP-шлюз (основной сервер)

Зона доступа: `auth_required` (см. §2). Имена тулзов агрегатора — `<prefix>__<tool>`,
где prefix = имя сервера, очищенное до `[a-zA-Z0-9_.-]`, ≤32 символа; полное имя
обрезается до 64.

### GET /api/mcp
Ответ: `{ "servers": [{ "id": "...", "name": "..." }] }` — включённые серверы, ORDER BY name.

### POST /api/mcp/{server_id} и POST /api/mcp/{server_id}/mcp  (алиас)
JSON-RPC 2.0, `{server_id}` = id **или** name (только enabled). Stateless: каждый
POST обрабатывается inline; сессии уже инициализированы на старте сервера.

Тело запроса: `{ "jsonrpc": "2.0", "id": <any>, "method": "...", "params": {...} }`.
- Массив (batch) → ошибка `-32600` «Batch requests not supported».
- Без `id` (notification, в т.ч. `notifications/*`) → **202 Accepted**, без тела.

Методы и ответы (`result`):

| method | params | result |
|---|---|---|
| `initialize` | `{protocolVersion, capabilities, clientInfo}` | `{protocolVersion: "2025-03-26", capabilities: {tools: {listChanged: false}}, serverInfo: {name: "ai-1c-server", version: "0.1.0"}}` (отвечается локально) |
| `ping` | — | `{}` |
| `tools/list` | — | тулзы сессии сервера: `{tools: [{name, description, inputSchema}]}`; неизвестный/выключенный сервер → ошибка `-32002` |
| `tools/call` | `{name*, arguments?}` | результат вызова (content и т.д.); `-32002` сервер не running, `-32603` ошибка вызова, `-32602` invalid params |
| `resources/list` | — | `{resources: []}` |
| `resources/templates/list` | — | `{resourceTemplates: []}` |
| `prompts/list` | — | `{prompts: []}` |
| прочее | — | ошибка `-32601` «Method not found» |

Ответы дополнительно рассылается SSE-подписчикам (legacy-клиентам).

### GET /api/mcp/{server_id} и GET .../mcp  (алиас) — SSE
Legacy SSE-транспорт. Первый event `endpoint`, data =
`http://<host>/api/mcp/<key>?sessionId=<uuid>` — куда клиент слать POST. Далее
event `message` с JSON-RPC ответами; keep-alive `ping` каждые 15 с.

### GET /api/mcp/{server_id}/tools
Инвентарь тулзов одного сервера (REST, для скриптов).
Ответ: `{ "id": "...", "name": "...", "tools": [{name, description, inputSchema}] }`.
`inputSchema` очищается от ключей с `$` (читается формой 1С через ПрочитатьJSON).
Ошибки: 404 `{error: "MCP server '...' not found"}` (нет/выключен);
502 `{error}` (не running).

### POST /api/mcp-aggregated/mcp и GET (SSE)
Единая точка входа: все включённые серверы. Отличия от per-server:
- `tools/list` — мёрж тулзов всех enabled-серверов; имя = `<prefix>__<tool>`
  (truncate 64), description с префиксом `[server] `. Мёртвая сессия
  автоматически поднимается из конфига БД (self-heal `restart_if_dead`).
- `tools/call` — `params.name` обязан быть в формате `server__tool`: разбивается
  по `__`; неизвестный префикс → `-32602`. Имя переписывается в реальное имя тулза.
- SSE: endpoint = `/api/mcp-aggregated/mcp?sessionId=...`.

### GET /api/mcp-aggregated/tools
REST-инвентарь всех тулзов:
```json
{
  "tools": [{"server": "...", "server_id": "...", "name": "...",
             "full_name": "server__tool", "description": "...", "inputSchema": {...}}],
  "errors": [{"server": "...", "server_id": "...", "error": "..."}]
}
```

### POST | GET /api/mcp-skills/rpc
Серверные скиллы (таблица `skills`) как отдельный MCP-сервер. `tools/list` отдаёт
фиксированный набор тулзов:

| Тулз | Параметры | Назначение |
|---|---|---|
| `list_server_skills` | — | список всех скилов |
| `get_skill` | `id*` | полное содержимое скила |
| `search_skills` | `query*` | поиск скилов |
| `check_skill_updates` | `skills?: [{id, updated_at}]` | проверка обновлений |
| `export_skills` | — | ZIP всех скилов (base64) |

GET — SSE-вариант того же эндпоинта.

## 5. Admin API — `/api/admin/*`

Везде нужен JWT (§2). Ниже для каждой группы указана RBAC-секция.
Схема строки описывается один раз и используется в ответах CRUD.

### 5.1 Auth / Users (`src/auth/mod.rs`, `src/api/admin/users.rs`)

**UserRow**: `{id, username, role, sections: JSON|null, enabled, created_at, updated_at}`
(без хеша пароля; `sections` — per-user переопределение `{секция: bool}`).

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| POST `/auth/login` *(публичный)* | `{username*, password*, remember?=false}` | 200 `{token, username, role, sections[]}` | 401 `{error:"invalid username or password"}` (без Enumeration); 429 `{error:"too many attempts, retry in Ns"}` |
| GET `/auth/me` | — | `{username, role, sections[], system: bool}` (перечитывается из БД; disabled → 401) | 401 |
| POST `/auth/password` | `{old_password*, new_password*}` (6..128) | `{ok: true}` | 400 `{error:"new password must be 6..128 chars"}`; 401 `{error:"invalid old password"}` |
| GET `/auth/token` | — | `{token: string\|null, auth_required: bool}` — токен только для admin/`auth-manage` | 403 если `auth_required` и не admin |
| POST `/auth/rotate` | — | `{token}` — новый machine-токен, старый умирает сразу | 403 (только admin) |
| GET `/users` | — | `[UserRow]`; админы скрыты от не-админов | — |
| POST `/users` | `{username* (3..32: a-z 0-9 _ . -), password* (6..128), role* (admin\|operator\|viewer\|prompter)}` | `{id, username, role}` | 400 валидация; 409 `{error:"username already exists"}`; выдача роли `admin` — только админом (403) |
| GET `/users/roles` | — | `{roles: {operator: [секции], viewer: [...], prompter: [...]}}` — матрица дефолтов (переопределения поверх hardcoded) | — |
| PUT `/users/roles` | та же структура `{roles: {role: [секции]}}` | `{ok: true}` | 403 не-админ; 400 `role ... is not configurable`, неизвестная секция |
| PUT `/users/{id}` | `{role?, enabled?, sections?}` — `sections`: объект `{секция: bool}` или `null` = сброс к дефолтам роли | `{ok: true}` | 400: своя роль/disable self, свои sections (кроме admin), неизвестная секция, «last enabled admin»; 403 не-админ; 404 цель-админ для не-админа |
| DELETE `/users/{id}` | — | `{ok: true}` | 400 «cannot delete yourself»; только админ |
| POST `/users/{id}/reset-password` | — | `{username, password}` (сгенерированный) | админы скрыты от не-админов |
| POST `/users/{id}/password` | `{password*}` (6..128) | `{ok: true, username}` | 400 `{error:"password must be 6..128 chars"}` |

### 5.2 MCP-серверы (`src/api/admin/mcp_servers.rs`, секция `mcp-servers`)

**McpServerRow**: `{id, name, description?, server_type, transport, command?, args?, env?, url?, enabled, config?, created_at, updated_at}`.
Транспорты: `stdio` — subprocess (JSON-RPC через stdin/stdout); `http`/`sse` —
входящий Streamable HTTP-клиент к удалённому серверу. Для http/sse поле `env` —
HTTP-заголовки, `url` — адрес сервера.

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/mcp-servers` | — | `[McpServerRow]` | — |
| POST `/mcp-servers` | `{id?, name*, description?, server_type*, transport?, command?, args? (JSON-массив строкой), env? (JSON-объект строкой), url?, enabled?, config?}` | `McpServerRow`; hot-reload сессии без ребута сервера | 400 невалидный JSON в `args`/`env` |
| GET `/mcp-servers/export` | query: `format=opencode\|opencode-legacy\|claude\|cursor`, `base?`, `token?`, `notoken?` (токен подставляется автоматически) | конфиг для импорта в клиент | — |
| GET/PUT/DELETE `/mcp-servers/{id}` | `{server_id}` = id или name; PUT частичный: `{name?, description?, server_type?, transport?, command?, args?, env?, url?, enabled?, config?}` | GET/PUT → `McpServerRow`; DELETE → `null` | 404 |
| POST `/mcp-servers/{id}/restart` | — | `{id, running}` (hot-reload) | 404 |
| GET `/mcp-servers/{id}/tools` | — | живой `tools/list`: `{id, tools[]}` | 404 нет; 502 не running |
| GET `/mcp-servers/{id}/stats` | — | вывод тулзы `stats` (индекс поисковиков) | 404/502 |
| POST `/mcp-servers/{id}/reindex` | — | `{job_id}` — полный реиндекс фоном | 404 |
| GET `/mcp-servers/reindex/job/{job_id}` | — | `ReindexJob`: `{job_id, server_id, server_name, state: "running"\|"done"\|"error", progress: 0..100, message, roots[], neighbors[], deleted[], error?, started_at, finished_at?}` | 404 |

### 5.3 Скиллы серверные (`src/api/admin/skills.rs`, секция `skills`)

**SkillRow**: `{id, name, description?, instruction?, server_id?, tool_name, tool_schema, category?, version?, enabled, metadata?, created_at, updated_at}`.
При create/update синхронизируется файл `data/skills/<tool_name>/SKILL.md`
(frontmatter + instruction); DELETE удаляет каталог с диска.

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/skills` | — | `[SkillRow]` ORDER BY name | — |
| POST `/skills` | `{id?, name*, description?, instruction?, server_id?, tool_name*, tool_schema*, category?, version?, enabled?=true, metadata?}` | `SkillRow` | 400/500 |
| GET/PUT/DELETE `/skills/{id}` | PUT частичный: все поля кроме `id` опциональны | GET/PUT → `SkillRow`; DELETE → `null` | 404 |
| POST `/skills/import` | `{dir*}` — каталог с SKILL.md | `{imported: n, skipped: n, errors: [строки]}` | 500 «Directory not found» |
| POST `/skills/upload` | `{files*: [{path*, content*}]}` (берутся только `.md` или пути с `/`) | тот же `ImportResult` | 500 |
| GET `/skills/export` | — | ZIP-архив (`application/zip`, `skills.zip`), записи под `.opencode/skills/...` | 500 «ZIP error: ...» |

### 5.4 Профили конфигов (`src/api/admin/configs.rs`, секция `configs`)

**ConfigProfileRow**: `{id, name, path, active, parent_id?, last_indexed?, created_at, updated_at}`.
Любое изменение триггерит `resync_search_servers` — авто-строки MCP-серверов `search-*`.
Иерархия: главный профиль (`parent_id = NULL`) + расширения (один уровень, без вложенности).

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/config-profiles` | — | `[ConfigProfileRow]` ORDER BY name | — |
| POST `/config-profiles` | `{id?, name*, path*, active?=false, parent_id?}` | `ConfigProfileRow` | 400: `parent_id` = свой id; родитель не существует или сам.extension |
| GET/PUT/DELETE `/config-profiles/{id}` | PUT частичный: `{name?, path?, active?, parent_id?}` — `parent_id`: отсутствует = оставить, `null` = открепить в главный, значение = привязать | GET/PUT → row; DELETE → `null` | 400: профиль с расширениями не может стать расширением; 404 |

### 5.5 Версии и клиенты десктопа (`client_versions.rs`, `clients.rs`, секция `dashboard` — fallback)

**ClientVersionRow**: `{id, version, platform, url, checksum, changelog?, required, created_at}`.

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| GET `/client-versions` | — | `[ClientVersionRow]` ORDER BY version DESC |
| POST `/client-versions` | `{id?, version*, platform*, url*, checksum*, changelog?, required?=false}` | `ClientVersionRow` |
| GET/PUT/DELETE `/client-versions/{id}` | PUT частичный (все поля опциональны) | row / `null`; 404 |
| GET `/clients` | — | legacy-реестр клиентов: `[{id, name?, version?, last_seen?, config_override?}]` ORDER BY last_seen DESC |

### 5.6 Базы 1С — публикации (`bases_published.rs`, секция `bases-published`)

**BaseRow**: `{id, name, title, url, enabled, created_at, updated_at}`.
Реестр веб-публикаций; **не связан** с мапой `bases.conf`/search-мапой (секция `bases1c`).

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/bases-published` | — | `[BaseRow]` | — |
| POST `/bases-published` | `{name*, title?, url* (http(s)://), enabled?}` | `BaseRow` | 400: пустое имя, кривой URL, дубликат имени |
| GET/PUT/DELETE `/bases-published/{id}` | PUT частичный; при изменении обновляется `updated_at` | row / `null`; 404 | — |

Пользователи 1С (таблица `onec_users`, отдельный префикс чтобы не конфликтовать с `/{id}`):

| Маршрут | Ответ | Ошибки |
|---|---|---|
| GET `/onec-users` | `[{id, username, source_base, created_at, updated_at}]` ORDER BY LOWER(username) | — |
| POST `/onec-users/sync` | обход всех enabled-баз, вызов `get_users` через `{base}/hs/mcp/rpc` (Basic из `.env` агента: `MCP_ONEC_USERNAME/PASSWORD`); INSERT OR IGNORE по LOWER(username) → `{ok: true, bases_processed: n, new_users_added: n, errors: [строки]}` | 400 нет креденшелов в `.env` |
| DELETE `/onec-users/{id}` | `{ok: true, id}` | 404 |
| DELETE `/onec-users` | удалить всех → `{ok: true, deleted: n}` | — |

### 5.7 Приложение — десктоп-клиент (`app.rs`, `bug_reports.rs`, секция `app`)

**ReleaseRow**: `{id, version, platform, arch, channel, file_name, original_name, signature?, sha256?, size, notes?, required, published, downloads, created_by, created_at}`.
Файлы релизов — `data/releases/` (env `AI1C_RELEASES_DIR`).

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/app/overview` | — | `{releases: [ReleaseRow], clients: [...], settings: {...}}` одной сводкой | — |
| GET `/app/releases` | — | `[ReleaseRow]` | — |
| POST `/app/releases` | **multipart**: `file` (инсталлятор), `sig` или `meta.signature`, `meta` — JSON `{version*, platform*, arch*, channel?, notes?, required?, published?}` | созданный `ReleaseRow` | 400/413 |
| GET/PUT/DELETE `/app/releases/{id}` | PUT меняет `notes/required/published/signature`; DELETE удаляет запись и файл | row / `null`; 404 | — |
| POST `/app/releases/{id}/publish` | `{published: bool}` | `{ok: true, ...}`; черновик (`published=false`) не отдаётся в `/api/update/check` | 404 |
| GET `/app/clients` | — | heartbeat-клиенты `[{client_id, version?, platform?, hostname?, user_name?, last_seen_at}]` | — |
| POST `/app/clients` | — | очистить реестр → `{ok: true}` | — |
| GET `/app/settings` | — | `{enabled, base_url, channel, require_signature, pubkey}` (ключи `server_settings`: `app_update_*`) | — |
| PUT `/app/settings` | тот же объект | сохранённые настройки | 400 |
| GET `/app/update-preview` | query: `version?, platform?, arch?, channel?` | `{status: 200\|204, body?}` — как ответит клиенту `/api/update/check` | — |

Баг-репорты (приём — публичный `POST /api/bug-reports`, §3):

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/app/bug-reports` | query: `status?` (`new\|in_progress\|resolved\|closed\|wontfix`), `search?` (LIKE по title/message/client_id/user_name), `limit?` (≤1000, дефолт 200) | `{reports: [...], counts: {<status>: n}}` | — |
| GET `/app/bug-reports/{id}` | — | `{report, client: heartbeat\|null}` | 404 |
| PUT `/app/bug-reports/{id}` | `{status*}` | обновлённый репорт | 400 неизвестный статус; 404 |
| DELETE `/app/bug-reports/{id}` | — | удалить запись + каталог вложений `data/bug_reports/{id}/` → `{ok: true}` | 404 |
| POST `/app/bug-reports/clear` | — | удалить все → `{ok: true, deleted: n}` | — |
| GET `/app/bug-reports/{id}/files/{name}` | — | файл вложения (только имена из `attachments` репорта; png/jpg/webp/gif) | 400/404 |

### 5.8 Провайдеры моделей (`model_providers.rs`, секция `models`)

**ProviderRow**: `{id, name, base_url, api_key_set: bool, models: [string], enabled, is_default, created_at, updated_at}` —
ключ **никогда** не возвращается (только флаг `api_key_set`).

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/model-providers` | — | `[ProviderRow]` | — |
| POST `/model-providers` | `{name*, base_url* (http...), api_key?, models ([массив] или строка "a, b"), enabled?, is_default?}` | `ProviderRow` | 400 валидация |
| GET `/model-providers/options` | — | `{providers: [{name, default_model, models, is_default}]}` — пикер модели для агентов (секция `__agent_files_any`) | — |
| POST `/model-providers/probe` | `{base_url*, api_key?}` — опрос несохранённой формы | `{ok, models: [...], error?}` — `GET {base_url}/models` | — |
| GET/PUT/DELETE `/model-providers/{id}` | PUT: пустой `api_key` = оставить существующий | row / `null`; 404 | — |
| POST `/model-providers/{id}/probe` | — | `{ok, models[], error?}` со stored-ключом | 404 |

### 5.9 Agent Studio — файлы агентов (`agent_files.rs`)

Корень проекта — `server_settings(agent_project_root)` (дефолт `~/project/ai-1c-server/agent`):
`backend/agents/<name>/AGENT.md`, `backend/skills/<name>/SKILL.md`, `backend/patterns/<name>.md`.
Каждая запись коммитится в git и пишется в аудит `agent_changes` (§5.10).
Имя: `^[a-z0-9-]+$`, ≤64 символа. Бэкенд перечитывает файлы на каждый запрос.

| Маршрут | Секция | Тело / параметры | Ответ |
|---|---|---|---|
| GET `/agent-files` | `__agent_files_any` | — | `{root, root_exists, agents[], skills[], patterns[]}` — фильтруется по подсекциям пользователя |
| GET `/agent-files/tools` | `__agent_files_any` | — | `[string]` — известные тулзы для подсказок редактора |
| GET `/agent-files/mcp-options` | `__agent_files_any` | — | `{servers: [{name, running}]}` — включённые MCP для мультиселекта (без команд/URL) |
| GET `/agent-files/base-users` | `agent-agents` | query `base?` — имя базы | `{base, cached: bool, users[]}` — уникальные пользователи 1С через её тулзу `get_users` (Basic из `.env`). Резолв: имя из `bases.conf` → `ONEC_BASES` из `.env` → прямой URL; кэш 5 мин. 400 при ошибке базы/`.env` |
| POST `/agent-files/agents` | `agent-agents` | `{name*, title?, description?, tools[]?, skills[]?, mcp[]?, restricted?, bases[]?, users[]?, model?, provider?, body*}` | созданный агент; канонический порядок frontmatter: name, title, description, tools, skills, mcp, restricted, bases, users, model, provider |
| PUT/DELETE `/agent-files/agents/{name}` | `agent-agents` | то же тело (PUT) | изменение/удаление; переименование = перемещение папки |
| POST `/agent-files/skills` | `agent-skills` | `{name*, description?, tools[]?, body*}` | созданный скилл |
| PUT/DELETE `/agent-files/skills/{name}` | `agent-skills` | то же тело (PUT) | — |
| POST `/agent-files/patterns` | `agent-patterns` | `{name*, description?, body*}` | созданный паттерн |
| PUT/DELETE `/agent-files/patterns/{name}` | `agent-patterns` | то же тело (PUT) | — |
| POST `/agent-files/patterns/{name}/toggle` | `agent-patterns` | — | обновлённый `PatternItem` (`enabled:` во frontmatter) |

Доступность агентов: агент виден, если `restricted != true` И (bases пусто ИЛИ база
сессии ∈ bases) И (users пусто ИЛИ onec_id ∈ users). Клиентская форма обязана
передавать `base_name` и JWT (`sub` = onec_id), иначе ограниченные агенты скрыты.

### 5.10 История правок агентов (`agent_audit.rs`, секция `agent-changes`)

**ChangeRow**: `{id, timestamp, user_id, username, entity_type: "agent"|"skill"|"pattern", entity_name, action: "create"|"update"|"delete"|"revert", git_commit_hash, diff_summary}`.
Команды git с таймаутом 30 с; упавший коммит не ломает API (warning в лог).

| Маршрут | Тело / параметры | Ответ | Ошибки |
|---|---|---|---|
| GET `/agent-changes` | query: `user_id?`, `entity_type?`, `entity_name?` (LIKE), `action?`, `from?`/`to?` (ISO), `limit?` (≤200, дефолт 50), `offset?` | `{items: [ChangeRow], total}` — сортировка timestamp DESC, id DESC | — |
| GET `/agent-changes/distinct` | — | `{users: [...], entities: [[type, name], ...]}` — значения для фильтров UI | — |
| GET `/agent-changes/{id}/diff` | — | `{commit, diff}` — unified diff коммита | 404 |
| POST `/agent-changes/{id}/revert` | — | `git revert` → новый коммит + новая строка аудита (`action: revert`) → `{ok, commit}`. Откат удаления восстанавливает объект, откат создания — удаляет | 404/500 |
| DELETE `/agent-changes/purge` | query `days?` (1..365, дефолт 30) | удалить строки старше N дней → `{ok, deleted: n}` | 400 |

### 5.11 Agent Backend — Python-бэкенд (`agent_backend.rs`)

Управление docker compose бэкенда агента + прокси к его live-эндпоинтам.
Бэкенд: dev `:8001`, prod `:8000`; общий секрет `JWT_SECRET` (пробрасывается в live-запросы).

| Маршрут | Секция | Тело / параметры | Ответ |
|---|---|---|---|
| GET `/agent-backend/status` | `agent-backend` | — | `{services[], profiles[], backend_url, project_root, ...}` |
| POST `/agent-backend/up` \| `stop` \| `restart` | `agent-backend` | `{services[]?, profiles[]?}` — allowlist сервисов `postgres, backend, tei, mcp-proxy`, профили `rag, onec` | результат compose-команды; 400 при чужом имени |
| GET `/agent-backend/logs` | `agent-backend` | query: `service?`, `tail?` (1..2000, дефолт 200), `timestamps?`, `grep?` (регистронезависимая подстрока) | compose-логи |
| GET `/agent-backend/env` | `env` | — | `[EnvEntry]`: `{key, value: string\|null (секреты массируются `***`), masked: bool, present: bool}` — `.env` по allowlist (32 ключа) |
| PUT `/agent-backend/env` | `env` | запись `.env` | сохранённые записи |
| GET `/agent-backend/live/agents` \| `live/skills?agent=` \| `live/tools?base_url=` | `__agent_files_any` | — | `{reachable: true, data}` или `{reachable: false, error}` — живое состояние бэкенда |
| GET `/agent-backend/live/onec-tools` | `__agent_files_any` | — | проба публикации 1С из `MCP_ONEC_URL` (JSON-RPC `tools/list`, Basic из `.env`) → `{ok, url, tools_count}` или `{ok: false, error}`. 405/401/403 = «online» (`tools_count: null`, `note: "online"`) |
| GET `/agent-backend/bases` | `bases1c` | — | `{source: "bases.conf"\|"env", bases: [{name, url}]}` — активная мапа ONEC_BASES |
| PUT `/agent-backend/bases` | `bases1c` | `{name* (латиница/цифры/_), url* (http(s)://)}` — добавить/обновить | hot-reload бэкенда ≤2 с, рестарт не нужен |
| PUT `/agent-backend/bases/{old_name}` | `bases1c` | `{name*, url*}` — переименовать/обновить (ищет по old_name, иначе по name) | — |
| DELETE `/agent-backend/bases/{name}` | `bases1c` | — | убрать из мапы; 400 если нет такой |
| GET `/agent-backend/search-maps` | `bases1c` | — | search-мапа (сопоставление баз) |
| PUT/DELETE `/agent-backend/search-maps/{key}` | `bases1c` | запись/удаление записи мапы | 400/404 |
| POST `/agent-backend/search-maps/convert` | `bases1c` | конвертация мапы | — |
| GET `/agent-backend/stats/requests` \| `stats/summary` \| `stats/distinct` | `dashboard` | query пробрасываются как есть (`user_id`, `base_name`, `agent`, `skill`, `status`, `from`, `to`, `limit`, `offset`) | прокси к бэкенду `/stats/*`: `{ok, data}` или `{ok: false, error}` |
| GET `/agent-backend/sessions` | `agent-backend` | query пробрасываются | прокси к сессиям бэкенда |
| GET `/agent-backend/sessions/{session_id}/messages` \| `rounds` \| `stats` | `agent-backend` | — | прокси к сообщениям/раундам/статистике сессии |

Старый RAG (Python-бэкенд, секция `agent-rag`):

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| GET `/agent-backend/rag/status` | — | провайдер эмбеддингов, размерность, число документов/чанков, коллекции, пороги |
| GET `/agent-backend/rag/documents` | query `q?`, `collection?`, `limit?`, `offset?` | список документов с числом чанков |
| GET `/agent-backend/rag/documents/{id}` | — | документ с чанками (`chunks[].is_header` — служебный заголовок) |
| POST `/agent-backend/rag/documents` | `{title*, content*, collection?, access_profile?, agent_name?, filename?}` | чистка, нарезка, эмбеддинг → созданный документ |
| DELETE `/agent-backend/rag/documents/{id}` | — | удалить документ с чанками |
| POST `/agent-backend/rag/search` | `{query*, top_k?, min_score?}` | пробный поиск — ровно то, что увидит агент (та же выдача и порог) |
| POST `/agent-backend/rag/reingest` | `{collection?, replace?, profile?, agent?, limit?}` | переинжест из подпапки `KB_DIR/<collection>`; 400 если нет подпапки → счётчики `{documents, chunks, removed, skipped, errors}` |
| DELETE `/agent-backend/rag/collections/{name}` | — | удалить коллекцию целиком (документы и чанки) |

### 5.12 Knowledge RAG — новый сервер (:8179) (`knowledge_rag.rs`)

Независимый RAG MCP-сервер (Docker, streamable-http `localhost:8179/mcp`),
LlamaCpp embeddings (Qwen3-Embedding-4B, 2560dim). Прокси к MCP tools.
Документы монтируются из `~/.config/ai-1c-server/kb` в `/app/documents`
(read-only — `add_document` падает с OSError; использовать для чтения/поиска).
Индекс: ChromaDB + BM25 (FTS5); при смене модели эмбеддингов нужен `full_rebuild`.

| Маршрут | Тело / параметры | MCP tool | Ответ |
|---|---|---|---|
| GET `/knowledge-rag/status` | — | `get_index_stats` | документы, чанки, размерность эмбеддингов |
| GET `/knowledge-rag/documents` | query `q?`, `limit?`, `offset?` | `list_documents` | список с пагинацией |
| POST `/knowledge-rag/documents` | `{title*, content*, filename?}` | `add_document` | созданный документ |
| GET `/knowledge-rag/documents/{filepath}` | id = путь относительно `/app/documents` | `get_document` | детали документа |
| DELETE `/knowledge-rag/documents/{filepath}` | — | `remove_document` | удалить из индекса |
| POST `/knowledge-rag/search` | `{query*, top_k?, min_score?}` (`top_k` → MCP `max_results`) | `search_knowledge` | `{query, min_score, found, fragments: [{title, text, score, source}], error}` |
| POST `/knowledge-rag/reingest` | `{force?, full_rebuild?}` — smart reindex / nuclear rebuild (после смены модели) | `reindex_documents` + `get_reindex_status` | **ждёт завершения** (опрос до 10 мин): `{ok, status, documents, chunks, files, removed, updated, skipped, errors, error}` |

### 5.13 BSL Language Server (`bsl_ls.rs`, секция `bsl-ls`)

**BslLsState**: `{status: "running"|"stopped"|"error", pid?: u32, error?: string, config: {java_path, jar_path, port, enabled, data_dir}}`.

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| GET `/bsl-ls` | — | `BslLsState` |
| POST `/bsl-ls/config` | `{config?: {java_path*, jar_path*, port*, enabled*, data_dir*}}` | `BslLsState`; при `enabled=true` → restart, иначе stop |
| POST `/bsl-ls/restart` \| `/bsl-ls/stop` | — | `BslLsState` |
| POST `/bsl-ls/install-java` | — | установка Java в `data_dir`: `{ok: true, version, java_path}` или `{ok: false, error}`; обновляет конфиг |
| GET `/bsl-ls/logs` | — | `[string]` — строки логов LS |
| POST `/bsl-ls/logs/clear` | — | `null` |
| GET `/bsl-ls/versions` | — | `{java?: string, bsl_ls_current?: string, bsl_ls_latest?: {version, jar_url, ...}}` |
| POST `/bsl-ls/download/{version}` | версия в пути игнорируется — качается latest с JAR | `{ok: true, version, path}` или `{error: "..."}`; обновляет `jar_path` в конфиге |

### 5.14 Логи, статус, дашборд, настройки, fs (`admin/mod.rs`, `fs.rs`)

| Маршрут | Секция | Тело / параметры | Ответ |
|---|---|---|---|
| GET `/status` | `dashboard` | — | `[{id, name, status: "running"\|"stopped"}]` для enabled-серверов; self-heal: мёртвая сессия перезапускается из конфига |
| GET `/dashboard` | `dashboard` | — | `{servers: n, skills: n, configs: n, clients: n, mcp: [{id, name, status}], bsl: BslLsState, agent_backend: {...}}` |
| GET `/settings` | `settings` | — | `[{key, value: string\|null}]` — все `server_settings`; `api_token`/`api_token_hash` → `null` |
| PUT `/settings` | `settings` | `{key*, value*}` (upsert) | `{key, value}`; 400 «invalid key» для пустого ключа и `api_token*` |
| GET `/logs` | `logs` | query: `level?` (ERROR/WARN/INFO/DEBUG/TRACE), `limit?` (дефолт 300), `search?`, `target?` (префикс таргета) | `[{ts, level, target, msg}]` — кольцевой буфер (1000 записей в RAM + SQLite) |
| GET `/logs/history` | `logs` | то же + `offset?` (дефолт limit=1000) | история из SQLite (таблица `logs`, миграция 020) |
| GET `/logs/targets` | `logs` | — | `{targets: [...]}` — distinct `ai_1c_server::*` таргеты |
| POST `/logs/clear` | `logs` | — | `{ok: true}` |
| GET `/fs/browse` | `fs` | query: `path?` (дефолт `$HOME`; относительный → от `/`), `show_hidden?=true` | `{path, parent?: string, entries: [{name, path, is_dir, size?: u64}]}` — каталоги первыми, затем по имени (без учёта регистра); read-only; 500 «Cannot list '...'» при ошибке чтения |
| POST `/reindex` | `mcp-servers` | — | текст `"Reindex triggered (stub)"` (заглушка watcher) |

## 6. OpenCode Admin — `/api/admin/opencode/*` (`src/opencode/admin.rs`)

Секция RBAC `opencode`. Серверы OpenCode живут в `/home/test/project/1C-opencode`
(docker compose, порты 4040–4043); конфиги — в `1C-opencode/config/<name>/`
(регистр важен), монтируются в контейнер как `/root/.config/opencode`.

### Серверы

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| GET `/servers` | — | список серверов (`opencode_servers`) |
| POST `/servers` | `{name*, title?, config_dir*, url*, username?, password?, bases[]?, compose_service?, compose_profile?, onec_user?, onec_password?, enabled?, is_default?}` | созданный сервер |
| GET `/servers/next-port` | — | превью свободного порта для нового сервера |
| GET/PUT/DELETE `/servers/{id}` | id или name; PUT частичный (пустой `password`/`onec_password` = оставить) | сервер / удаление |
| POST `/servers/{id}/up` \| `stop` \| `restart` | — | `docker compose <action> <compose_service>` в `project_root` |
| GET `/servers/{id}/logs` | query `tail?` | compose-логи |

### Конфиг, агенты, скиллы сервера

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| GET/PUT `/servers/{id}/config` | PUT — тело `opencode.jsonc` (JSONC, валидация при записи) | GET: нормализованный pretty-print JSON (комментарии и нестандартный ключ `models[]` отбрасываются); читается из `config_dir` сервера |
| GET `/servers/{id}/config/models` | — | модели из секции `providers` (`<провайдер>/<модель>`), текущий default model (строка `model`) и `providers_status` — live-статусы провайдеров (доступность + context limit); файл не модифицирует |
| GET `/servers/{id}/mcp-options` | — | опции MCP для конфиг-редактора |
| GET `/servers/{id}/agents` | — | плоские агенты `config/<server>/agents/*.md` (frontmatter + body) |
| PUT/DELETE `/servers/{id}/agents/{name}` | тело агента (frontmatter+body); поддержка ключа `permissions` (встроенные действия: shell, edit, read, glob, grep, patch, write, webfetch, websearch, skill, subagent, question, external_directory, browser, generate_image, execute) | создать/изменить / удалить |
| GET `/servers/{id}/skills` | — | скилы `config/<server>/skills/*.md` |
| PUT/DELETE `/servers/{id}/skills/{name}` | тело скила | — |

### Тулзы 1С (плагин v2, `plugins/1c-tools/`)

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| POST `/servers/{id}/tools/sync` | — | 1С → `plugins/1c-tools/catalog.json` (Basic из `onec_user/onec_password`, база = первая из `bases`) → `{ok, count, path, token}` |
| GET `/servers/{id}/tools/catalog` | — | текущий каталог тулзов |
| POST `/servers/{id}/tools/generate` | — | `catalog.json` → `index.ts` (плагин v2, каталог вшит литералом) + `package.json` (`@opencode/plugin: 2.1.4`) → `{ok, count, dir}` |
| POST `/servers/{id}/tools/apply` | — | **одна кнопка**: sync → generate → `docker compose restart` (только если каталог изменился; без compose-сервиса — пропуск) → `{ok, synced, generated, changed, restarted, dir}` |
| POST `/servers/{id}/tools/install-deps` | — | `npm install @opencode/plugin` в конфиг-каталоге (один раз при первом развёртывании) |
| POST `/servers/{id}/tools/test` | `{tool*, arguments*}` | прямой вызов 1С (не через плагин) — проверка до генерации |
| GET `/servers/{id}/plugin/token` | — | токен плагина `X-OpenCode-Token` (HMAC от `JWT_SECRET` + name) |

### Сессии, доступ, прочее

| Маршрут | Тело / параметры | Ответ |
|---|---|---|
| GET `/sessions` | — | реестр сессий шлюза: `{session_id, server, user, base, has_jwt, expires_at}` |
| POST `/sessions/drop` | `{session_id*}` | убрать из реестра (после рестарта шлюза JWT теряется) |
| GET `/servers/{id}/sessions` | — | сессии конкретного сервера |
| GET `/servers/{id}/sessions/{sid}/messages` | — | сообщения сессии |
| GET/PUT `/ai1c/token` | PUT `{token*}` (пустая строка = выключить) | GET: `{token_set: bool}` — значение не раскрывается |
| GET `/logs` | query `limit?` (дефолт 300) | логи обращений к шлюзу из LogBuffer (target `ai_1c_server::opencode::gateway`; 401/ошибки — WARN, успехи — INFO; IP не логируется) |
| GET `/stats`, GET `/status` | — | статистика / `{project_root, gateway_url, port, servers[]}` (на каждом сервере `healthy`, `plugin_generated`, `deps_installed`) |
| GET `/agent-access` | — | per-user ограничения агентов: `{records: [{user_login, agents[], updated_at}]}` |
| GET `/agent-access/{user_login}` | — | `{user_login, agents[]\|null, updated_at}`; `agents: null` = все разрешены (нет записи) |
| PUT `/agent-access/{user_login}` | `{agents*: [{server_id*, agent*}]}` — пары сервер+агент; пустой массив = запретить всех | установить доступ |
| DELETE `/agent-access/{user_login}` | — | удалить запись (восстановить полный доступ) |
| GET `/onec-users` | — | пользователи 1С из таблицы `onec_users`: `{users: [{id, username, source_base}]}` |
| POST `/onec-users/sync` | — | синхронизация из всех включённых баз (`bases_published`) через `get_users`; креденшелы из `.env` агента → `{ok, synced, bases[]}` |

## 7. OpenCode Gateway — :9020 prod / :9025 dev (`src/opencode/gateway.rs`, `fs.rs`)

Отдельный listener к серверам OpenCode (по одному на базу 1С).
Авторизация (§2): JWT пользователя 1С (`Bearer` или `?onec_token=`) или
`X-AI1C-Token` (constant-time сверка с `server_settings.ai1c_ai_token`; пусто =
выключено); иначе 401. Публичные роуты (§3) обрабатываются до проверки допуска.

### Маршрутизация к серверу OpenCode (fallback-прокси REST + SSE)

Порядок выбора целевого сервера:
1. **Реестр сессий** — запрос к `/api/session/{id}/...` всегда идёт туда, где сессия создана.
2. **Явный сервер** — заголовок `X-OpenCode-Server` или query `?server=` (имя или id); промаш → 404 со списком известных, без fallback.
3. **База** — заголовок `X-1C-Base` → query `?base=` → claim `base` из JWT (совпадение имени сервера или базы в его `bases`) → сервер по умолчанию (`is_default=true`). Неизвестная база → 404 со списком настроенных.

Служебные параметры `base`, `server`, `onec_token` не форвардятся в OpenCode.

### Ключевые эндпоинты шлюза

| Маршрут | Тело / параметры | Ответ / поведение |
|---|---|---|
| GET `/health` | — | `{ok: true, gateway: "opencode"}` — без авторизации и без раскрытия серверов/сессий |
| GET `/api/bases` | — | как на основном сервере (§3) |
| POST `/onec/rpc` | тело плагина 1c-tools: `{session_id*, base?, params: {name*, arguments?}}` + заголовок `X-OpenCode-Token` | **RLS-мост**: шлюз подставляет JWT пользователя из реестра сессий → `Authorization: Bearer <JWT>` на `{base}/hs/mcp/rpc`. Запрос в 1С идёт под пользователем из формы (per-user RLS). Требует JWT (анонимный AI-1C тулзы 1С не вызывает) |
| POST `/api/session` | тело создания сессии OpenCode; для ограниченного пользователя поле `agent*` обязательно | создаёт сессию на целевом сервере; шлюз кладёт в реестр `sessionID → {base, sub, JWT, exp}` (id из `data.id`). Без JWT → 401 `missing_jwt`; 403 `agent_required` (не указан agent) / `agent_forbidden` (агент не разрешён) |
| POST `/api/session/{id}/prompt`, `/wait`, `/message` | — | прокси + обновление реестра сессий |
| GET `/api/agent` | query-фильтры сервера (`visible_agents`) | агрегированный список агентов всех включённых и ответивших серверов: `{data: [{...агент, server, server_title, server_id}]}`. Штатные build/plan, hidden и subagent срезаются; дубликаты имён на разных серверах сохраняются; недоступные серверы пропускаются (warn). Ни один не ответил → 502; ответили но агентов нет → 409. `X-OpenCode-Server`/`?server=` сужает до одного сервера. Per-user ограничения фильтруют выдачу |
| GET `/api/event` | SSE | поток событий — открывается на нужном сервере (заголовки маршрутизации) |

### FS-эндпоинты шлюза (`src/opencode/fs.rs`)

Обёртка над экспериментальным FS-API OpenCode. `{server}` = имя или id сервера
(промаш → 404 `{error, known_servers[]}`, без fallback). Относительные `path`
относятся к базовому каталогу проекта (берётся из `GET {server}/api/location`,
поле `directory`). Авторизация — как у gateway_any; в режиме техработ → 503.

| Маршрут | Параметры | Поведение |
|---|---|---|
| GET `/api/fs/{server}/read?path=` | `path*` (обязателен) | прокси на OpenCode `/api/experimental/fs/read`; ответ апстрима как есть |
| POST `/api/fs/{server}/write?path=` | `path*`; тело = содержимое файла ≤10 МБ | прокси на `/api/experimental/fs/write` с `Content-Type: application/octet-stream` (единственный поддерживаемый апстримом) |
| GET `/api/fs/{server}/list?path=` | `path?` (дефолт — базовый каталог) | прокси на OpenCode `/api/fs/list` |
| POST `/api/fs/{server}/mkdir?path=` | `path*` | создать пустой каталог: запись файла `.keep` через fs/write (родители создаются автоматически); тело сливается |

Ошибки: 400 «нет имени сервера в пути» / «нет параметра path»;
401 `{error: "доступ только для формы 1С / AI-1C (<причина>)"}`;
404 сервер не найден + `known_servers`; 413 тело слишком велико;
502 ошибка получения `/api/location`.

### Публичные роуты приложения на шлюзе

`GET /api/update/check`, `GET|HEAD /api/update/download/{file}`,
`POST /api/update/heartbeat`, `POST /api/bug-reports`, `GET /api/download` —
обрабатываются в `gateway_any` **до** проверки допуска (подробности §3).

## 8. Коды ошибок

| Код | Когда |
|---|---|
| 400 | валидация (имя, роль, JSON в `args`/`env`, секции, self-правки, последний admin, URL базы) |
| 401 | нет/невалиден Bearer; на админке legacy machine-токен тоже 401; gateway — нет маркера JWT/X-AI1C-Token |
| 403 | нет RBAC-секции; viewer/prompter пишет не то; admin-only эндпоинт (`DELETE /users/{id}`, `PUT /users/roles`, rotate); gateway — агент запрещён/не указан |
| 404 | нет объекта; отключённый/неизвестный MCP; админ-цель для не-админа; неизвестная база/сервер шлюза; любой неизвестный `/api/*` |
| 409 | дубликат username; gateway: сервера ответили, но агентов нет |
| 413 | тело запроса больше лимита (шлюз 10 МБ) |
| 423 | учётка 1С заблокирована (gateway login) |
| 429 | лок логина (5+ неудач с IP за 10 мин) |
| 502 | MCP-сервер не running (tools/stats); gateway: бэкенд/апстрим недоступен |
| 503 | режим технических работ шлюза; база без настроенного URL |

## 9. Сводка источников кода

| Область | Файл |
|---|---|
| Сборка корневых роутов, 404 для `/api/*` | `src/api/mod.rs:52` |
| Admin CRUD (всё `/api/admin/*` кроме opencode) | `src/api/admin/*.rs`, сборка — `src/api/admin/mod.rs:254` |
| MCP HTTP/SSE шлюз + инвентарь тулзов | `src/api/mcp_http.rs` |
| Скиллы как MCP | `src/api/mcp_skills.rs` |
| OpenCode admin CRUD | `src/opencode/admin.rs:3298` |
| OpenCode gateway :9020 + маршрутизация | `src/opencode/gateway.rs:1909` |
| FS-прокси шлюза | `src/opencode/fs.rs:384` |
| Публичный апдейтер (check/download/heartbeat/bug-reports) | `src/updater/mod.rs` |
| Auth handlers, bearer middleware, RBAC | `src/auth/mod.rs` |
| Статика, `/download.html`, `/icon.png`, SPA fallback | `src/main.rs:182-249` |
