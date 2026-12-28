# AI 1C Server — API

**Prod (новая админка):** `http://<host>:9010`  
**Prod (старая админка, legacy):** `http://<host>:9224`  
**Dev:** `http://<host>:9225`

Все ответы — JSON, кроме статики админки.

Полный список роутов собирается в `src/api/admin/mod.rs` (`/api/admin/*`)
и `src/api/mod.rs` (корень + MCP-шлюз).

## Авторизация

| Зона | Правило |
|---|---|
| `GET /health`, статика админки (`/`, `/assets/*`) | открыто |
| `GET /api/bases` (публичный список баз публикаций) | открыто — см. «Базы 1С (публикации)» |
| `GET /api/api-map` (карта API: markdown, `?format=json` — JSON) | открыто — см. [API_MAP.md](API_MAP.md) |
| `GET /api/docs` (Scalar API Reference), `/api/openapi.json`, `/api/openapi.yaml` | открыто — OpenAPI 3.1 документация |
| `/api/admin/*` | **всегда** `Authorization: Bearer <JWT>` (логин/пароль). Machine-токен здесь не принимается → 401 |
| MCP-шлюз (`/api/mcp*`, `/api/mcp-aggregated/*`, `/api/mcp-skills/*`) | при `auth_required=1` (по умолчанию) нужен `Bearer <JWT или API-токен>`; при `auth_required=0` — открыто для LAN |

- `auth_required` переключает **только** MCP-шлюз (карточка «API Access» на Dashboard). Админка требует логин всегда.
- Любой неизвестный `/api/*` → 404 (`api_404` в `src/api/mod.rs`).

### OpenAPI документация (`GET /api/docs`, `/api/openapi.json`, `/api/openapi.yaml`)

Публичные эндпоинты (без JWT) — полная OpenAPI 3.1 спецификация с интерактивной
документацией Scalar API Reference. Все артефакты вшиты в бинарник (`include_str!`/`include_bytes!`).

| Вариант | Формат | Описание |
|---|---|---|
| `GET /api/docs` | `text/html` | Интерактивная страница Scalar API Reference (Try it out, Authorize) |
| `GET /api/openapi.json` | `application/json` | Спецификация OpenAPI 3.1 (JSON) — для импорта в Postman/Swagger Editor |
| `GET /api/openapi.yaml` | `application/yaml` | Спецификация OpenAPI 3.1 (YAML) — канонический файл `docs/openapi.yaml` |

```bash
# Открыть Scalar API Reference в браузере:
open http://localhost:9224/api/docs

# Скачать спецификацию:
curl -s http://localhost:9224/api/openapi.json | python3 -m json.tool
curl -s http://localhost:9224/api/openapi.yaml > openapi.yaml
```

**Генерация:** спецификация генерируется из `api-map.json` + инвентаря кода
скриптами `scripts/docs/generate_openapi.py` и `scripts/docs/generate_markdown.py`.
Канонический файл — `docs/openapi.yaml`; `openapi.json` и `API_MAP.md` — артефакты.

### Карта API (`GET /api/api-map`)

Публичный эндпоинт (без JWT) — полная карта всех маршрутов сервера с параметрами,
примерами запросов и ответов. Встроен в бинарник на этапе компиляции
(`include_str!`), файл на диске не нужен. **Обратная совместимость** со старым
форматом; теперь отдаёт OpenAPI JSON при `?format=json`.

| Вариант | Формат | Описание |
|---|---|---|
| `GET /api/api-map` | `text/markdown` | Человекочитаемая карта (тот же текст, что в [API_MAP.md](API_MAP.md)) |
| `GET /api/api-map?format=json` | `application/json` | OpenAPI 3.1 спецификация (алиас на `/api/openapi.json`) |

```bash
# Открыть в браузере или скачать:
curl -s http://localhost:9224/api/api-map          # markdown
curl -s http://localhost:9224/api/api-map?format=json | python3 -m json.tool
```

### Роли и секции

Полное описание — в [RBAC.md](RBAC.md): роли, матрица «роль → секции»,
переопределения (матрица + per-user), псевдо-секции, маппинг путей.

Кратко: 4 роли (`admin` full, `operator`, `viewer` read-only, `prompter` —
viewer + правка agent/skill/pattern-файлов); 23 секции; дефолты ролей
переопределяются админом через `GET/PUT /api/admin/users/roles`
(`server_settings.role_sections`, ключи только `operator|viewer|prompter`);
per-user `sections` — только вычитание внутри роли; нет секции → 403;
>5 неудачных логинов с IP за 10 мин → 429 на 5 мин.

```bash
# Prod (новая админка, :9010)
JWT=$(curl -s -X POST http://localhost:9010/api/admin/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"...","remember":true}' | python3 -c "import json,sys; print(json.load(sys.stdin)['token'])")
H="Authorization: Bearer $JWT"   # далее -H "$H"

# Prod (старая админка, :9224) — заменить 9010 на 9224 в URL выше
```

## MCP-шлюз (для машинных клиентов)

| Метод | Путь | Описание |
|---|---|---|
| POST | `/api/mcp-aggregated/mcp` | JSON-RPC единой точкой: `initialize`, `tools/list`, `tools/call`; имена тулзов `server__tool` |
| GET | `/api/mcp-aggregated/mcp` | тот же endpoint через SSE (legacy-клиенты) |
| POST/GET | `/api/mcp/{id\|name}` | один сервер: POST — Streamable HTTP, GET — SSE |
| POST/GET | `/api/mcp/{id\|name}/mcp` | алиас (назад совместим) |
| GET/POST | `/api/mcp-skills/rpc` | серверные скиллы как MCP |

```bash
# Prod (новая админка, :9010)
curl -s -X POST http://localhost:9010/api/mcp-aggregated/mcp -H "$H" \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'

# Prod (старая админка, :9224) — заменить 9010 на 9224
```

### Инвентарь MCP для скриптов (REST, зона шлюза — API-токен или открыто, если токен-аутентификация выключена)

| Метод | Путь | Описание |
|---|---|---|
| GET | `/api/mcp` | список включённых MCP-серверов: `{servers: [{id, name}]}` |
| GET | `/api/mcp-aggregated/tools` | все тулзы всех включённых серверов: `{tools: [{server, server_id, name, full_name, description, inputSchema}], errors: [...]}` (`full_name` — имя для вызова через агрегатор: `server__tool`) |
| GET | `/api/mcp/{id\|name}/tools` | тулзы одного сервера: `{id, name, tools[]}` (404 нет/выключен, 502 не running) |

