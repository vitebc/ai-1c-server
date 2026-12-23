#!/usr/bin/env python3
"""Генерирует OpenAPI 3.1 спецификацию из api-map.json + инвентаря кода.

Читает:
  - api-map.json (существующая карта маршрутов)
  - /tmp/opencode/routes_inventory.json (инвентарь из Rust-кода)

Пишет:
  - docs/openapi.yaml (канонический файл)
  - openapi.json (сгенерированный JSON для вшивания в бинарник)

Использует PyYAML для генерации YAML.
"""
import json
import sys
from pathlib import Path
from datetime import date

try:
    import yaml
except ImportError:
    print("ERROR: PyYAML not installed. Run: pip install pyyaml", file=sys.stderr)
    sys.exit(1)

ROOT = Path(__file__).resolve().parents[2]
API_MAP = ROOT / "api-map.json"
ROUTES_INV = Path("/tmp/opencode/routes_inventory.json")
DOCS_DIR = ROOT / "docs"
OPENAPI_YAML = DOCS_DIR / "openapi.yaml"
OPENAPI_JSON = ROOT / "openapi.json"

# Загружаем данные
with open(API_MAP, encoding="utf-8") as f:
    api_map = json.load(f)

try:
    with open(ROUTES_INV, encoding="utf-8") as f:
        routes_inv = json.load(f)
except FileNotFoundError:
    routes_inv = []
    print("WARNING: routes_inventory.json not found, using api-map only", file=sys.stderr)


def norm_path(p: str) -> str:
    """Нормализует путь для сравнения: {server_id} -> {id}."""
    import re
    return re.sub(r'\{[^}]+\}', '{}', p)


# Собираем все маршруты из api-map.json
all_routes = []
for section in api_map["sections"]:
    for r in section["routes"]:
        all_routes.append({
            "section_id": section["id"],
            "section_title": section["title"],
            "method": r.get("method", "?"),
            "path": r.get("path", "?"),
            "auth": r.get("auth", "admin"),
            "note": r.get("note", ""),
            "body": r.get("body"),
            "query": r.get("query"),
            "response_example": r.get("response_example"),
            "errors": r.get("errors", []),
            "alias": r.get("alias"),
            "where": r.get("where"),
            "section_rbac": r.get("section", ""),
        })

# Добавляем маршруты из кода, которых нет в api-map.json
code_paths = set()
for r in all_routes:
    for m in r["method"].split("|"):
        code_paths.add((m.strip(), norm_path(r["path"])))

missing_from_apimap = []
for r in routes_inv:
    for m in r["methods"]:
        if m == "ANY":
            continue
        key = (m, norm_path(r["path"]))
        if key not in code_paths:
            missing_from_apimap.append({
                "section_id": "code_only",
                "section_title": "Маршруты из кода (не в api-map.json)",
                "method": m,
                "path": r["path"],
                "auth": "admin",
                "note": f"Найден в коде: {r['file']}",
                "body": None,
                "query": None,
                "response_example": None,
                "errors": [],
                "alias": None,
                "where": None,
                "section_rbac": "",
            })

all_routes.extend(missing_from_apimap)

print(f"Total routes: {len(all_routes)}")
print(f"  from api-map.json: {len(all_routes) - len(missing_from_apimap)}")
print(f"  from code only: {len(missing_from_apimap)}")

# Группируем по section_id
sections = {}
for r in all_routes:
    sid = r["section_id"]
    if sid not in sections:
        sections[sid] = {
            "id": sid,
            "title": r["section_title"],
            "routes": [],
        }
    sections[sid]["routes"].append(r)

# Генерируем OpenAPI 3.1
openapi = {
    "openapi": "3.1.0",
    "info": {
        "title": "AI 1C Server API",
        "version": "1.0.0",
        "description": api_map["meta"]["note"],
        "contact": {
            "name": "AI 1C Server",
        },
    },
    "servers": [
        {
            "url": "http://localhost:9224",
            "description": "Prod (основной сервер + админка)",
        },
        {
            "url": "http://localhost:9020",
            "description": "OpenCode Gateway (prod)",
        },
    ],
    "tags": [],
    "paths": {},
    "components": {
        "securitySchemes": {
            "adminJwt": {
                "type": "http",
                "scheme": "bearer",
                "description": "JWT админки (логин/пароль, 12ч/7дн)",
            },
            "mcpApiToken": {
                "type": "apiKey",
                "in": "header",
                "name": "Authorization",
                "description": "API-токен для MCP-шлюза (при auth_required=1)",
            },
            "onecJwt": {
                "type": "http",
                "scheme": "bearer",
                "description": "JWT пользователя 1С (OpenCode Gateway, aud=mcp)",
            },
            "ai1cToken": {
                "type": "apiKey",
                "in": "header",
                "name": "X-AI1C-Token",
                "description": "Токен AI-1C приложения (OpenCode Gateway)",
            },
        },
        "schemas": {},
        "responses": {},
    },
}

# Теги из разделов
for sid, sec in sections.items():
    openapi["tags"].append({
        "name": sec["title"],
        "description": f"Раздел: {sec['title']}",
    })


def parse_errors(errors_list):
    """Парсит список ошибок в dict {code: description}."""
    result = {}
    for e in errors_list:
        if isinstance(e, str) and ":" in e:
            code, desc = e.split(":", 1)
            result[code.strip()] = desc.strip()
        elif isinstance(e, str):
            # просто код
            import re
            m = re.match(r'^(\d{3})\s+(.+)$', e)
            if m:
                result[m.group(1)] = m.group(2)
    return result


