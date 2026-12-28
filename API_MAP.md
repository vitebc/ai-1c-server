# API Map — AI 1C Server (OpenAPI 3.1)

**Версия:** 1.0.0

**Описание:** Полная версия с примерами — в API_MAP.md. Здесь структурированный список маршрутов.


## Серверы

- **http://localhost:9224** — Prod (основной сервер + админка)

- **http://localhost:9020** — OpenCode Gateway (prod)


## Разделы

### Публичные роуты (без JWT)

Раздел: Публичные роуты (без JWT)

### Публичные роуты только на gateway (:9020/:9025)

Раздел: Публичные роуты только на gateway (:9020/:9025)

### MCP-шлюз (основной сервер)

Раздел: MCP-шлюз (основной сервер)

### Admin — Auth / Users

Раздел: Admin — Auth / Users

### Admin — MCP-серверы

Раздел: Admin — MCP-серверы

### Admin — Скиллы серверные

Раздел: Admin — Скиллы серверные

### Admin — Профили конфигов

Раздел: Admin — Профили конфигов

### Admin — Версии и клиенты десктопа

Раздел: Admin — Версии и клиенты десктопа

### Admin — Базы 1С (публикации) и пользователи

Раздел: Admin — Базы 1С (публикации) и пользователи

### Admin — Приложение (десктоп-клиент)

Раздел: Admin — Приложение (десктоп-клиент)

### Admin — Провайдеры моделей

Раздел: Admin — Провайдеры моделей

### Admin — Agent Studio (файлы агентов)

Раздел: Admin — Agent Studio (файлы агентов)

### Admin — История правок агентов

Раздел: Admin — История правок агентов

### Admin — Agent Backend (Python)

Раздел: Admin — Agent Backend (Python)

### Admin — Knowledge RAG (:8179)

Раздел: Admin — Knowledge RAG (:8179)

### Admin — BSL Language Server

Раздел: Admin — BSL Language Server

### Admin — Логи, статус, дашборд, настройки, fs

Раздел: Admin — Логи, статус, дашборд, настройки, fs

### Admin — OpenCode (/api/admin/opencode/*)