```bash
T="Authorization: Bearer <API-токен>"
# Prod (новая админка, :9010)
curl -s http://localhost:9010/api/mcp-aggregated/tools -H "$T" | python3 -c \
  "import json,sys; [print(t['full_name']) for t in json.load(sys.stdin)['tools']]"
# вызвать найденный тул через агрегатор:
curl -s -X POST http://localhost:9010/api/mcp-aggregated/mcp -H "$T" \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"1c_jvv__list_infobases","arguments":{}}}'

# Prod (старая админка, :9224) — заменить 9010 на 9224
```

## Admin API (`/api/admin`, везде нужен JWT)

### Auth / Users

| Метод | Путь | Тело / ответ |
|---|---|---|
| POST | `/auth/login` | `{username, password, remember?}` → `{token, username, role, sections}` (публичный, rate-limit) |
| GET | `/auth/me` | `{username, role, sections, system?}` |
| POST | `/auth/password` | `{old_password, new_password}` (свой пароль, секция `__self`) |
| GET | `/auth/token` | `{token, auth_required}` (секция `auth-manage`) |
| POST | `/auth/rotate` | → `{token}`, старый умирает сразу (подтверждать в UI) |
| GET/POST | `/users` | список / создать `{username, password, role}`. Админы скрыты от не-админов (404). Роль `admin` — только админ. Роли: `admin/operator/viewer/prompter` |
| GET/PUT | `/users/roles` | матрица дефолтных секций `{roles: {operator, viewer, prompter}}`; PUT — **только админ** (403), пишет `server_settings.role_sections` |
| PUT/DELETE | `/users/{id}` | `{role?, enabled?, sections?}`; DELETE — **только админ** |
| POST | `/users/{id}/reset-password` | → `{username, password}` (сгенерированный; админы скрыты от не-админов) |
| POST | `/users/{id}/password` | `{password}` (задать вручную) |

Ограничения саморедактирования (`src/api/admin/users.rs`):

- свою роль / `enabled=false` — 400 «cannot change own role or disable self»;
- свои `sections` — 400 «cannot change own rights», **кроме** admin-ов;
- `DELETE` себя — 400 «cannot delete yourself»;
- нельзя отключить/понизить **последнего** включённого admin — 400;
- не-админ: цель-админ → 404, выдача роли `admin` → 403;
- `sections: null` — сброс к дефолтам роли.

### MCP-серверы

| Метод | Путь | Описание |
|---|---|---|
| GET/POST | `/mcp-servers` | список / создать (`name`, `server_type`, `transport`: `stdio\|http\|sse`, `command`, `args` JSON-массив, `env` JSON-объект — для http это HTTP-заголовки, `url` для http/sse, `enabled`) |
| GET/PUT/DELETE | `/mcp-servers/{id}` | CRUD (id или name); hot-reload сессии без ребута |
| POST | `/mcp-servers/{id}/restart` | hot-reload → `{id, running}` |
| GET | `/mcp-servers/{id}/tools` | живой `tools/list` → `{id, tools[]}` (404 нет, 502 не running) |
| GET | `/mcp-servers/{id}/stats` | вывод тулзы `stats` (индекс поисковиков) |
| POST | `/mcp-servers/{id}/reindex` | полный реиндекс фоном → `{job_id}` |
| GET | `/mcp-servers/reindex/job/{job_id}` | прогресс `{state: running\|done\|error, progress, message, ...}` |
| GET | `/mcp-servers/export` | `?format=opencode\|opencode-legacy\|claude\|cursor&base=&token=&notoken=` (токен подставляется автоматически) |

Транспорты: `stdio` — свой subprocess (JSON-RPC через stdin/stdout),
`http`/`sse` — входящий Streamable HTTP-клиент к удалённому серверу
(`src/mcp/http_session.rs`).

### Прочее

| Метод | Путь | Описание |
|---|---|---|
| GET | `/status` | `[{id, name, status}]` — running/stopped |
| GET | `/dashboard` | сводка (секция `dashboard`, видна всем): `{servers, skills, configs, clients, mcp[], bsl}` |
| GET/PUT | `/settings` | все настройки / `{key, value}` (`auth_required`, `api_token`, `agent_project_root`, `role_sections`, `search_binary`, ...) |
| GET | `/logs?level=&limit=&search=&target=` | кольцевой буфер (1000 записей); `target` — префикс таргета (`ai_1c_server::mcp` покрывает `::session`) |
| GET | `/logs/history?level=&limit=&search=&target=&offset=` | история логов из SQLite (пагинация через `offset`, дефолт limit=1000) |
| GET | `/logs/targets` | distinct `ai_1c_server::*` таргеты |
| POST | `/logs/clear` | очистить |
| GET | `/fs/browse?path=&show_hidden=` | read-only файловый браузер (выбор бинарников/путей), секция `fs` |
| CRUD | `/skills`, `/skills/{id}` + `/skills/import`, `/skills/upload`, `/skills/export` | серверные скиллы (отдельные от агентских) |
| CRUD | `/config-profiles`, `/config-profiles/{id}` | профили конфигов 1С (+ автосинк `search-*` строк) |
| GET/POST | `/app/releases` | список / **multipart-загрузка релиза** (`file` + `sig` (или `meta.signature`) + `meta` JSON: `version, platform, arch, channel, notes?, required?, published?`) |
| GET/PUT/DELETE | `/app/releases/{id}` | CRUD; PUT меняет `notes/required/published/signature`; DELETE удаляет и файл |
| POST | `/app/releases/{id}/publish` | `{published: bool}` — publish/unpublish (черновик не отдаётся в check) |
| GET/POST | `/app/clients` | клиенты (heartbeat) / очистить список |
| GET/PUT | `/app/settings` | настройки обновления: `{enabled, base_url, channel, require_signature, pubkey}` |
| GET | `/app/update-preview?version=&platform=&arch=&channel=` | как ответит клиенту `/api/update/check` (`{status: 200\|204, body?}`) |
| GET | `/app/overview` | `{releases[], clients[], settings}` одной сводкой |
| GET | `/app/bug-reports?status=&search=&limit=` | баг-репорты из приложения: `{reports[], counts{status: n}}`; фильтры — `status` (`new\|in_progress\|resolved\|closed\|wontfix`), `search` (LIKE по title/message/client_id/user_name), `limit` (≤1000, дефолт 200) |
| GET | `/app/bug-reports/{id}` | репорт + последний heartbeat клиента: `{report, client\|null}` |
| PUT | `/app/bug-reports/{id}` | `{status}` — смена статуса (400 при неизвестном) |
| DELETE | `/app/bug-reports/{id}` | удалить запись + файлы вложений `data/bug_reports/{id}/` |
| POST | `/app/bug-reports/clear` | удалить **все** репорты + каталоги вложений: `{"ok": true, "deleted": n}` (кнопка «Очистить все» на вкладке) |
| GET | `/app/bug-reports/{id}/files/{name}` | файл вложения (только имена из `attachments` репорта; png/jpg/webp/gif) |
| POST | `/reindex` | заглушка (`"Reindex triggered (stub)"`) |