def make_response_example(example):
    """Превращает пример ответа в OpenAPI schema/example."""
    if example is None:
        return {"description": "Пустой ответ"}
    if isinstance(example, str):
        return {
            "description": "Ответ",
            "content": {
                "text/plain": {
                    "example": example,
                }
            }
        }
    # JSON объект/массив
    return {
        "description": "Успешный ответ",
        "content": {
            "application/json": {
                "example": example,
            }
        }
    }


def make_request_body(body_spec):
    """Генерирует requestBody из спецификации тела."""
    if body_spec is None:
        return None
    
    if isinstance(body_spec, str):
        # текстовое описание
        return {
            "required": True,
            "content": {
                "application/json": {
                    "schema": {
                        "type": "object",
                        "description": body_spec,
                    }
                }
            }
        }
    
    if isinstance(body_spec, dict):
        # объект с полями
        properties = {}
        required = []
        for key, val in body_spec.items():
            if isinstance(val, str):
                # "поле*" — обязательное, "?" — опциональное
                if val.endswith("*"):
                    required.append(key)
                    desc = val[:-1]
                elif val.endswith("?"):
                    desc = val[:-1]
                else:
                    desc = val
                properties[key] = {"type": "string", "description": desc}
            elif isinstance(val, list):
                properties[key] = {"type": "array", "items": {"type": "string"}}
            elif isinstance(val, dict):
                properties[key] = {"type": "object"}
            else:
                properties[key] = {}
        
        schema = {
            "type": "object",
            "properties": properties,
        }
        if required:
            schema["required"] = required
        
        return {
            "required": True,
            "content": {
                "application/json": {
                    "schema": schema,
                }
            }
        }
    
    return None


def make_parameters(query_spec, path):
    """Генерирует параметры из query и path."""
    params = []
    
    # Path параметры из {xxx}
    import re
    for m in re.finditer(r'\{([^}]+)\}', path):
        params.append({
            "name": m.group(1),
            "in": "path",
            "required": True,
            "schema": {"type": "string"},
        })
    
    # Query параметры
    if query_spec and isinstance(query_spec, dict):
        for qname, qdesc in query_spec.items():
            params.append({
                "name": qname,
                "in": "query",
                "required": False,
                "schema": {"type": "string"},
                "description": qdesc if isinstance(qdesc, str) else str(qdesc),
            })
    
    return params


# Генерируем paths
for sid, sec in sections.items():
    for r in sec["routes"]:
        method = r["method"].lower()
        path = r["path"]
        
        # OpenAPI не поддерживает "GET|HEAD" — разделяем
        if "|" in method:
            methods = method.split("|")
        else:
            methods = [method]
        
        for m in methods:
            m = m.strip()
            if not m or m == "?":
                continue
            
            path_item = openapi["paths"].setdefault(path, {})
            
            # Генерируем operationId из path+method
            op_id = f"{m}_{path.replace('/', '_').replace('{', '').replace('}', '').replace('-', '_')}"
            
            operation = {
                "tags": [sec["title"]],
                "summary": f"{m.upper()} {path}",
                "operationId": op_id,
            }
            
            # Описание из note
            if r["note"]:
                operation["description"] = r["note"]
            
            # Параметры
            params = make_parameters(r["query"], path)
            if params:
                operation["parameters"] = params
            
            # Тело запроса
            if m in ["post", "put", "patch"]:
                req_body = make_request_body(r["body"])
                if req_body:
                    operation["requestBody"] = req_body
            
            # Ответы
            responses = {}
            
            # Успешный ответ
            resp_example = make_response_example(r["response_example"])
            responses["200"] = resp_example
            
            # Ошибки
            error_map = parse_errors(r["errors"])
            for code, desc in error_map.items():
                responses[code] = {
                    "description": desc,
                    "content": {
                        "application/json": {
                            "example": {"error": desc},
                        }
                    }
                }
            
            operation["responses"] = responses
            
            # Безопасность
            if r["auth"] == "public":
                operation["security"] = []
            else:
                # admin или mcp_gateway — добавляем securitySchemes
                if sid.startswith("admin_"):
                    operation["security"] = [{"adminJwt": []}]
                elif sid == "mcp_gateway":
                    operation["security"] = [{"mcpApiToken": []}, {"adminJwt": []}]
                elif sid in ["opencode_gateway", "gateway_public"]:
                    operation["security"] = [{"onecJwt": []}, {"ai1cToken": []}]
                else:
                    operation["security"] = [{"adminJwt": []}]
            
            # Расширения
            if r.get("section_rbac"):
                operation["x-rbac-section"] = r["section_rbac"]
            
            path_item[m] = operation

# Сохраняем YAML
DOCS_DIR.mkdir(exist_ok=True)
with open(OPENAPI_YAML, "w", encoding="utf-8") as f:
    yaml.dump(openapi, f, allow_unicode=True, default_flow_style=False, sort_keys=False, width=120)

print(f"✓ Generated {OPENAPI_YAML}")

# Сохраняем JSON
with open(OPENAPI_JSON, "w", encoding="utf-8") as f:
    json.dump(openapi, f, ensure_ascii=False, indent=2)

print(f"✓ Generated {OPENAPI_JSON}")
print(f"\nStats:")
print(f"  Paths: {len(openapi['paths'])}")
print(f"  Tags: {len(openapi['tags'])}")
print(f"  Operations: {sum(len(p) for p in openapi['paths'].values())}")