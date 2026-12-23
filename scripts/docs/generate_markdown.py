#!/usr/bin/env python3
"""Генерирует API_MAP.md из OpenAPI 3.1 спецификации.

Читает openapi.json и создаёт markdown-документацию с разделами по тегам.
"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OPENAPI_JSON = ROOT / "openapi.json"
API_MAP_MD = ROOT / "API_MAP.md"

with open(OPENAPI_JSON, encoding="utf-8") as f:
    spec = json.load(f)

lines = []
lines.append("# API Map — AI 1C Server (OpenAPI 3.1)\n")
lines.append(f"**Версия:** {spec['info']['version']}\n")
lines.append(f"**Описание:** {spec['info']['description']}\n")
lines.append("\n## Серверы\n")
for server in spec.get("servers", []):
    lines.append(f"- **{server['url']}** — {server['description']}\n")

lines.append("\n## Разделы\n")
for tag in spec.get("tags", []):
    lines.append(f"### {tag['name']}\n")
    if tag.get("description"):
        lines.append(f"{tag['description']}\n")

lines.append("\n---\n")

# Группируем operations по тегам
operations_by_tag = {}
for path, methods in spec["paths"].items():
    for method, op in methods.items():
        if method not in ["get", "post", "put", "delete", "patch"]:
            continue
        tags = op.get("tags", ["Other"])
        for tag in tags:
            if tag not in operations_by_tag:
                operations_by_tag[tag] = []
            operations_by_tag[tag].append({
                "path": path,
                "method": method.upper(),
                "operation": op,
            })

# Выводим operations по тегам
for tag_name in sorted(operations_by_tag.keys()):
    ops = operations_by_tag[tag_name]
    
    lines.append(f"\n## {tag_name}\n")
    
    for item in sorted(ops, key=lambda x: (x["path"], x["method"])):
        path = item["path"]
        method = item["method"]
        op = item["operation"]
        
        lines.append(f"\n### `{method} {path}`\n")
        
        if op.get("summary"):
            lines.append(f"**{op['summary']}**\n")
        
        if op.get("description"):
            lines.append(f"{op['description']}\n")
        
        # Параметры
        params = op.get("parameters", [])
        if params:
            lines.append("\n**Параметры:**\n")
            for param in params:
                required = " (обязательный)" if param.get("required") else ""
                lines.append(f"- `{param['name']}` ({param['in']}){required}: {param.get('description', '—')}\n")
        
        # Тело запроса
        if "requestBody" in op:
            rb = op["requestBody"]
            lines.append("\n**Тело запроса:**\n")
            if "content" in rb:
                for content_type, media in rb["content"].items():
                    lines.append(f"- Content-Type: `{content_type}`\n")
                    if "schema" in media:
                        schema = media["schema"]
                        if "properties" in schema:
                            lines.append("\n  Пополя:\n")
                            required_fields = schema.get("required", [])
                            for field_name, field_schema in schema["properties"].items():
                                req_mark = "*" if field_name in required_fields else ""
                                desc = field_schema.get("description", "")
                                lines.append(f"  - `{field_name}`{req_mark}: {desc}\n")
        
        # Ответы
        responses = op.get("responses", {})
        if responses:
            lines.append("\n**Ответы:**\n")
            for code, resp in sorted(responses.items()):
                desc = resp.get("description", "")
                lines.append(f"- `{code}`: {desc}\n")
        
        # Безопасность
        security = op.get("security", [])
        if security:
            lines.append("\n**Безопасность:**\n")
            for sec in security:
                for scheme_name in sec.keys():
                    lines.append(f"- {scheme_name}\n")
        
        # RBAC секция
        if "x-rbac-section" in op:
            lines.append(f"\n**RBAC секция:** `{op['x-rbac-section']}`\n")

# Пишем файл
with open(API_MAP_MD, "w", encoding="utf-8") as f:
    f.write("\n".join(lines))

print(f"✓ Generated {API_MAP_MD}")
print(f"  Lines: {len(lines)}")
print(f"  Tags: {len(operations_by_tag)}")
print(f"  Operations: {sum(len(ops) for ops in operations_by_tag.values())}")