### Базы 1С (публикации)

Отдельный реестр веб-публикаций баз — **не связан** с мапой `backend/bases.conf`
и search-мапой (раздел «Базы 1С», секция `bases1c`). Таблица `bases_published`
(миграция `016_bases_published.sql`), страница админки «Базы 1С (публикации)».

| Метод | Путь | Описание |
|---|---|---|
| GET | `/bases-published` | все записи: `[{id, name, title, url, enabled, created_at, updated_at}]` |
| POST | `/bases-published` | создать `{name, title?, url, enabled?}`; 400 — пустое имя, URL не `http(s)://`, дубликат имени |
| GET/PUT/DELETE | `/bases-published/{id}` | по id; PUT — частичный (не переданные поля сохраняются), при изменении обновляется `updated_at` |

**Публичный список** (`GET /api/bases`, без JWT) — отдаёт **только включённые**
записи, плоский массив: `[{"name": ..., "title": ..., "url": ...}]`. Доступен
и на основном сервере (:9224/:9225), и на шлюзе OpenCode (:9020/:9025) —
одинаковый источник (`bases_published`). До этого на шлюзе путь отдавал старый
список из полей `bases` серверов OpenCode (`{bases: [...]}`) — заменено.

Вход в 1С из приложения (`POST /api/auth/login` на шлюзе) использует этот
реестр как единственный источник: база должна быть включена с непустым title,
URL базы — поле `url` этой же записи (мапа `bases.conf` для входа не нужна).
Проверку логина/пароля выполняет сама 1С (Basic-запрос `POST {base}/hs/auth/token`,
HTTP-сервис «Авторизация»).

### Приложение: публичное API обновления (шлюз :9020, без JWT)

Роуты живут **только на шлюзе OpenCode** (`OPENCODE_GATEWAY_PORT`, prod :9020 /
dev :9025); основной сервер :9224 их не отдаёт. Файлы — `data/releases/`
(переопределяется env `AI1C_RELEASES_DIR`).

| Метод | Путь | Описание |
|---|---|---|
| GET | `/api/update/check?version=&platform=&arch=&channel=` | Tauri updater (dynamic server): 200 + flat `{version, notes, pub_date, url, signature, required}` или **204 No Content**. `platform`/`arch` — явными или из User-Agent; semver-сравнение с `version`; берётся лучший опубликованный релиз (канал по умолчанию из настроек) |
| GET/HEAD | `/api/update/download/{file}` | файл релиза (`Content-Disposition: attachment`, счётчик загрузок) |
| POST | `/api/update/heartbeat` | `{client_id, version?, platform?, hostname?, user_name?}` — upsert в `app_clients` |
| POST | `/api/bug-reports` | баг-репорт из приложения (без JWT, как heartbeat): `{client_id?, title (1..200), message (≤64КБ), version?, platform?, hostname?, user_name?, attachments[] (имена), files{} (имя → base64)}`. Вложения png/jpg/webp/gif ≤10 МБ, не более 5; контекст клиента дополняется из `app_clients` по `client_id`. Ответ `{"id": N}`; файлы — `data/bug_reports/{id}/`. Маршрут продублирован на основном сервере (:9224/:9225) |
| GET | `/api/download` | **Публичный JSON для страницы скачивания** (без JWT). Последний опубликованный релиз текущего канала: `{version, channel, notes, pub_date, releases: [{platform, arch, file_name, original_name, size, sha256, url}]}`. `url` — полный путь к файлу (`{base_url}/api/update/download/{file}`). Пустой `releases: []`, если опубликованных релизов нет. Маршрут на основном сервере (:9224/:9225) и на шлюзе (:9020/:9025) |

**Страница скачивания** — `GET /download.html` (публичный HTML, без JWT). Самодостаточная страница в тёмной теме админки: ходит на `/api/download`, показывает последний релиз (версия, дата, заметки) и карточки по платформам с кнопкой «Скачать», размером и sha256. Файл — `admin-ui/public/download.html` (попадает в `dist` при сборке). Иконка приложения — `GET /icon.png` (`admin-ui/public/icon.png`, отдаётся как `image/png`; используется как логотип страницы и favicon). Ссылка для раздачи: `http://<host>:9224/download.html` (prod) / `:9225` (dev).

Настройки в `server_settings`: `app_update_enabled` (по умолчанию выкл),
`app_update_base_url` (дефолт = URL шлюза), `app_update_channel` (stable),
`app_update_require_signature`, `app_update_pubkey`.

### Провайдеры моделей

CRUD: `GET/POST /model-providers`, `GET/PUT/DELETE /model-providers/{id}` — `{name, base_url (http...), api_key?, models[] | "a, b", enabled?, is_default?}`. Секция `models` (operator/prompter/viewer включены). Ключ никогда не возвращается (`api_key_set: bool`; пустой ключ в PUT = оставить).

- `POST /model-providers/{id}/probe` → `{ok, models[], error?}` — `GET {base_url}/models` со stored-ключом.
- `POST /model-providers/probe` `{base_url, api_key?}` — тот же опрос для несохранённой формы (живой мультивыбор моделей, debounce 800 мс в UI).
- `GET /model-providers/options` → `{providers: [{name, default_model, models, is_default}]}` для пикера модели/провайдера у агента. Секция `__agent_files_any` — виден любой файловой подсекцией.

### BSL Language Server

`GET /bsl-ls` (статус: config/pid/status), `POST /bsl-ls/config|/restart|/stop|/install-java`, `GET /bsl-ls/logs`, `POST /bsl-ls/logs/clear`, `GET /bsl-ls/versions`, `POST /bsl-ls/download/{version}`.

### AI Agent Studio (проект `agent/` в этом монорепо)

Корень проекта — `server_settings(agent_project_root)` (по умолчанию
`$HOME/project/ai-1c-server/agent`), файлы: `backend/agents/<name>/AGENT.md`,
`backend/skills/<name>/SKILL.md`, `backend/patterns/<name>.md`.
История правок коммитится в монорепо (корень git ищется выше `agent/`).

