#!/usr/bin/env python3
"""Извлекает инвентарь HTTP-маршрутов из Rust-кода (axum Router).

Парсит .route("path", <handlers>) с балансировкой скобок, извлекает HTTP-методы
из хвоста (get/post/put/delete/patch/head/options/any), резолвит nest-префиксы.

Печатает JSON: [{path, methods:[...], file}]. Источник истины для сверки со
спецификацией OpenAPI.
"""
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "src"

METHODS = {"get", "post", "put", "delete", "patch", "head", "options", "any"}


def find_matching_paren(s: str, open_idx: int) -> int:
    """Индекс закрывающей скобки, парной открывающей s[open_idx]=='('."""
    depth = 0
    i = open_idx
    in_str = False
    esc = False
    while i < len(s):
        c = s[i]
        if in_str:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
        else:
            if c == '"':
                in_str = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    return i
        i += 1
    return -1


def extract_route_calls(text: str):
    """Генератор (path, handlers_tail) для каждого .route("...") в тексте."""
    for m in re.finditer(r'\.route\(\s*"', text):
        # открывающая скобка route(
        paren_open = text.index("(", m.start())
        # строковый литерал пути
        str_start = text.index('"', paren_open)
        i = str_start + 1
        path_chars = []
        while i < len(text):
            c = text[i]
            if c == "\\":
                path_chars.append(text[i:i+2])
                i += 2
                continue
            if c == '"':
                break
            path_chars.append(c)
            i += 1
        path = "".join(path_chars)
        # запятая после строки, затем хвост до парной )
        after_str = i + 1
        comma = text.find(",", after_str)
        if comma == -1:
            continue
        close = find_matching_paren(text, paren_open)
        if close == -1:
            continue
        tail = text[comma + 1 : close]
        yield path, tail


def methods_from_tail(tail: str):
    """Извлекает HTTP-методы из хвоста .route(...)."""
    methods = set()
    # axum::routing::get(...) или просто get(...)
    for meth in re.finditer(r'\b(' + "|".join(METHODS) + r')\s*\(', tail):
        methods.add(meth.group(1).upper())
    return sorted(methods)


def parse_file_routes(path: Path, prefix: str = "", skip_paths=None):
    """Извлекает маршруты из файла с учётом префикса."""
    text = path.read_text(encoding="utf-8", errors="replace")
    routes = []
    for raw_path, tail in extract_route_calls(text):
        if skip_paths and raw_path in skip_paths:
            continue
        methods = methods_from_tail(tail)
        full_path = prefix + raw_path
        routes.append({
            "path": full_path,
            "methods": methods,
            "file": str(path.relative_to(ROOT)),
        })
    return routes


def main():
    all_routes = []

    # 1. Основной сервер (src/api/mod.rs) — корень
    for r in parse_file_routes(SRC / "api" / "mod.rs"):
        all_routes.append(r)

    # 2. Admin (src/api/admin/mod.rs) — префикс /api/admin, пропускаем nest("/opencode")
    for r in parse_file_routes(
        SRC / "api" / "admin" / "mod.rs",
        prefix="/api/admin",
        skip_paths={"/opencode"},
    ):
        all_routes.append(r)

    # 3. OpenCode admin (src/opencode/admin.rs) — префикс /api/admin/opencode
    for r in parse_file_routes(SRC / "opencode" / "admin.rs", prefix="/api/admin/opencode"):
        all_routes.append(r)

    # 3b. OpenCode stats (src/opencode/stats.rs) — merge в admin.rs, тот же префикс
    stats = SRC / "opencode" / "stats.rs"
    if stats.exists():
        for r in parse_file_routes(stats, prefix="/api/admin/opencode"):
            all_routes.append(r)

    # 4. OpenCode gateway (src/opencode/gateway.rs) — пути шлюза :9020
    gw = SRC / "opencode" / "gateway.rs"
    if gw.exists():
        for r in parse_file_routes(gw):
            all_routes.append({**r, "_gateway": True})

    # 5. OpenCode fs (src/opencode/fs.rs) — пути шлюза
    fs = SRC / "opencode" / "fs.rs"
    if fs.exists():
        for r in parse_file_routes(fs):
            all_routes.append({**r, "_gateway": True})

    # Дедупликация по (path, methods)
    seen = {}
    for r in all_routes:
        key = (r["path"], tuple(r["methods"]))
        if key not in seen:
            seen[key] = r

    result = sorted(seen.values(), key=lambda x: x["path"])
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()