Раздел: Admin — OpenCode (/api/admin/opencode/*)

### Admin — OpenCode (сессии, доступ, прочее)

Раздел: Admin — OpenCode (сессии, доступ, прочее)

### OpenCode Gateway (:9020/:9025)

Раздел: OpenCode Gateway (:9020/:9025)

### Маршруты из кода (не в api-map.json)

Раздел: Маршруты из кода (не в api-map.json)


---


## Admin — Agent Backend (Python)


### `GET /api/admin/agent-backend/bases`

**GET /api/admin/agent-backend/bases**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `PUT /api/admin/agent-backend/bases`

**PUT /api/admin/agent-backend/bases**

Hot-reload ≤2с


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: * (латиница/цифры/_)

  - `url`: * (http(s)://)


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `DELETE /api/admin/agent-backend/bases/{name}`

**DELETE /api/admin/agent-backend/bases/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Ответ

- `400`: нет такой


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `PUT /api/admin/agent-backend/bases/{old_name}`

**PUT /api/admin/agent-backend/bases/{old_name}**


**Параметры:**

- `old_name` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`*: 

  - `url`*: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `GET /api/admin/agent-backend/env`

**GET /api/admin/agent-backend/env**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `env`


### `PUT /api/admin/agent-backend/env`

**PUT /api/admin/agent-backend/env**


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `env`


### `GET /api/admin/agent-backend/live/agents|skills|tools`

**GET /api/admin/agent-backend/live/agents|skills|tools**


**Параметры:**

- `agent` (query): ? (skills)

- `base_url` (query): ? (tools)


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__agent_files_any`


### `GET /api/admin/agent-backend/live/onec-tools`

**GET /api/admin/agent-backend/live/onec-tools**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__agent_files_any`


### `GET /api/admin/agent-backend/logs`

**GET /api/admin/agent-backend/logs**


**Параметры:**

- `service` (query): ?

- `tail` (query): 1..2000, дефолт 200?

- `timestamps` (query): ?

- `grep` (query): ?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-backend`


### `DELETE /api/admin/agent-backend/rag/collections/{name}`

**DELETE /api/admin/agent-backend/rag/collections/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `GET /api/admin/agent-backend/rag/documents`

**GET /api/admin/agent-backend/rag/documents**


**Параметры:**

- `q` (query): ?

- `collection` (query): ?

- `limit` (query): ?

- `offset` (query): ?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `POST /api/admin/agent-backend/rag/documents`

**POST /api/admin/agent-backend/rag/documents**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `title`*: 

  - `content`*: 

  - `collection`: 

  - `access_profile`: 

  - `agent_name`: 

  - `filename`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `DELETE /api/admin/agent-backend/rag/documents/{id}`

**DELETE /api/admin/agent-backend/rag/documents/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `GET /api/admin/agent-backend/rag/documents/{id}`

**GET /api/admin/agent-backend/rag/documents/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `POST /api/admin/agent-backend/rag/reingest`

**POST /api/admin/agent-backend/rag/reingest**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `collection`: 

  - `replace`: 

  - `profile`: 

  - `agent`: 

  - `limit`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `POST /api/admin/agent-backend/rag/search`

**POST /api/admin/agent-backend/rag/search**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `query`*: 

  - `top_k`: 

  - `min_score`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `GET /api/admin/agent-backend/rag/status`

**GET /api/admin/agent-backend/rag/status**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-rag`


### `GET /api/admin/agent-backend/search-maps`

**GET /api/admin/agent-backend/search-maps**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `POST /api/admin/agent-backend/search-maps/convert`

**POST /api/admin/agent-backend/search-maps/convert**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `DELETE /api/admin/agent-backend/search-maps/{key}`

**DELETE /api/admin/agent-backend/search-maps/{key}**


**Параметры:**

- `key` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `PUT /api/admin/agent-backend/search-maps/{key}`

**PUT /api/admin/agent-backend/search-maps/{key}**


**Параметры:**

- `key` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `bases1c`


### `GET /api/admin/agent-backend/sessions`

**GET /api/admin/agent-backend/sessions**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-backend`


### `GET /api/admin/agent-backend/sessions/{session_id}/messages|rounds|stats`

**GET /api/admin/agent-backend/sessions/{session_id}/messages|rounds|stats**


**Параметры:**

- `session_id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-backend`


### `GET /api/admin/agent-backend/stats/requests|summary|distinct`

**GET /api/admin/agent-backend/stats/requests|summary|distinct**


**Параметры:**

- `user_id` (query): ?

- `base_name` (query): ?

- `agent` (query): ?

- `skill` (query): ?

- `status` (query): ?

- `from` (query): ?

- `to` (query): ?

- `limit` (query): ?

- `offset` (query): ?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `dashboard`


### `GET /api/admin/agent-backend/status`

**GET /api/admin/agent-backend/status**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-backend`


### `POST /api/admin/agent-backend/up|stop|restart`

**POST /api/admin/agent-backend/up|stop|restart**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `services`: allowlist postgres,backend,tei,mcp-proxy

  - `profiles`: rag,onec


**Ответы:**

- `200`: Ответ

- `400`: чужое имя


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-backend`


## Admin — Agent Studio (файлы агентов)


### `GET /api/admin/agent-files`

**GET /api/admin/agent-files**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__agent_files_any`


### `POST /api/admin/agent-files/agents`

**POST /api/admin/agent-files/agents**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: * (^[a-z0-9-]+$, ≤64)

  - `title`: 

  - `description`: 

  - `tools`: []

  - `skills`: []

  - `mcp`: []

  - `restricted`: 

  - `bases`: []

  - `users`: []

  - `model`: 

  - `provider`: 

  - `body`*: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-agents`


### `DELETE /api/admin/agent-files/agents/{name}`

**DELETE /api/admin/agent-files/agents/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-agents`


### `PUT /api/admin/agent-files/agents/{name}`

**PUT /api/admin/agent-files/agents/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-agents`


### `GET /api/admin/agent-files/base-users`

**GET /api/admin/agent-files/base-users**


**Параметры:**

- `base` (query): ?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-agents`


### `GET /api/admin/agent-files/mcp-options`

**GET /api/admin/agent-files/mcp-options**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__agent_files_any`


### `POST /api/admin/agent-files/patterns`

**POST /api/admin/agent-files/patterns**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`*: 

  - `description`: 

  - `body`*: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-patterns`


### `DELETE /api/admin/agent-files/patterns/{name}`

**DELETE /api/admin/agent-files/patterns/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-patterns`


### `PUT /api/admin/agent-files/patterns/{name}`

**PUT /api/admin/agent-files/patterns/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-patterns`


### `POST /api/admin/agent-files/patterns/{name}/toggle`

**POST /api/admin/agent-files/patterns/{name}/toggle**


**Параметры:**

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-patterns`


### `POST /api/admin/agent-files/skills`

**POST /api/admin/agent-files/skills**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`*: 

  - `description`: 

  - `tools`: []

  - `body`*: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-skills`


### `DELETE /api/admin/agent-files/skills/{name}`

**DELETE /api/admin/agent-files/skills/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-skills`


### `PUT /api/admin/agent-files/skills/{name}`

**PUT /api/admin/agent-files/skills/{name}**


**Параметры:**

- `name` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `agent-skills`


### `GET /api/admin/agent-files/tools`

**GET /api/admin/agent-files/tools**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__agent_files_any`


## Admin — Auth / Users


### `POST /api/admin/auth/login`

**POST /api/admin/auth/login**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `username`*: 

  - `password`*: 

  - `remember`: 


**Ответы:**

- `200`: Успешный ответ

- `401`: invalid username or password

- `429`: too many attempts


### `GET /api/admin/auth/me`

**GET /api/admin/auth/me**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__self`


### `POST /api/admin/auth/password`

**POST /api/admin/auth/password**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `old_password`*: 

  - `new_password`: * (6..128)


**Ответы:**

- `200`: Успешный ответ

- `400`: new password must be 6..128 chars

- `401`: invalid old password


**Безопасность:**

- adminJwt


**RBAC секция:** `__self`


### `POST /api/admin/auth/rotate`

**POST /api/admin/auth/rotate**

Старый токен умирает сразу


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `auth-manage`


### `GET /api/admin/auth/token`

**GET /api/admin/auth/token**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `auth-manage`


### `GET /api/admin/users`

**GET /api/admin/users**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `users`


### `POST /api/admin/users`

**POST /api/admin/users**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `username`: * (3..32)

  - `password`: * (6..128)

  - `role`: * admin|operator|viewer|prompter


**Ответы:**

- `200`: Успешный ответ

- `400`: валидация

- `409`: username already exists


**Безопасность:**

- adminJwt


**RBAC секция:** `users`


### `GET /api/admin/users/roles`

**GET /api/admin/users/roles**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `users`


### `PUT /api/admin/users/roles`

**PUT /api/admin/users/roles**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `roles`: 


**Ответы:**

- `200`: Успешный ответ

- `400`: role not configurable

- `403`: не-админ


**Безопасность:**

- adminJwt


**RBAC секция:** `users (admin only)`


### `DELETE /api/admin/users/{id}`

**DELETE /api/admin/users/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ

- `400`: cannot delete yourself


**Безопасность:**

- adminJwt


**RBAC секция:** `users (admin only)`


### `PUT /api/admin/users/{id}`

**PUT /api/admin/users/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `role`: 

  - `enabled`: 

  - `sections`: {секция: bool} или null


**Ответы:**

- `200`: Успешный ответ

- `400`: self-правки/last admin

- `403`: не-админ

- `404`: цель-админ


**Безопасность:**

- adminJwt


**RBAC секция:** `users`


### `POST /api/admin/users/{id}/password`

**POST /api/admin/users/{id}/password**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `password`: * (6..128)


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `users`


### `POST /api/admin/users/{id}/reset-password`

**POST /api/admin/users/{id}/reset-password**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `users`


## Admin — BSL Language Server


### `GET /api/admin/bsl-ls`

**GET /api/admin/bsl-ls**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bsl-ls/config`

**POST /api/admin/bsl-ls/config**

enabled=true → restart, иначе stop


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `config`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bsl-ls/download/{version}`

**POST /api/admin/bsl-ls/download/{version}**


**Параметры:**

- `version` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bsl-ls/install-java`

**POST /api/admin/bsl-ls/install-java**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/bsl-ls/logs`

**GET /api/admin/bsl-ls/logs**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bsl-ls/logs/clear`

**POST /api/admin/bsl-ls/logs/clear**


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bsl-ls/restart`

**POST /api/admin/bsl-ls/restart**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bsl-ls/stop`

**POST /api/admin/bsl-ls/stop**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/bsl-ls/versions`

**GET /api/admin/bsl-ls/versions**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — Knowledge RAG (:8179)


### `GET /api/admin/knowledge-rag/documents`

**GET /api/admin/knowledge-rag/documents**


**Параметры:**

- `q` (query): ?

- `limit` (query): ?

- `offset` (query): ?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/knowledge-rag/documents`

**POST /api/admin/knowledge-rag/documents**

Документы read-only (монтируются из kb); add может падать с OSError


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `title`*: 

  - `content`*: 

  - `filename`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/knowledge-rag/documents/{filepath}`

**DELETE /api/admin/knowledge-rag/documents/{filepath}**


**Параметры:**

- `filepath` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/knowledge-rag/documents/{filepath}`

**GET /api/admin/knowledge-rag/documents/{filepath}**

id = путь относительно /app/documents


**Параметры:**

- `filepath` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/knowledge-rag/reingest`

**POST /api/admin/knowledge-rag/reingest**

Ждёт завершения (опрос до 10 мин)


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `force`: 

  - `full_rebuild`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/knowledge-rag/search`

**POST /api/admin/knowledge-rag/search**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `query`*: 

  - `top_k`: 

  - `min_score`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/knowledge-rag/status`

**GET /api/admin/knowledge-rag/status**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


## Admin — MCP-серверы


### `GET /api/admin/mcp-servers`

**GET /api/admin/mcp-servers**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/mcp-servers`

**POST /api/admin/mcp-servers**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `id`: 

  - `name`*: 

  - `description`: 

  - `server_type`*: 

  - `transport`: 

  - `command`: 

  - `args`: JSON-массив строкой

  - `env`: JSON-объект строкой? (для http — заголовки)

  - `url`: ? (http/sse)

  - `enabled`: 

  - `config`: 


**Ответы:**

- `200`: Ответ

- `400`: невалидный JSON в args/env


**Безопасность:**

- adminJwt


### `GET /api/admin/mcp-servers/export`

**GET /api/admin/mcp-servers/export**


**Параметры:**

- `format` (query): opencode|opencode-legacy|claude|cursor

- `base` (query): ?

- `token` (query): ?

- `notoken` (query): ?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/mcp-servers/reindex/job/{job_id}`

**GET /api/admin/mcp-servers/reindex/job/{job_id}**


**Параметры:**

- `job_id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/mcp-servers/{id}`

**DELETE /api/admin/mcp-servers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/mcp-servers/{id}`

**GET /api/admin/mcp-servers/{id}**

id или name


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/mcp-servers/{id}`

**PUT /api/admin/mcp-servers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: 

  - `description`: 

  - `server_type`: 

  - `transport`: 

  - `command`: 

  - `args`: 

  - `env`: 

  - `url`: 

  - `enabled`: 

  - `config`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/mcp-servers/{id}/reindex`

**POST /api/admin/mcp-servers/{id}/reindex**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/mcp-servers/{id}/restart`

**POST /api/admin/mcp-servers/{id}/restart**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/mcp-servers/{id}/stats`

**GET /api/admin/mcp-servers/{id}/stats**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/mcp-servers/{id}/tools`

**GET /api/admin/mcp-servers/{id}/tools**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ

- `502`: not running


**Безопасность:**

- adminJwt


## Admin — OpenCode (/api/admin/opencode/*)


### `GET /api/admin/opencode/servers`

**GET /api/admin/opencode/servers**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers`

**POST /api/admin/opencode/servers**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`*: 

  - `title`: 

  - `config_dir`*: 

  - `url`*: 

  - `username`: 

  - `password`: 

  - `bases`: []

  - `compose_service`: 

  - `compose_profile`: 

  - `onec_user`: 

  - `onec_password`: 

  - `enabled`: 

  - `is_default`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/next-port`

**GET /api/admin/opencode/servers/next-port**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/opencode/servers/{id}`

**DELETE /api/admin/opencode/servers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}`

**GET /api/admin/opencode/servers/{id}**

id или name


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/servers/{id}`

**PUT /api/admin/opencode/servers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/agents`

**GET /api/admin/opencode/servers/{id}/agents**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/opencode/servers/{id}/agents/{name}`

**DELETE /api/admin/opencode/servers/{id}/agents/{name}**


**Параметры:**

- `id` (path) (обязательный): —

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/servers/{id}/agents/{name}`

**PUT /api/admin/opencode/servers/{id}/agents/{name}**


**Параметры:**

- `id` (path) (обязательный): —

- `name` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/config`

**GET /api/admin/opencode/servers/{id}/config**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/servers/{id}/config`

**PUT /api/admin/opencode/servers/{id}/config**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/config/models`

**GET /api/admin/opencode/servers/{id}/config/models**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/logs`

**GET /api/admin/opencode/servers/{id}/logs**


**Параметры:**

- `id` (path) (обязательный): —

- `tail` (query): ?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/mcp-options`

**GET /api/admin/opencode/servers/{id}/mcp-options**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/plugin/token`

**GET /api/admin/opencode/servers/{id}/plugin/token**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/skills`

**GET /api/admin/opencode/servers/{id}/skills**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/opencode/servers/{id}/skills/{name}`

**DELETE /api/admin/opencode/servers/{id}/skills/{name}**


**Параметры:**

- `id` (path) (обязательный): —

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/servers/{id}/skills/{name}`

**PUT /api/admin/opencode/servers/{id}/skills/{name}**


**Параметры:**

- `id` (path) (обязательный): —

- `name` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/tools/apply`

**POST /api/admin/opencode/servers/{id}/tools/apply**

sync → generate → restart (если изменился)


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/tools/catalog`

**GET /api/admin/opencode/servers/{id}/tools/catalog**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/tools/generate`

**POST /api/admin/opencode/servers/{id}/tools/generate**

catalog.json → index.ts (плагин v2)


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/tools/install-deps`

**POST /api/admin/opencode/servers/{id}/tools/install-deps**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/tools/sync`

**POST /api/admin/opencode/servers/{id}/tools/sync**

1С → catalog.json


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/tools/test`

**POST /api/admin/opencode/servers/{id}/tools/test**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `tool`*: 

  - `arguments`*: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/up|stop|restart`

**POST /api/admin/opencode/servers/{id}/up|stop|restart**

docker compose <action> <compose_service>


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


## Admin — OpenCode (сессии, доступ, прочее)


### `GET /api/admin/opencode/agent-access`

**GET /api/admin/opencode/agent-access**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/opencode/agent-access/{user_login}`

**DELETE /api/admin/opencode/agent-access/{user_login}**


**Параметры:**

- `user_login` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/agent-access/{user_login}`

**GET /api/admin/opencode/agent-access/{user_login}**

agents: null = все разрешены


**Параметры:**

- `user_login` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/agent-access/{user_login}`

**PUT /api/admin/opencode/agent-access/{user_login}**

Пустой массив = запретить всех


**Параметры:**

- `user_login` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `agents`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/ai1c/token`

**GET /api/admin/opencode/ai1c/token**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/ai1c/token`

**PUT /api/admin/opencode/ai1c/token**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `token`: * (пустая строка = выключить)


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/logs`

**GET /api/admin/opencode/logs**


**Параметры:**

- `limit` (query): дефолт 300?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/onec-users`

**GET /api/admin/opencode/onec-users**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/onec-users/sync`

**POST /api/admin/opencode/onec-users/sync**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/sessions`

**GET /api/admin/opencode/servers/{id}/sessions**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/sessions/{sid}/messages`

**GET /api/admin/opencode/servers/{id}/sessions/{sid}/messages**


**Параметры:**

- `id` (path) (обязательный): —

- `sid` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/sessions`

**GET /api/admin/opencode/sessions**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/sessions/drop`

**POST /api/admin/opencode/sessions/drop**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `session_id`*: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/stats`

**GET /api/admin/opencode/stats**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/status`

**GET /api/admin/opencode/status**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — Базы 1С (публикации) и пользователи


### `GET /api/admin/bases-published`

**GET /api/admin/bases-published**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/bases-published`

**POST /api/admin/bases-published**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`*: 

  - `title`: 

  - `url`: * (http(s)://)

  - `enabled`: 


**Ответы:**

- `200`: Ответ

- `400`: пустое имя / кривой URL / дубликат


**Безопасность:**

- adminJwt


### `DELETE /api/admin/bases-published/{id}`

**DELETE /api/admin/bases-published/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/bases-published/{id}`

**GET /api/admin/bases-published/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/bases-published/{id}`

**PUT /api/admin/bases-published/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: 

  - `title`: 

  - `url`: 

  - `enabled`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/onec-users`

**DELETE /api/admin/onec-users**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/onec-users`

**GET /api/admin/onec-users**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/onec-users/sync`

**POST /api/admin/onec-users/sync**

Обход enabled-баз через get_users; Basic из .env агента


**Ответы:**

- `200`: Успешный ответ

- `400`: нет MCP_ONEC_USERNAME/PASSWORD


**Безопасность:**

- adminJwt


### `DELETE /api/admin/onec-users/{id}`

**DELETE /api/admin/onec-users/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — Версии и клиенты десктопа


### `GET /api/admin/client-versions`

**GET /api/admin/client-versions**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/client-versions`

**POST /api/admin/client-versions**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `id`: 

  - `version`*: 

  - `platform`*: 

  - `url`*: 

  - `checksum`*: 

  - `changelog`: 

  - `required`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/client-versions/{id}`

**DELETE /api/admin/client-versions/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/client-versions/{id}`

**GET /api/admin/client-versions/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/client-versions/{id}`

**PUT /api/admin/client-versions/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `version`: 

  - `platform`: 

  - `url`: 

  - `checksum`: 

  - `changelog`: 

  - `required`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/clients`

**GET /api/admin/clients**

Legacy-реестр клиентов


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — История правок агентов


### `GET /api/admin/agent-changes`

**GET /api/admin/agent-changes**


**Параметры:**

- `user_id` (query): ?

- `entity_type` (query): agent|skill|pattern?

- `entity_name` (query): LIKE?

- `action` (query): create|update|delete|revert?

- `from` (query): ISO?

- `to` (query): ISO?

- `limit` (query): ≤200, дефолт 50?

- `offset` (query): ?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/agent-changes/distinct`

**GET /api/admin/agent-changes/distinct**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/agent-changes/purge`

**DELETE /api/admin/agent-changes/purge**


**Параметры:**

- `days` (query): 1..365, дефолт 30?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/agent-changes/{id}/diff`

**GET /api/admin/agent-changes/{id}/diff**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/agent-changes/{id}/revert`

**POST /api/admin/agent-changes/{id}/revert**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — Логи, статус, дашборд, настройки, fs


### `GET /api/admin/dashboard`

**GET /api/admin/dashboard**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `dashboard`


### `GET /api/admin/fs/browse`

**GET /api/admin/fs/browse**


**Параметры:**

- `path` (query): дефолт $HOME?

- `show_hidden` (query): дефолт true?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `fs`


### `GET /api/admin/logs`

**GET /api/admin/logs**


**Параметры:**

- `level` (query): ERROR|WARN|INFO|DEBUG|TRACE?

- `limit` (query): дефолт 300?

- `search` (query): ?

- `target` (query): префикс?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `logs`


### `POST /api/admin/logs/clear`

**POST /api/admin/logs/clear**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `logs`


### `GET /api/admin/logs/history`

**GET /api/admin/logs/history**


**Параметры:**

- `level` (query): ?

- `limit` (query): дефолт 1000?

- `search` (query): ?

- `target` (query): ?

- `offset` (query): ?


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `logs`


### `GET /api/admin/logs/targets`

**GET /api/admin/logs/targets**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `logs`


### `POST /api/admin/reindex`

**POST /api/admin/reindex**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `mcp-servers`


### `GET /api/admin/settings`

**GET /api/admin/settings**

api_token/api_token_hash → null


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `settings`


### `PUT /api/admin/settings`

**PUT /api/admin/settings**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `key`*: 

  - `value`*: 


**Ответы:**

- `200`: Успешный ответ

- `400`: invalid key


**Безопасность:**

- adminJwt


**RBAC секция:** `settings`


### `GET /api/admin/status`

**GET /api/admin/status**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `dashboard`


## Admin — Приложение (десктоп-клиент)


### `GET /api/admin/app/bug-reports`

**GET /api/admin/app/bug-reports**


**Параметры:**

- `status` (query): new|in_progress|resolved|closed|wontfix?

- `search` (query): ?

- `limit` (query): ≤1000, дефолт 200?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/app/bug-reports/clear`

**POST /api/admin/app/bug-reports/clear**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/app/bug-reports/{id}`

**DELETE /api/admin/app/bug-reports/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/bug-reports/{id}`

**GET /api/admin/app/bug-reports/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/app/bug-reports/{id}`

**PUT /api/admin/app/bug-reports/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `status`*: 


**Ответы:**

- `200`: Ответ

- `400`: неизвестный статус


**Безопасность:**

- adminJwt


### `GET /api/admin/app/bug-reports/{id}/files/{name}`

**GET /api/admin/app/bug-reports/{id}/files/{name}**


**Параметры:**

- `id` (path) (обязательный): —

- `name` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/clients`

**GET /api/admin/app/clients**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/app/clients`

**POST /api/admin/app/clients**

Очистить реестр


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/overview`

**GET /api/admin/app/overview**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/releases`

**GET /api/admin/app/releases**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/app/releases`

**POST /api/admin/app/releases**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `file`: <инсталлятор>

  - `sig`: <или meta.signature>

  - `meta`: {version*, platform*, arch*, channel?, notes?, required?, published?}


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/app/releases/{id}`

**DELETE /api/admin/app/releases/{id}**

Удаляет запись и файл


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/releases/{id}`

**GET /api/admin/app/releases/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/app/releases/{id}`

**PUT /api/admin/app/releases/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `notes`: 

  - `required`: 

  - `published`: 

  - `signature`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/app/releases/{id}/publish`

**POST /api/admin/app/releases/{id}/publish**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `published`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/settings`

**GET /api/admin/app/settings**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/app/settings`

**PUT /api/admin/app/settings**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `enabled`: 

  - `base_url`: 

  - `channel`: 

  - `require_signature`: 

  - `pubkey`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/app/update-preview`

**GET /api/admin/app/update-preview**


**Параметры:**

- `version` (query): ?

- `platform` (query): ?

- `arch` (query): ?

- `channel` (query): ?


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — Провайдеры моделей


### `GET /api/admin/model-providers`

**GET /api/admin/model-providers**

Ключ никогда не возвращается


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/model-providers`

**POST /api/admin/model-providers**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`*: 

  - `base_url`: * (http...)

  - `api_key`: 

  - `models`: [массив] или "a, b"

  - `enabled`: 

  - `is_default`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/model-providers/options`

**GET /api/admin/model-providers/options**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


**RBAC секция:** `__agent_files_any`


### `POST /api/admin/model-providers/probe`

**POST /api/admin/model-providers/probe**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `base_url`*: 

  - `api_key`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/model-providers/{id}`

**DELETE /api/admin/model-providers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/model-providers/{id}`

**GET /api/admin/model-providers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/model-providers/{id}`

**PUT /api/admin/model-providers/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: 

  - `base_url`: 

  - `api_key`: пустой=оставить

  - `models`: 

  - `enabled`: 

  - `is_default`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/model-providers/{id}/probe`

**POST /api/admin/model-providers/{id}/probe**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


## Admin — Профили конфигов


### `GET /api/admin/config-profiles`

**GET /api/admin/config-profiles**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/config-profiles`

**POST /api/admin/config-profiles**

Триггерит resync_search_servers


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `id`: 

  - `name`*: 

  - `path`*: 

  - `active`: 

  - `parent_id`: 


**Ответы:**

- `200`: Ответ

- `400`: parent_id = свой id / не главный профиль


**Безопасность:**

- adminJwt


### `DELETE /api/admin/config-profiles/{id}`

**DELETE /api/admin/config-profiles/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/config-profiles/{id}`

**GET /api/admin/config-profiles/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/config-profiles/{id}`

**PUT /api/admin/config-profiles/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: 

  - `path`: 

  - `active`: 

  - `parent_id`: отсутствует=оставить, null=открепить, значение=привязать


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


## Admin — Скиллы серверные


### `GET /api/admin/skills`

**GET /api/admin/skills**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/skills`

**POST /api/admin/skills**

Пишет data/skills/<tool_name>/SKILL.md


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `id`: 

  - `name`*: 

  - `description`: 

  - `instruction`: 

  - `server_id`: 

  - `tool_name`*: 

  - `tool_schema`*: 

  - `category`: 

  - `version`: 

  - `enabled`: 

  - `metadata`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/skills/export`

**GET /api/admin/skills/export**

Записи под .opencode/skills/


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/skills/import`

**POST /api/admin/skills/import**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `dir`*: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/skills/upload`

**POST /api/admin/skills/upload**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `files`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- adminJwt


### `DELETE /api/admin/skills/{id}`

**DELETE /api/admin/skills/{id}**

Удаляет каталог с диска


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/skills/{id}`

**GET /api/admin/skills/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/skills/{id}`

**PUT /api/admin/skills/{id}**


**Параметры:**

- `id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `name`: 

  - `description`: 

  - `instruction`: 

  - `server_id`: 

  - `tool_name`: 

  - `tool_schema`: 

  - `category`: 

  - `version`: 

  - `enabled`: 

  - `metadata`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- adminJwt


## MCP-шлюз (основной сервер)


### `GET /api/mcp`

**GET /api/mcp**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `GET /api/mcp-aggregated/mcp`

**GET /api/mcp-aggregated/mcp**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `POST /api/mcp-aggregated/mcp`

**POST /api/mcp-aggregated/mcp**

Имена тулзов server__tool (prefix ≤32, full ≤64); tools/call params.name = server__tool


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `GET /api/mcp-aggregated/tools`

**GET /api/mcp-aggregated/tools**


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `GET /api/mcp-skills/rpc`

**GET /api/mcp-skills/rpc**

Тулзы: list_server_skills, get_skill(id), search_skills(query), check_skill_updates(skills[]), export_skills


**Ответы:**

- `200`: Ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `POST /api/mcp-skills/rpc`

**POST /api/mcp-skills/rpc**

Тулзы: list_server_skills, get_skill(id), search_skills(query), check_skill_updates(skills[]), export_skills


**Ответы:**

- `200`: Ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `GET /api/mcp/{server_id}`

**GET /api/mcp/{server_id}**

Legacy SSE; keep-alive ping 15с


**Параметры:**

- `server_id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `POST /api/mcp/{server_id}`

**POST /api/mcp/{server_id}**

server_id = id или name (enabled). Batch → -32600; notification (без id) → 202. initialize отвечает локально: protocolVersion 2025-03-26, serverInfo ai-1c-server/0.1.0


**Параметры:**

- `server_id` (path) (обязательный): —


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `jsonrpc`: 2.0

  - `id`: 

  - `method`: tools/list|tools/call|initialize|ping|...

  - `params`: 


**Ответы:**

- `200`: Успешный ответ


**Безопасность:**

- mcpApiToken

- adminJwt


### `GET /api/mcp/{server_id}/tools`

**GET /api/mcp/{server_id}/tools**


**Параметры:**

- `server_id` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ

- `404`: not found

- `502`: not running


**Безопасность:**

- mcpApiToken

- adminJwt


## OpenCode Gateway (:9020/:9025)


### `GET /api/agent`

**GET /api/agent**


**Ответы:**

- `200`: Успешный ответ

- `409`: ответили но агентов нет

- `502`: ни один сервер не ответил


**Безопасность:**

- onecJwt

- ai1cToken


### `GET /api/bases`

**GET /api/bases**


**Ответы:**

- `200`: Ответ


### `GET /api/event`

**GET /api/event**


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


### `GET /api/fs/{server}/list`

**GET /api/fs/{server}/list**


**Параметры:**

- `server` (path) (обязательный): —

- `path` (query): ? (дефолт base_dir)


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


### `POST /api/fs/{server}/mkdir`

**POST /api/fs/{server}/mkdir**

Создаёт .keep; родители автоматически


**Параметры:**

- `server` (path) (обязательный): —

- `path` (query): *


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


### `GET /api/fs/{server}/read`

**GET /api/fs/{server}/read**

Прокси /api/experimental/fs/read; path относительно base_dir из /api/location


**Параметры:**

- `server` (path) (обязательный): —

- `path` (query): *


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


### `POST /api/fs/{server}/write`

**POST /api/fs/{server}/write**

Content-Type application/octet-stream к апстриму


**Параметры:**

- `server` (path) (обязательный): —

- `path` (query): *


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


### `POST /api/session`

**POST /api/session**


**Тело запроса:**

- Content-Type: `application/json`


**Ответы:**

- `200`: Ответ

- `401`: missing_jwt

- `403`: agent_forbidden


**Безопасность:**

- onecJwt

- ai1cToken


### `POST /api/session/{id}/prompt|wait|message`

**POST /api/session/{id}/prompt|wait|message**


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


### `GET /health`

**GET /health**


**Ответы:**

- `200`: Успешный ответ


### `POST /onec/rpc`

**POST /onec/rpc**

RLS-мост: JWT пользователя из реестра сессий


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `session_id`*: 

  - `base`: 

  - `params`: 


**Ответы:**

- `200`: Ответ


**Безопасность:**

- onecJwt

- ai1cToken


## Маршруты из кода (не в api-map.json)


### `GET /api/admin/opencode/servers/{id}/projects`

**GET /api/admin/opencode/servers/{id}/projects**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/servers/{id}/projects/{project}/config`

**GET /api/admin/opencode/servers/{id}/projects/{project}/config**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —

- `project` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `PUT /api/admin/opencode/servers/{id}/projects/{project}/config`

**PUT /api/admin/opencode/servers/{id}/projects/{project}/config**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —

- `project` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/projects/{project}/env-auth/install`

**POST /api/admin/opencode/servers/{id}/projects/{project}/env-auth/install**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —

- `project` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/projects/{project}/env-auth/uninstall`

**POST /api/admin/opencode/servers/{id}/projects/{project}/env-auth/uninstall**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —

- `project` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/restart`

**POST /api/admin/opencode/servers/{id}/restart**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/stop`

**POST /api/admin/opencode/servers/{id}/stop**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/admin/opencode/servers/{id}/up`

**POST /api/admin/opencode/servers/{id}/up**

Найден в коде: src/opencode/admin.rs


**Параметры:**

- `id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/stats/sessions`

**GET /api/admin/opencode/stats/sessions**

Найден в коде: src/opencode/stats.rs


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/admin/opencode/stats/sessions/{server_id}/{session_id}`

**GET /api/admin/opencode/stats/sessions/{server_id}/{session_id}**

Найден в коде: src/opencode/stats.rs


**Параметры:**

- `server_id` (path) (обязательный): —

- `session_id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/docs`

**GET /api/docs**

Найден в коде: src/api/mod.rs


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/mcp/{server_id}/mcp`

**GET /api/mcp/{server_id}/mcp**

Найден в коде: src/api/mod.rs


**Параметры:**

- `server_id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `POST /api/mcp/{server_id}/mcp`

**POST /api/mcp/{server_id}/mcp**

Найден в коде: src/api/mod.rs


**Параметры:**

- `server_id` (path) (обязательный): —


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/openapi.json`

**GET /api/openapi.json**

Найден в коде: src/api/mod.rs


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


### `GET /api/openapi.yaml`

**GET /api/openapi.yaml**

Найден в коде: src/api/mod.rs


**Ответы:**

- `200`: Пустой ответ


**Безопасность:**

- adminJwt


## Публичные роуты (без JWT)


### `GET /api/api-map`

**GET /api/api-map**

Публичная карта API; ?format=json → application/json


**Параметры:**

- `format` (query): json — опционально, структурированный JSON


**Ответы:**

- `200`: Ответ


### `POST /api/bug-reports`

**POST /api/bug-reports**

Вложения png/jpg/jpeg/webp/gif ≤10МБ, ≤5 шт; файлы в data/bug_reports/{id}/


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `client_id`: uuid

  - `title`: строка* (1..200)

  - `message`: текст* (≤64КБ)

  - `version`: 

  - `platform`: 

  - `hostname`: 

  - `user_name`: 

  - `attachments`: 

  - `files`: 


**Ответы:**

- `200`: Успешный ответ


### `GET /api/download`

**GET /api/download**


**Ответы:**

- `200`: Успешный ответ


### `GET /download.html`

**GET /download.html**

Страница скачивания из admin_dir


**Ответы:**

- `200`: Ответ


### `GET /icon.png`

**GET /icon.png**


**Ответы:**

- `200`: Ответ


## Публичные роуты только на gateway (:9020/:9025)


### `POST /api/auth/login`

**POST /api/auth/login**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `base`*: имя базы

  - `login`: *'

  - `password`*: 


**Ответы:**

- `200`: Успешный ответ

- `400`: bad_request

- `401`: invalid_credentials

- `403`: token_not_enabled

- `404`: base_not_found

- `423`: account_locked

- `429`: too_many_attempts

- `502`: onec_unreachable

- `503`: base_url_not_configured


### `GET /api/auth/me`

**GET /api/auth/me**


**Ответы:**

- `200`: Успешный ответ

- `401`: invalid_token


### `GET /api/mcp/{server_name}/tools`

**GET /api/mcp/{server_name}/tools**

Прокси в бэкенд через BACKEND_PORT (дефолт 9225)


**Параметры:**

- `server_name` (path) (обязательный): —


**Ответы:**

- `200`: Успешный ответ


### `GET /api/update/check`

**GET /api/update/check**

204 No Content если обновления нет или app_update_enabled выкл


**Параметры:**

- `version` (query): текущая версия клиента?

- `platform` (query): ?

- `arch` (query): ? (иначе из User-Agent)

- `channel` (query): ? (дефолт stable)


**Ответы:**

- `200`: Успешный ответ


### `GET /api/update/download/{file}`

**GET /api/update/download/{file}**

Content-Disposition: attachment; счётчик загрузок; 404 для имён с /, \, .. или с точки


**Параметры:**

- `file` (path) (обязательный): —


**Ответы:**

- `200`: Ответ


### `POST /api/update/heartbeat`

**POST /api/update/heartbeat**


**Тело запроса:**

- Content-Type: `application/json`


  Пополя:

  - `client_id`: uuid* (≤128)

  - `version`: 

  - `platform`: 

  - `hostname`: 

  - `user_name`: 


**Ответы:**

- `200`: Успешный ответ

- `400`: invalid client_id