| Метод | Путь | Описание |
|---|---|---|
| GET | `/agent-files` | overview: `{root, root_exists, agents[], skills[], patterns[]}` — фильтруется по подсекциям |
| GET | `/agent-files/tools` | статический список известных тулзов (строки), для подсказок в редакторе |
| GET | `/agent-files/mcp-options` | `{servers: [{name, running}]}` включённых MCP для мультиселекта редактора (без команд/URL, секция `__agent_files_any`) |
| GET | `/agent-files/base-users?base=` | уникальные пользователи 1С базы через её тулзу `get_users` (Basic из `MCP_ONEC_USERNAME/PASSWORD` .env). Ответ `{base, cached, users[]}`. Резолв: имя из `bases.conf` → `ONEC_BASES` из .env → прямой URL. Кэш 5 мин (по имени и по URL). Ошибка базы/`.env` → 400 |
| POST | `/agent-files/agents\|skills\|patterns` | создать (имя `^[a-z0-9-]+$`, max 64) |
| PUT/DELETE | `/agent-files/agents/{name}`, `.../skills/{name}`, `.../patterns/{name}` | изменить / удалить (переименование = перемещение папки) |
| POST | `/agent-files/patterns/{name}/toggle` | включить/выключить паттерн (`enabled:` во frontmatter), возвращает обновлённый `PatternItem` |

- Подсекции: `agent-agents`, `agent-skills`, `agent-patterns`.
- Тела: агент `{name, title, description, tools[], skills[], mcp[], restricted?, bases[], users[], model?, provider?, body}`; скилл `{name, description, tools[], body}`; паттерн `{name, description, body}`.
- Канонический порядок frontmatter агента: `name, title, description, tools, skills, mcp, restricted, bases, users, model, provider`. `mcp` — список (`mcp: [a, b]`), совместим с `Agent.mcp_servers` бэкенда; `provider` бэкендом игнорируется.
- Бэкенд перечитывает файлы на каждый запрос — рестарт не нужен. Live-видимость проверяется через `/agent-backend/live/*`.

### Доступность агентов (bases / users / restricted)

Frontmatter `AGENT.md` поддерживает три опциональных поля:

| Поле | Тип | Семантика |
|---|---|---|
| `restricted` | bool | `true` — агент недоступен **никому** (переопределяет bases/users). В файле пишется только если `true`. |
| `bases` | string[] | Имена баз из мапы ONEC_BASES. Пусто/отсутствует = все базы. Сравнение — без учёта регистра. |
| `users` | string[] | onec_id пользователей 1С. Пусто/отсутствует = все пользователи. Сравнение — как есть. |

Агент виден, если: `restricted == false` **И** (bases пуст ИЛИ база сессии ∈ bases) **И** (users пуст ИЛИ onec_id ∈ users).

#### Клиентский контракт (форма 1С)

Форма 1С **обязана** передавать оба параметра, иначе ограниченные агенты будут скрыты:

**`GET /agents`** (дропдаун):
```http
GET /agents?base_name=<имя из мапы ONEC_BASES> HTTP/1.1
Authorization: Bearer <JWT HS256, sub = onec_id>
```
- `base_name` — имя базы (не URL), в нижнем регистре. Берётся из текущей сессии 1С.
- JWT — общий секрет (`YnSdgu3G...`), payload `{"sub": "<onec_id>", "exp": <unix_ts>}`.

**`POST /chat`**:
```json
{
  "message": "...",
  "user_id": "<onec_id>",
  "base_name": "<имя из мапы ONEC_BASES>",
  "agent": "<имя>"
}
```
- `Authorization: Bearer <JWT>` — тот же токен.
- `base_name` — **обязателен**, если агент ограничен по базам. Без него `visible_for(None, ...)` → агент с непустым `bases` невидим.

**Поведение без параметров (безопасный дефолт):**
- Без JWT → видны только агенты без ограничений (`restricted=false`, `bases=[]`, `users=[]`).
- Без `base_name` → видны только агенты с пустым `bases`.
- Явный выбор невидимого агента в `/chat` → **403** «агент X недоступен для этой базы/пользователя».
- Залипший в сессии невидимый агент → fallback на дефолт (без 403).

#### Логирование

Бэкенд логирует входящие `base_name` и наличие JWT на debug-уровне:
- `GET /agents`: `list_agents base_name=<...> jwt=<yes|no> visible=<n>`
- `POST /chat`: `chat base_name=<...> user_id=<...> agent=<...> jwt=<yes|no>`

Это позволяет диагностировать проблемы с доступностью по журналу без изменения кода.

### История правок Agent Studio (`/agent-changes`)

Каждая create/update/delete через `/agent-files/*` коммитится в git проекта агента
(корень ищется выше `agent/`, так что в монорепо это коммит в
`ai-1c-server`) и пишется в таблицу `agent_changes`. Секция `agent-changes`.
Команды git с таймаутом 30 с; упавший коммит не ломает API — файл уже на диске,
а строка аудита просто не появляется (warning в лог).

| Метод | Путь | Описание |
|---|---|---|
| GET | `/agent-changes` | постраничная история `{items[], total}`. Фильтры: `user_id`, `entity_type` (`agent\|skill\|pattern`), `entity_name` (LIKE), `action` (`create\|update\|delete\|revert`), `from`, `to` (ISO), `limit` (≤200, дефолт 50), `offset`. Сортировка `timestamp DESC, id DESC` |
| GET | `/agent-changes/distinct` | `{users[], entities: [[type, name], ...]}` — значения для фильтров UI |
| GET | `/agent-changes/{id}/diff` | `{commit, diff}` — unified diff коммита (только изменённые строки) |
| POST | `/agent-changes/{id}/revert` | `git revert` выбранного коммита → **новый** коммит + новая строка аудита с `action: revert` → `{ok, commit}`. Откат удаления восстанавливает объект, откат создания — удаляет |
| DELETE | `/agent-changes/purge?days=` | удалить строки старше N дней (1–365, дефолт 30) → `{ok, deleted}` |

Запись аудита: `{id, timestamp, user_id, username, entity_type, entity_name, action, git_commit_hash, diff_summary}`.

### Agent Backend (docker compose)

