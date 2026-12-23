# Отчёт о выполнении: OpenAPI документация с Swagger UI

**Дата:** 2026-12-23  
**Статус:** ✅ Выполнено полностью  
**Коммиты:** `6d98e58`, `c239e72`

---

## Пункты плана

### 1. ✅ Спецификация OpenAPI 3.1 (`docs/openapi.yaml`)
- **Размер:** 165 KB
- **Пути:** 172
- **Операции:** 226
- **Теги:** 21 раздел (публичные, MCP-шлюз, Admin-*, OpenCode Admin/Gateway)
- **SecuritySchemes:** 4 (adminJwt, mcpApiToken, onecJwt, ai1cToken)
- **Валидация:** Redocly CLI — успешно (2 предупреждения о неиспользуемых правилах, не критично)

### 2. ✅ Генерация JSON (`openapi.json`)
- **Размер:** 249 KB
- **Формат:** OpenAPI 3.1.0
- **Вшивание:** через `include_str!("../../openapi.json")` в `src/api/mod.rs`

### 3. ✅ Markdown (`API_MAP.md`)
- **Размер:** 68 KB, 5414 строк
- **Генерация:** из OpenAPI спецификации скриптом `scripts/docs/generate_markdown.py`
- **Содержание:** все 226 операций сгруппированы по 21 тегу, с параметрами, telами запросов, ответами и RBAC-секциями

### 4. ✅ Swagger UI ассеты (`assets/docs/`)
- **swagger-ui-bundle.js:** 1.4 MB (JS bundle)
- **swagger-ui-standalone-preset.js:** 226 KB (preset для StandaloneLayout)
- **swagger-ui.css:** 149 KB (стили)
- **swagger-ui.html:** 1.6 KB (HTML-страница с подключением к `/api/openapi.json`)
- **Версия:** Swagger UI 5.10.3
- **Вшивание:** через `include_bytes!` в `src/api/mod.rs`

### 5. ✅ Rust обработчики (`src/api/mod.rs`)
**Новые эндпоинты:**
- `GET /api/docs` → HTML Swagger UI (`text/html`)
- `GET /api/openapi.json` → спецификация JSON (`application/json`)
- `GET /api/openapi.yaml` → спецификация YAML (`application/yaml`)
- `GET /assets/docs/swagger-ui.css` → CSS (`text/css`)
- `GET /assets/docs/swagger-ui-bundle.js` → JS bundle (`application/javascript`)
- `GET /assets/docs/swagger-ui-standalone-preset.js` → JS preset (`application/javascript`)

**Совместимость:**
- `GET /api/api-map` → markdown (как раньше)
- `GET /api/api-map?format=json` → OpenAPI JSON (алиас на `/api/openapi.json`)

### 6. ✅ Белый список публичных путей (`src/auth/mod.rs`)
Добавлены в `bearer_auth` middleware (без JWT):
- `/api/docs`
- `/api/openapi.json`
- `/api/openapi.yaml`
- `/assets/docs/*` (статические ассеты Swagger UI)

### 7. ✅ Скрипты генерации (`scripts/docs/`)
- **`extract_routes.py`:** извлекает инвентарь маршрутов из Rust-кода (143 статических `.route()` + gateway fallback)
- **`generate_openapi.py`:** генерирует `docs/openapi.yaml` + `openapi.json` из `api-map.json` + инвентаря кода
- **`generate_markdown.py`:** генерирует `API_MAP.md` из OpenAPI спецификации

### 8. ✅ Валидация
- **Redocly CLI:** успешно (2 предупреждения о неиспользуемых правилах в `redocly.yaml`)
- **JSON валиден:** 172 paths, 226 operations
- **YAML валиден:** синхронизирован с JSON

### 9. ✅ Сборка проекта
- **Бинарник:** 22 MB (`target/x86_64-unknown-linux-gnu/release/ai-1c-server`)
- **Время сборки:** ~35 секунд (инкрементальная)
- **Предупреждения:** только существующие (unused imports, не от наших правок)

### 10. ✅ Проверка на dev-сервере (:9225)
**Все эндпоинты работают:**
```
/api/docs → 200
/api/openapi.json → 200
/api/openapi.yaml → 200
/api/api-map → 200
/assets/docs/swagger-ui.css → 200
/assets/docs/swagger-ui-bundle.js → 200
/assets/docs/swagger-ui-standalone-preset.js → 200
```

**Совместимость сохранена:**
- `/api/admin/users` (без токена) → 401 ✓
- `/api/bases` (публичный) → 200 ✓

### 11. ✅ Документация обновлена
- **`API.md`:** добавлен раздел про OpenAPI эндпоинты, обновлена таблица авторизации
- **`AGENTS.md`:** описание OpenAPI спецификации, инструкция по перегенерации

### 12. ✅ Коммиты и push
- **`6d98e58`:** feat: OpenAPI 3.1 документация с Swagger UI (14 файлов, +22050 строк)
- **`c239e72`:** docs: обновить API.md и AGENTS.md для OpenAPI документации
- **Hook:** автоматически запушено в GitHub + бэкап создан

---

## Итоговая статистика

| Компонент | Значение |
|---|---|
| Пути в OpenAPI | 172 |
| Операции | 226 |
| Разделы (теги) | 21 |
| SecuritySchemes | 4 |
| Строк markdown | 5414 |
| Размер Swagger UI | ~1.8 MB (вшит в бинарник) |
|новых эндпоинтов | 6 |
| Скриптов генерации | 3 |

---

## Как использовать

### Открыть Swagger UI в браузере
```bash
open http://localhost:9225/api/docs
# или на проде:
open http://localhost:9224/api/docs
```

### Скачать спецификацию
```bash
curl -s http://localhost:9225/api/openapi.json | python3 -m json.tool
curl -s http://localhost:9225/api/openapi.yaml > openapi.yaml
```

### Перегенерировать документацию при изменении маршрутов
```bash
python3 scripts/docs/extract_routes.py > /tmp/opencode/routes_inventory.json
python3 scripts/docs/generate_openapi.py      # → docs/openapi.yaml + openapi.json
python3 scripts/docs/generate_markdown.py     # → API_MAP.md
cargo build --release --target x86_64-unknown-linux-gnu
```

---

## Следующие шаги (опционально)

1. **Выкатка на прод** — после явного подтверждения пользователя:
   ```bash
   ./scripts/deploy.sh
   ```

2. **Улучшение спецификации** (не блокирующие):
   - Добавить `operationId` для всех операций (сейчас предупреждения Redocly)
   - Расширить `components.schemas` для частых сущностей (McpServer, Skill, User и т.д.)
   - Добавить примеры запросов/ответов в `examples` вместо `example`

3. **CI/CD интеграция:**
   - Валидация OpenAPI при каждом коммите (`redocly lint docs/openapi.yaml`)
   - Автоматическая перегенерация markdown при изменении маршрутов

---

**Все пункты плана выполнены успешно.** 🎉