/**
 * mcp-env-auth — подставляет заголовки MCP-серверам из .env файла проекта.
 *
 * Проблема: OpenCode резолвит `{env:VAR}` в конфиге ДО загрузки плагинов и не
 * читает `.env` проекта в process.env, поэтому токен из `.env` до MCP-сервера
 * не доезжает (401). Этот плагин закрывает дыру:
 *
 *   1. читает env-файл(ы) из директории текущей локации (`ctx.location.directory`);
 *   2. резолвит плейсхолдеры `${VAR}` в значениях заголовков, заданных в опциях;
 *   3. проставляет заголовки в конфиг MCP-серверов через `ctx.mcp.transform()`;
 *   4. при изменении env-файла перечитывает его и вызывает `ctx.mcp.reload()`.
 *
 * Опции (в объектной форме записи `plugins` в opencode.jsonc, либо sidecar-файл
 * `config.json` рядом с этим сервером — options имеют приоритет):
 * {
 *   "envFile": ".env",                         // по умолчанию; относительный — от корня проекта, абсолютный — как есть
 *   "onMissing": "warn" | "disable" | "ignore",// поведение при отсутствующих переменных (по умолчанию "warn")
 *   "watch": true,                             // следить за env-файлами и перезапускать MCP при изменении
 *   "servers": {
 *     "<имя MCP-сервера из конфига>": {
 *       "headers": {                           // значения могут содержать ${VAR}
 *         "Authorization": "Bearer ${AI1C_TOKEN}"
 *       },
 *       "envFile": ".env"                      // необязательный override для конкретного сервера
 *     }
 *   }
 * }
 *
 * Диагностика: каждый инстанс дописывает JSON-строки в `diag.log` рядом с этим
 * файлом (никогда не логирует значения заголовков — только имена и длины).
 */

import * as fs from "node:fs"
import * as path from "node:path"
import { fileURLToPath } from "node:url"

// --- константы ---------------------------------------------------------------

const PLUGIN_DIR: string = (() => {
  try {
    return path.dirname(fileURLToPath(import.meta.url))
  } catch {
    return process.cwd()
  }
})()

const DIAG_FILE = path.join(PLUGIN_DIR, "diag.log")
const SIDECAR_CONFIG = path.join(PLUGIN_DIR, "config.json")
const PLACEHOLDER = /\$\{([A-Za-z_][A-Za-z0-9_]*)\}/g
const DIAG_MAX_BYTES = 512 * 1024

// --- типы (минимальные, рантайм шире установленных @opencode-ai/plugin) -----

type ServerSpec = {
  headers?: Record<string, string>
  envFile?: string
}

type Options = {
  envFile?: string
  onMissing?: "warn" | "disable" | "ignore"
  watch?: boolean
  servers?: Record<string, ServerSpec>
}

// --- диагностика --------------------------------------------------------------

function diag(entry: Record<string, unknown>): void {
  const line = JSON.stringify({ time: new Date().toISOString(), ...entry }) + "\n"
  try {
    console.log(`[mcp-env-auth] ${line.trim()}`)
  } catch {}
  try {
    let data = ""
    try {
      data = fs.readFileSync(DIAG_FILE, "utf8")
    } catch {}
    if (data.length > DIAG_MAX_BYTES) data = "" // ротация
    fs.writeFileSync(DIAG_FILE, data + line)
  } catch {}
}

/** Заменяет все `<redacted:len>` на маскировку значений заголовков. */
function redactConfig(config: unknown): unknown {
  if (!config || typeof config !== "object") return config
  const out: Record<string, unknown> = { ...(config as Record<string, unknown>) }
  const headers = out.headers
  if (headers && typeof headers === "object") {
    const masked: Record<string, string> = {}
    for (const [k, v] of Object.entries(headers as Record<string, unknown>)) {
      masked[k] = `<redacted:${String(v ?? "").length}>`
    }
    out.headers = masked
  }
  return out
}

// --- парсинг .env ---------------------------------------------------------------