| Метод | Путь | Описание |
|---|---|---|
| GET | `/agent-backend/status` | `{services[], profiles[], backend_url, project_root, ...}` (секция `agent-backend`) |
| POST | `/agent-backend/up` | `{services[]?, profiles[]?}` — сервисы из allowlist `postgres, backend, tei, mcp-proxy`, профили `rag, onec`; прочее → 400 |
| POST | `/agent-backend/stop`, `/agent-backend/restart` | те же тела |
| GET | `/agent-backend/logs?service=&tail=&timestamps=&grep=` | compose-логи; `tail` 1–2000 (дефолт 200), `grep` — регистронезависимый фильтр подстроки |
| GET/PUT | `/agent-backend/env` | `.env` по allowlist (32 ключа), секреты массируются на чтении; запись — секция `env` |
| GET | `/agent-backend/live/agents\|skills[?agent=]\|tools[?base_url=]` | живое состояние бэкенда: `{reachable, data}` / `{reachable, error}`; секция `__agent_files_any`. JWT админки пробрасывается в бэкенд (единый `JWT_SECRET`) — без него защищённые бэкенд-эндпоинты отдают 401 |
| GET | `/agent-backend/live/onec-tools` | проба публикации 1С из `MCP_ONEC_URL`: JSON-RPC `tools/list` напрямую, Basic из `.env` → `{ok, url, tools_count}` либо `{ok: false, error}`. `405/401/403` считаются «online» (`tools_count: null`, `note: "online"`) — Streamable HTTP требует handshake; красная только при connection-level ошибке |
| GET | `/agent-backend/bases` | `{source: "bases.conf"\|"env", bases: [{name, url}]}` — активная мапа `ONEC_BASES` (секция `env`) |
| PUT | `/agent-backend/bases` | `{name, url}` — добавить/обновить базу; `name` — латиница/цифры/`_`, `url` — `http(s)://…`. Hot-reload бэкенда ≤2 с, рестарт не нужен |
| PUT | `/agent-backend/bases/{old_name}` | `{name, url}` — переименовать/обновить (ищет по `old_name`, иначе по `name`) |
| DELETE | `/agent-backend/bases/{name}` | убрать базу из мапы; нет такой → 400 |
| GET | `/agent-backend/stats/requests\|summary\|distinct` | прокси к бэкенду `/stats/*` → `{ok, data}` / `{ok: false, error}`; секция `dashboard`. Query пробрасываются как есть (фильтры `user_id`, `base_name`, `agent`, `skill`, `status`, `from`, `to`, `limit`, `offset`) |
| GET | `/agent-backend/rag/status` | состояние базы знаний: провайдер эмбеддингов, размерность, число документов/чанков, коллекции, пороги; секция `agent-backend` |
| GET | `/agent-backend/rag/documents?q=&collection=&limit=&offset=` | список документов корпуса с числом чанков; `q` — поиск по названию, `collection` — по коллекции |
| GET | `/agent-backend/rag/documents/{id}` | документ с чанками (предпросмотр того, что уходит в вектор); `chunks[].is_header` — служебный чанк-заголовок |
| POST | `/agent-backend/rag/documents` | загрузить документ: `{title, content, collection?, access_profile?, agent_name?, filename?}` → чистка, нарезка, эмбеддинг |
| DELETE | `/agent-backend/rag/documents/{id}` | удалить документ с чанками |
| POST | `/agent-backend/rag/search` | пробный поиск `{query, top_k?, min_score?}` — ровно то, что увидит агент (та же выдача и тот же порог отсечения) |
| POST | `/agent-backend/rag/reingest` | переинжест коллекции `{collection?, replace?, profile?, agent?, limit?}` из подпапки `KB_DIR/<collection>`; нет подпапки — 400 (в корень корпуса не переходим: залился бы весь корпус). Ответ — счётчики (`documents`, `chunks`, `removed`, `skipped`, `errors`) |
| DELETE | `/agent-backend/rag/collections/{name}` | удалить коллекцию целиком (документы и чанки) |

### Knowledge RAG (новый сервер :8179)

Независимый RAG MCP сервер (knowledge-rag Docker контейнер) с LlamaCpp embeddings.
Заменяет старый Python RAG бэкенд. Эндпоинты проксируют к MCP tools через streamable-http.

| Метод | Путь | Описание | MCP tool |
|---|---|---|---|
| GET | `/api/admin/knowledge-rag/status` | статус индекса: документы, чанки, размерность эмбеддингов | `get_index_stats` |
| GET | `/api/admin/knowledge-rag/documents?q=&limit=&offset=` | список документов с пагинацией | `list_documents` |
| POST | `/api/admin/knowledge-rag/documents` | загрузить документ `{title, content, filename?}` | `add_document` |
| GET | `/api/admin/knowledge-rag/documents/{filepath}` | детали документа (id = путь относительно `/app/documents`) | `get_document` |
| DELETE | `/api/admin/knowledge-rag/documents/{filepath}` | удалить документ из индекса | `remove_document` |
| POST | `/api/admin/knowledge-rag/search` | поиск `{query, top_k?, min_score?}` → `{found, fragments[], error?}` | `search_knowledge` |
| POST | `/api/admin/knowledge-rag/reingest` | переинжест `{force?, full_rebuild?}` — **ждёт завершения** (опрос до 10 мин), возвращает финальные счётчики | `reindex_documents` + `get_reindex_status` |

**Формат ответа search:**
```json
{
  "query": "...",
  "min_score": 0.3,
  "found": true,
  "fragments": [
    {"title": "file.md", "text": "...", "score": 1.0, "source": "/app/documents/..."}
  ],
  "error": null
}
```

**Формат ответа reingest (после завершения):**
```json
{
  "ok": true,
  "status": "started",
  "documents": 309,
  "chunks": 8253,
  "files": 309,
  "removed": 0,
  "updated": 0,
  "skipped": 0,
  "errors": 0,
  "error": null
}
```

**Маппинг параметров (важно — имена отличаются от MCP tools):**

| REST параметр | MCP параметр | Примечание |
|---|---|---|
| `top_k` | `max_results` | FastMCP игнорирует неизвестные, но лучше явно маппить |
| `filepath` (в URL) | `filepath` | knowledge-rag идентифицирует документы путём, не id |
| `force` | `force` | smart reindex (пере-эмбеддить все файлы) |
| `full_rebuild` | `full_rebuild` | nuclear rebuild (после смены модели) |

**Backend:** knowledge-rag Docker контейнер на `localhost:8179/mcp` (streamable-http transport).  
**Embeddings:** LlamaCpp API (`http://192.168.60.106:12700/v1`, Qwen3-Embedding-4B, 2560dim).  
**Документы:** монтируются из `~/.config/ai-1c-server/kb` в `/app/documents` (read-only — `add_document` падает с OSError, использовать только для чтения/поиска).  
**Индекс:** ChromaDB + BM25 (FTS5); при смене модели эмбеддингов нужен `full_rebuild=true`.

Секция RBAC: пока не выделена отдельно — использует общую авторизацию `/api/admin/*`.

`bases.conf` — единственное место, где правятся базы вручную; бэкенд
перечитывает его по mtime (TTL 2 с). Файл отсутствует → fallback на `ONEC_BASES`
из `.env` (тогда правки через API недоступны, 400).

