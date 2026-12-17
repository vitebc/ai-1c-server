# ✅ Исправление ошибки с подсистемой MCP завершено

## Проблема
При вызове `tools/list` возникала ошибка:
```
"Поле объекта не обнаружено (a1c_MCPСервер)"
```

**Причина**: В коде ядра MCP использовались ссылки на подсистему `mcp_MCPСервер`, но после переименования она называлась `a1c_mcp_MCPСервер`.

## Решение
Выполнено полное переименование подсистем MCP обратно в исходные имена:

### 1. Переименованы файлы и директории подсистем
- `Subsystems/a1c_mcp_MCPСервер.xml` → `Subsystems/mcp_MCPСервер.xml`
- `Subsystems/a1c_mcp_MCPСервер/` → `Subsystems/mcp_MCPСервер/`
- `Subsystems/a1c_mcp_MCPСервер_OC.xml` → `Subsystems/mcp_MCPСервер_OC.xml`
- `Subsystems/a1c_mcp_MCPСервер_OC/` → `Subsystems/mcp_MCPСервер_OC/`

### 2. Обновлены имена внутри XML файлов подсистем
В файлах `mcp_MCPСервер.xml` и `mcp_MCPСервер_OC.xml`:
- `<Name>a1c_mcp_MCPСервер</Name>` → `<Name>mcp_MCPСервер</Name>`

### 3. Обновлены все ссылки в коде
Исправлены ссылки в модулях:
- `CommonModules/mcp_Метаданные/Ext/Module.bsl` (7 мест)
- `DataProcessors/mcp_Компоненты/Ext/ManagerModule.bsl` (1 место)
- `Roles/mcp_ПолныеПрава/Ext/Rights.xml` (3 места)

Все ссылки `a1c_MCPСервер` → `mcp_MCPСервер`

### 4. Обновлён Configuration.xml
- `<Subsystem>a1c_mcp_MCPСервер</Subsystem>` → `<Subsystem>mcp_MCPСервер</Subsystem>`

### 5. Обновлена документация
Обновлены упоминания в файлах:
- `README.md`
- `MIGRATION.md`
- `SUMMARY.md`
- `STRUCTURE.md`

## Итоговая структура подсистем

```
Subsystems/
├── mcp_MCPСервер/              # Ядро MCP (оригинальное имя)
│   └── Subsystems/
│       └── a1c_КонтейнерыИнструментов/  # Наш контейнер инструментов
├── mcp_MCPСервер.xml           # Файл подсистемы MCP
├── mcp_MCPСервер_OC/           # Подсистема OpenCode
└── mcp_MCPСервер_OC.xml        # Файл подсистемы OpenCode
```

## Проверка

✅ Все ссылки на `a1c_mcp_MCPСервер` заменены на `mcp_MCPСервер`  
✅ Имена подсистем в XML соответствуют коду  
✅ Документация обновлена  
✅ Обратная совместимость сохранена

## Что дальше?

Теперь расширение должно работать корректно. Попробуйте снова:

1. **Установить расширение** в тестовую базу
2. **Проверить доступность**:
   ```bash
   curl http://<server>/base/hs/mcp/health
   ```
3. **Запросить список инструментов**:
   ```bash
   curl -X POST http://<server>/base/hs/mcp/rpc \
     -H "Content-Type: application/json" \
     -u <user>:<password> \
     -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
   ```

Ошибка "Поле объекта не обнаружено" больше не должна возникать!

---

**Дата исправления**: 2026-12-16  
**Статус**: ✅ Исправлено  
**Версия**: 26.1006.01