/**
 * Разбирает содержимое .env-файла: комментарии, пустые строки, `export KEY=...`,
 * кавычки (одинарные/двойные — снимаются, экранирование не обрабатывается),
 * инлайн-комментарии у незакавленных значений (`KEY=value  # comment`).
 */
export function parseEnv(content: string): Record<string, string> {
  const vars: Record<string, string> = {}
  if (content.charCodeAt(0) === 0xfeff) content = content.slice(1) // BOM
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim()
    if (!line || line.startsWith("#")) continue
    const eq = line.indexOf("=")
    if (eq <= 0) continue
    let key = line.slice(0, eq).trim()
    if (key.startsWith("export ")) key = key.slice("export ".length).trim()
    if (!/^[A-Za-z_][A-Za-z0-9_.]*$/.test(key)) continue
    let value = line.slice(eq + 1).trim()
    const quote = value[0]
    if ((quote === '"' || quote === "'") && value.length >= 2 && value[value.length - 1] === quote) {
      value = value.slice(1, -1)
    } else {
      // незакаленное значение: отрезаем инлайн-комментарий (пробел + #)
      value = value.replace(/\s+#.*$/, "")
    }
    vars[key] = value
  }
  return vars
}

// --- резолв плейсхолдеров --------------------------------------------------------

function resolveTemplate(
  template: string,
  vars: Record<string, string>,
  missing: string[],
): string {
  return template.replace(PLACEHOLDER, (_match, varName: string) => {
    const value = vars[varName]
    if (typeof value === "string" && value !== "") return value
    if (!missing.includes(varName)) missing.push(varName)
    return _match
  })
}

// --- загрузка опций ---------------------------------------------------------------

function loadSidecar(): Options | null {
  try {
    if (!fs.existsSync(SIDECAR_CONFIG)) return null
    return JSON.parse(fs.readFileSync(SIDECAR_CONFIG, "utf8")) as Options
  } catch (e) {
    diag({ event: "sidecar-error", error: String(e) })
    return null
  }
}

function hasContent(options: unknown): boolean {
  return !!options && typeof options === "object" && Object.keys(options as object).length > 0
}

// --- setup --------------------------------------------------------------------------