Секции: `/agent-backend/{status,up,stop,restart,logs}` → `agent-backend`;
`/agent-backend/env`, `/agent-backend/bases*` → `env`; `/agent-backend/stats*`
→ `dashboard`; `/agent-backend/live/*` → `__agent_files_any`.

### OpenCode Gateway (шлюз :9020)

Единый шлюз к серверам OpenCode (по одному на базу 1С): прокси API/SSE,
маршрутизация (реестр сессий → явный сервер `X-OpenCode-Server`/`?server=` →
база: `X-1C-Base` → `?base=` → claim `base` из JWT → сервер по умолчанию),
агрегация `GET /api/agent` по всем серверам (с полями server/server_title/
server_id), реестр сессий и RLS-мост инструментов 1С.

**Порты:** prod держит `:9020`, dev — `:9025` (env `OPENCODE_GATEWAY_PORT`
в `~/.config/ai-1c-server/{dev,prod}.env`; БД не читает). Порядок
перезапуска: сначала prod, потом dev.

**Режим технических работ:** `server_settings.opencode_maintenance_mode = 1` —
весь клиентский трафик шлюза получает 503 + сообщение из
`opencode_maintenance_message` (дефолтный текст если пусто). Не блокируются:
`GET /health`, `GET /api/bases`, публичные роуты приложения (updater/bug-reports).
Управляется тумблером на вкладке OpenCode в админке.

**Авторизация:** каждый запрос шлюза требует маркер — JWT пользователя 1С
(`Authorization: Bearer`, aud=`mcp`) или `X-AI1C-Token` (совпадение с
`server_settings.ai1c_ai_token`, constant-time; пусто = выключено).
Иначе 401. Исключение — `GET /health` (без маркера, без раскрытия списка
серверов/сессий): `{ok: true, gateway: "opencode"}`. Анонимный AI-1C без JWT
не может вызывать инструменты 1С (`/onec/rpc` требует JWT пользователя).

**Публичный прокси MCP-тулзов:** `GET /api/mcp/{server_name}/tools` — шлюз
проксирует запрос в backend (ai-1c-server) через `BACKEND_PORT` env (дефолт 9225).
Возвращает тулзы одного MCP-сервера без авторизации (публичный endpoint для
приложения).

**Админ API** (`/api/admin/opencode/*`, секция RBAC `opencode`):

| Метод | Путь | Описание |
|---|---|---|
| GET | `/opencode/status` | `{project_root, gateway_url, port, servers[]}` — на каждом сервере `healthy`, `plugin_generated`, `deps_installed` |
| GET/POST | `/opencode/servers` | список / создать `{name, title, config_dir, url, username, password, bases[], compose_service, compose_profile, onec_user, onec_password, enabled, is_default}` |
| GET/PUT/DELETE | `/opencode/servers/{id}` | по id или name; PUT — частичное (пустой `password`/`onec_password` = оставить) |
| POST | `/opencode/servers/{id}/up\|stop\|restart` | `docker compose <action> <compose_service>` в `project_root` |
| GET | `/opencode/servers/{id}/logs?tail=` | compose-логи |
| GET/PUT | `/opencode/servers/{id}/config` | `opencode.jsonc` (JSONC, валидация при записи); читается из `config_dir` сервера — каталог реестра должен совпадать с реальным (регистр важен). GET возвращает нормализованный pretty-print JSON (JSONC-комментарии и нестандартный ключ `models[]` отбрасываются) |
| GET | `/opencode/servers/{id}/projects` | проекты сервера из `projects/<server>/<project>`: `{server, dir, plugin_files, projects:[{name, has_config, has_env, config_error, env_auth, mcp_servers[]}]}`. Содержимое `.env` не читается — только флаг `has_env` |
| GET/PUT | `/opencode/servers/{id}/projects/{project}/config` | `projects/<server>/<project>/.opencode/opencode.jsonc` (JSONC-валидация при записи, pretty-print 2 пробела); GET → `{exists, content, error, has_env, env_auth, mcp_servers[]}`; PUT `{content}` → `{ok, path}`; аудит `oc-project-config` в git-репо 1C-opencode (`.env` не аудируется) |
| POST | `/opencode/servers/{id}/projects/{project}/env-auth/install` | `{mcp_name?, mcp_url?}` — установить плагин `mcp-env-auth`: копирует `plugins/mcp-env-auth/{server.ts,package.json}` в `config_dir` сервера и добавляет/обновляет запись плагина в `plugins[]` проекта (без дублей), `Authorization: Bearer ${AI1C_TOKEN}` и при отсутствии запись `mcp.servers.<mcp_name>` (`type: remote`, `url`, `oauth: false`, `disabled: false`). Запись на root-owned каталогах — через `docker exec` в контейнер compose-сервиса |
| POST | `/opencode/servers/{id}/projects/{project}/env-auth/uninstall` | убрать запись плагина `mcp-env-auth` из `plugins[]` проектного `opencode.jsonc` (пустой `plugins` удаляется); файлы плагина в `config_dir` остаются → `{ok, removed}` |
| GET | `/opencode/servers/{id}/config/models` | список моделей из секции `providers` opencode.jsonc (полные имена `<провайдер>/<модель>`), текущий default model (`model`, одна строка) и `providers_status` — live-статусы провайдеров (доступность + context limit). Файл не модифицирует; нестандартный ключ `models[]` в ответ не попадает |
| GET | `/opencode/servers/{id}/agents` | плоские агенты `config/<server>/agents/*.md` (frontmatter + body) |
| PUT/DELETE | `/opencode/servers/{id}/agents/{name}` | создать/изменить / удалить агент |
| GET | `/opencode/servers/{id}/skills` | скилы `config/<server>/skills/*.md` |
| PUT/DELETE | `/opencode/servers/{id}/skills/{name}` | создать/изменить / удалить скилл |
| POST | `/opencode/servers/{id}/tools/sync` | 1С → `plugins/1c-tools/catalog.json` (Basic из `onec_user/onec_password`, база = первая из `bases`) → `{ok, count, path, token}` |
| POST | `/opencode/servers/{id}/tools/generate` | `catalog.json` → `plugins/1c-tools/index.ts` (плагин v2, каталог вшит литералом) + `package.json` (`@opencode/plugin: 2.1.4`) → `{ok, count, dir}` |
| POST | `/opencode/servers/{id}/tools/apply` | **одна кнопка**: sync → generate → `docker compose restart` (только если каталог изменился; без compose-сервиса — пропускаем) → `{ok, synced, generated, changed, restarted, dir}` |
| POST | `/opencode/servers/{id}/tools/install-deps` | `npm install @opencode/plugin` в конфиг-каталоге (один раз при первом развёртывании) |
| POST | `/opencode/servers/{id}/tools/test` | `{tool, arguments}` — прямой вызов 1С (не через плагин), для проверки до генерации |
| GET | `/opencode/servers/{id}/plugin/token` | токен плагина `X-OpenCode-Token` (HMAC от `JWT_SECRET` + name) |
| GET | `/opencode/sessions` | реестр сессий шлюза: `{session_id, server, user, base, has_jwt, expires_at}` |
| POST | `/opencode/sessions/drop` | `{session_id}` — убрать из реестра (после рестарта шлюза JWT теряется) |
| GET | `/opencode/logs?limit=` | логи обращений к шлюзу из LogBuffer (target `ai_1c_server::opencode::gateway`; дефолт 300; 401/ошибки — WARN, успехи — INFO; IP не логируется) |
| GET/PUT | `/opencode/ai1c/token` | токен AI-1C: GET → `{token_set}` (значение не раскрывается), PUT `{token}` (пустая строка = выключить) |
| GET | `/opencode/agent-access` | список всех записей per-user ограничений агентов: `{records: [{user_login, agents[], updated_at}]}` |
| GET | `/opencode/agent-access/{user_login}` | доступ одного пользователя: `{user_login, agents[]\|null, updated_at}`; `agents: null` = все разрешены (нет записи) |
| PUT | `/opencode/agent-access/{user_login}` | установить доступ: `{agents: [{server_id, agent}]}` — массив пар сервер+агент; пустой массив = запретить всех |
| DELETE | `/opencode/agent-access/{user_login}` | удалить запись (восстановить полный доступ) |
| GET | `/opencode/onec-users` | список пользователей 1С из таблицы `onec_users`: `{users: [{id, username, source_base}]}` |
| POST | `/opencode/onec-users/sync` | синхронизация пользователей из всех включённых баз (`bases_published`) через `get_users`; креденшелы из `.env` агента (`MCP_ONEC_USERNAME/PASSWORD`) → `{ok, synced, bases[]}` |
| GET | `/opencode/stats` | **legacy**: статистика запросов (промптов) через шлюз из `opencode_requests`. Заменена на `/opencode/stats/sessions`, оставлена для совместимости |
| GET | `/opencode/stats/sessions` | статистика по сессиям (секция RBAC `dashboard`): `{total, items[], summary{sessions,users,tokens_in,tokens_out,cache_read,cache_write,cost,messages,mcp_calls,mcp_server_count}, by_server[], by_agent[], by_user[], by_base[], filters{servers,agents,users,bases}, server_errors[]}`. Параметры: `from,to` (ISO), `server,agent,user,base`, `limit,offset`, `refresh=1` (сброс кэша 30 с). Сессии берутся из API каждого включённого сервера; показаны только сессии через шлюз (есть привязка в `opencode_session_bindings`). `messages`/`mcp_calls`/`mcp_server_count` — из `opencode_session_msg_stats` (миграция 023): фоновый рефешер раз в 5 мин обновляет сессии, у которых изменился `time.updated` на сервере OpenCode; ещё не посчитанные сессии дают 0 |
| GET | `/opencode/stats/sessions/{server_id}/{session_id}` | детальная статистика сессии: `{meta{...токены, пользователь, база, агент...}, messages{user,assistant,total}, tools{total_calls,succeeded,failed,unfinished,by_mcp[{name,calls,...,tools[]}],by_tool[]}, system_tools{available,window,system[],tools[],buckets}}`. `system_tools` — из `/api/experimental/session/{id}/context/usage` (OpenCode ≥ 2.6; на старых версиях `available:false`). Группировка tool-вызовов по MCP-серверам — по longest-prefix имён из `opencode.jsonc` (`mcp.servers.*`), остальные — группа `builtin` |

**Gateway listener** (`:9020` prod / `:9025` dev):

- **Вход в 1С из приложения (AI-1C):**
  - `GET /api/bases` — публичный список баз публикаций (`bases_published`,
    только включённые): плоский массив `[{name, title, url}]`. Тот же источник
    и формат, что на основном сервере.
  - `POST /api/auth/login` — публичный, body `{base, login, password}` →
    `{access_token, token_type: "Bearer", expires_in, user, base}`.
    Шлюз делает единственный Basic-запрос `POST {base}/hs/auth/token`
    (HTTP-сервис «Авторизация» `a1c_jwt`). База и URL берутся строго из
    реестра `bases_published` (enabled, title ≠ пусто; URL — поле `url`;
    пустой/кривой URL → 503). Проверку логина/пароля и выпуск токена
    выполняет сама 1С: токен — HS256 JWT того же формата, что у формы
    (`iss=1c-ai-chat, aud=mcp, sub=<логин>, exp=now+8ч, base`), подписан
    ключом базы (совпадает с `jwt_secret` шлюза); публикация 1С принимает его
    по `accessTokenAuthentication` (per-user RLS). Шлюз токен не подписывает
    сам — отдаёт клиенту тот, что вернула база. Токен работает в шлюзе,
    бэкенде агента и напрямую в `{base}/hs/mcp/rpc`. Ошибки: 400
    `bad_request`, 401 `invalid_credentials`, 403 `token_not_enabled`
    (у пользователя в 1С не включена «Аутентификация по токену доступа»),
    404 `base_not_found`, 423 `account_locked` (учётка заблокирована в 1С),
    429 `too_many_attempts` (5 неудач / 10 мин на IP), 502/503
    `onec_unreachable` / `base_url_not_configured`. Пароль не сохраняется и
    не логируется.
  - `GET /api/auth/me` — с Bearer-токеном: `{user, base, exp}`; без/неверный
    → 401 `invalid_token`. Для проверки сохранённого токена приложения.
- `POST /api/session` — создаёт сессию на целевом сервере OpenCode; шлюз
  кладёт в реестр `sessionID → {base, sub, JWT, exp}` (id из `data.id`).
  **Требует JWT** (Bearer или `?onec_token=`); без токена — 401 `missing_jwt`.
- `POST /api/session/{id}/prompt`, `/wait`, `/message` — обновляют реестр.
- **RLS-мост** `POST /onec/rpc` — плагин `1c-tools` шлёт `{session_id, base?, params:{name, arguments}}` + `X-OpenCode-Token`; шлюз подставляет JWT пользователя 1С из реестра → `Authorization: Bearer <JWT>` на `{base}/hs/mcp/rpc`. Это per-user RLS: запрос в 1С идёт под пользователем из формы, а не сервисным.