export default {
  id: "mcp-env-auth",

  async setup(ctx: any): Promise<(() => void) | void> {
    const dir: string = ctx?.location?.directory ?? process.cwd()
    const ctxOptions = (ctx?.options ?? {}) as Options
    const sidecar = loadSidecar()

    // Опции из конфига приоритетнее sidecar; если в контексте ничего нет — берём sidecar.
    const options: Options = hasContent(ctxOptions) ? ctxOptions : (sidecar ?? {})
    const optionsSource = hasContent(ctxOptions) ? "ctx.options" : sidecar ? "sidecar" : "none"

    const globalEnvFile = options.envFile ?? ".env"
    const onMissing = options.onMissing ?? "warn"
    const serverSpecs: Record<string, ServerSpec> = options.servers ?? {}

    diag({
      event: "setup",
      location: dir,
      optionsSource,
      ctxKeys: Object.keys(ctx ?? {}),
      hasMcp: !!ctx?.mcp,
      mcpKeys: ctx?.mcp ? Object.keys(ctx.mcp) : null,
      servers: Object.keys(serverSpecs),
      envFile: globalEnvFile,
      onMissing,
      watch: options.watch === true,
    })

    if (!ctx?.mcp?.transform) {
      diag({ event: "no-mcp-domain", location: dir })
      return
    }

    // --- перечисляем env-файлы и кэшируем их содержимое -------------------------
    const resolveEnvPath = (envFile: string): string =>
      path.isAbsolute(envFile) ? envFile : path.join(dir, envFile)

    const resolvedFiles: string[] = []
    for (const spec of Object.values(serverSpecs)) {
      const file = resolveEnvPath(spec.envFile ?? globalEnvFile)
      if (!resolvedFiles.includes(file)) resolvedFiles.push(file)
    }

    let varsByFile: Record<string, Record<string, string>> = {}
    let rawByFile: Record<string, string> = {}

    /** Перечитывает env-файлы; возвращает true, если что-то изменилось (после первой загрузки). */
    const refresh = (): boolean => {
      let changed = false
      for (const file of resolvedFiles) {
        let raw = ""
        try {
          raw = fs.readFileSync(file, "utf8")
        } catch {}
        const first = !(file in rawByFile)
        if (first || rawByFile[file] !== raw) {
          rawByFile[file] = raw
          varsByFile[file] = parseEnv(raw)
          if (!first) changed = true
        }
      }
      return changed
    }
    refresh()

    // --- transform: вставка заголовков ------------------------------------------
    let dumped = false
    try {
      await ctx.mcp.transform((editor: any) => {
        if (!dumped) {
          dumped = true
          try {
            const listed = editor.list() as Array<[string, unknown]>
            diag({
              event: "transform-dump",
              location: dir,
              servers: listed.map(([name, config]) => ({ name, config: redactConfig(config) })),
            })
          } catch (e) {
            diag({ event: "transform-dump-error", error: String(e) })
          }
        }

        for (const [name, spec] of Object.entries(serverSpecs)) {
          let existing: unknown
          try {
            existing = editor.get(name)
          } catch {
            existing = undefined
          }
          if (existing === undefined || existing === null) {
            diag({ event: "server-not-found", server: name, location: dir })
            continue
          }

          const file = resolveEnvPath(spec.envFile ?? globalEnvFile)
          const vars = varsByFile[file] ?? {}
          const headersIn = spec.headers ?? {}
          const resolvedHeaders: Record<string, string> = {}
          const missing: string[] = []
          for (const [headerName, template] of Object.entries(headersIn)) {
            resolvedHeaders[headerName] = resolveTemplate(String(template), vars, missing)
          }

          if (missing.length > 0) {
            if (onMissing === "disable") {
              try {
                editor.update(name, (server: any) => {
                  server.enabled = false
                  server.disabled = true
                })
                diag({ event: "server-disabled", server: name, missing, envFile: file, location: dir })
              } catch (e) {
                diag({ event: "disable-error", server: name, error: String(e) })
              }
            } else if (onMissing === "warn") {
              diag({ event: "missing-vars", server: name, missing, envFile: file, location: dir })
            }
            // "ignore" — молча пропускаем, конфиг сервера не трогаем
            continue
          }

          try {
            editor.update(name, (server: any) => {
              server.headers = { ...(server.headers ?? {}), ...resolvedHeaders }
            })
            diag({
              event: "headers-injected",
              server: name,
              headerKeys: Object.keys(resolvedHeaders),
              envFile: file,
              location: dir,
            })
          } catch (e) {
            diag({ event: "inject-error", server: name, error: String(e) })
          }
        }
      })
    } catch (e) {
      diag({ event: "transform-register-error", error: String(e), location: dir })
      return
    }

    // --- watcher env-файлов --------------------------------------------------------
    let watcher: fs.FSWatcher | undefined
    let timer: ReturnType<typeof setTimeout> | undefined

    if (options.watch === true && resolvedFiles.length > 0) {
      const trackedBases = new Set(resolvedFiles.map((f) => path.basename(f)))
      try {
        watcher = fs.watch(dir, (_event, filename) => {
          if (filename) {
            const base = path.basename(filename.toString())
            if (!trackedBases.has(base)) return
          }
          clearTimeout(timer)
          timer = setTimeout(() => {
            try {
              const changed = refresh()
              if (!changed) return
              diag({ event: "env-changed", location: dir })
              Promise.resolve(ctx.mcp.reload()).catch((e: unknown) =>
                diag({ event: "reload-error", error: String(e), location: dir }),
              )
            } catch (e) {
              diag({ event: "watch-handler-error", error: String(e) })
            }
          }, 400)
        })
      } catch (e) {
        diag({ event: "watch-error", error: String(e), location: dir })
      }
    }

    return () => {
      try {
        watcher?.close()
      } catch {}
      clearTimeout(timer)
      diag({ event: "cleanup", location: dir })
    }
  },
}