**Плагин 1c-tools (OpenCode v2):** `config/<server>/plugins/1c-tools/index.ts`
— `Plugin.define({id: "onec-tools", setup(ctx) { ctx.tool.transform(...) }})`.
Каталог инструментов вшит литералом (без `fs`/`fetch` в `setup` — активация
не подвисает). Тулзы видны модели напрямую (`options.codemode: false`,
неймспейс `onec`). Вызовы через шлюз `/onec/rpc`.

**Кнопка «Применить»** (UI, вкладка Инструменты) = `POST /tools/apply`:
синхронизация каталога из 1С + генерация плагина + рестарт контейнера
(если каталог изменился). При добавлении/удалении тулзы в 1С — один клик.

**Вкладка Конфиг (UI):** все изменения копятся в окне редактирования
(textarea), физическое сохранение файла — только по кнопке «Сохранить»
(один `PUT /config`). Чекбоксы провайдеров/моделей и dropdown модели по
умолчанию меняют только локальное состояние и сразу пересобирают textarea
(живое отражение; ручная печать не затирается, после onBlur — пересборка).
Имена провайдеров в `opencode.jsonc` совпадают с именами на вкладке
«Модели» (`model_providers`). Default model — одна строка `<провайдер>/<модель>`;
если провайдер/модель сняты, ключ `model` сбрасывается. Нестандартный ключ
`models[]` при сборке удаляется. «Перечитать» — отмена локальных изменений.

**Вкладка Агенты → Разрешения тулзов (UI):** редактор frontmatter-ключа
`permissions` агента. Встроенные действия OpenCode v2 (`BUILTIN_ACTIONS` в
`admin-ui/src/pages/OpenCode.tsx`): `shell`, `edit`, `read`, `glob`, `grep`,
`patch`, `write`, `webfetch`, `websearch`, `skill`, `subagent`, `question`,
`external_directory`, `browser`, `generate_image`, `execute`. Каждая строка
несёт tooltip с описанием на русском (наведение курсора); описания — в
`BUILTIN_ACTION_HINTS` по docs.opencode.ai/tools. Эффекты: Default = правила
нет (штатная политика OpenCode), Allow/Ask/Deny — правило `resource: "*"`.
Последнее совпавшее правило выигрывает. Секции ниже встроенных: MCP-серверы
(`action "<имя>_*"`), инструменты 1С (`action "onec_<имя>"`, гейт каждого
инструмента плагина 1c-tools) и кастомные ключи (добавляются вручную,
например `mcp-1c_*`). Правила с нестандартным `resource` (≠ `"*"`) из
исходного frontmatter сохраняются как есть.

**Маршрутизация к серверу OpenCode:** реестр сессий (запрос к
`/api/session/{id}/...` всегда идёт туда, где сессия создана) → явный сервер
(заголовок `X-OpenCode-Server` или query `?server=`, имя или id — промаш = 404
со списком известных, без fallback) → база: заголовок `X-1C-Base` → query
`?base=` → claim `base` из JWT (совпадение имени сервера или имени базы в его
`bases`) → сервер по умолчанию (`is_default=true`). Неизвестная база — 404 со
списком настроенных. Служебные параметры `base`, `server`, `onec_token` не
форвардятся в OpenCode.

**Агенты (для приложения):** `GET /api/agent` — агрегированный список агентов
всех включённых и ответивших серверов: `{data: [{...агент, server,
server_title, server_id}]}`. Штатные build/plan, hidden и subagent срезаются;
фильтр `visible_agents` сервера применяется; дубликаты имён на разных серверах
сохраняются (каждый агент несёт свой `server`). Недоступные серверы
пропускаются (warn в лог); ни один не ответил — 502, ответили но агентов нет —
409. Явный `X-OpenCode-Server`/`?server=` сужает выдачу до одного сервера.

**Per-user ограничения агентов:** если для пользователя есть запись в
`opencode_agent_access`, шлюз фильтрует список агентов (`GET /api/agent`) и
проверяет при создании сессии (`POST /api/session`): ограниченный пользователь
обязан указать поле `agent` в теле, и агент должен быть в списке разрешённых
(`{server_id, agent}`). Нет записи = все агенты разрешены. Ошибки: 403
`agent_required` (не указан agent), 403 `agent_forbidden` (агент не разрешён).

Приложение выбирает агента и дальше работает с его сервером: `POST /api/session`
(создание на выбранном сервере, реестр запоминает привязку), `GET /api/session`,
`GET /api/event` (SSE — открывается на нужном сервере) — со заголовком
`X-OpenCode-Server` или `?server=`.

### Собственный API бэкенда агента (Python, `agent/`)

Админка ходит в бэкенд агента (FastAPI) не напрямую, а через
`/agent-backend/live/*` и `/agent-backend/stats/*`. Сам бэкенд — отдельный
HTTP-сервис (dev `:8001`, prod `:8000`), его контракт описан в
[`agent/backend/API.md`](agent/backend/API.md): `GET /health`, `GET /tools`,
`GET /agents`, `GET /skills`, `POST /chat` (SSE или `?background=true` +
`GET /chat/result/{job_id}`), `GET /stats/{requests,summary,distinct,onec}`.

```bash
# dev-бэкенд напрямую (без JWT — dev без per-user RLS)
curl -s 'http://localhost:8001/agents?base_name=ca2_ai' | python3 -m json.tool
curl -s -X POST 'http://localhost:8001/chat' -H 'Content-Type: application/json' \
  -d '{"message":"покажи остатки","user_id":"ИвановИИ","base_name":"ca2_ai","base_url":"http://192.168.0.69:81/ca2_ai"}'
```

**Контент — источник истины в prod.** Файлы `backend/{agents,skills,patterns}`
правятся прод-админкой; деплой кода их в prod не переносит. Dev — зеркало,
обновляется только по команде `agent/scripts/sync_from_prod.sh --apply`.
Бэкенд перечитывает файлы на каждый запрос — рестарт контейнера не нужен.

## Коды ошибок

| Код | Когда |
|---|---|
| 400 | валидация (имя, роль, JSON в `args`/`env`, секции, self-правки, последний admin) |
| 401 | нет/невалиден Bearer; на админке legacy machine-токен тоже 401 |
| 403 | нет секции; viewer/prompter пишет не то; admin-only эндпоинт (`DELETE /users/{id}`, `PUT /users/roles`) |
| 404 | нет объекта, отключённый/неизвестный MCP, админ-цель для не-админа, любой неизвестный `/api/*` |
| 429 | лок логина (5+ неудач с IP за 10 мин) |
| 502 | MCP-сервер не running (tools/stats) |
