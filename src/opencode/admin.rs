//! Admin API шлюза OpenCode: CRUD серверов, compose lifecycle, конфиги,
//! агенты/скилы (файлы в config/<server>), инструменты 1С (каталог + тест),
//! плагин, сессии, статус. Секция RBAC — `opencode`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::{Extension, Path as AxPath, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::admin::{AppError, BadRequest, NotFound};
use crate::api::AppState;
use crate::opencode::{basic_auth, gateway_url, plugin_token, project_root};

/// Аудит изменений конфигов OpenCode в общей истории (таблица agent_changes).
/// Коммит делается в enclosing-репо config_dir (отдельный репо 1C-opencode),
/// не в монорепо — поэтому commit_and_record из agent_audit не подходит.
mod audit {
    use std::path::{Path, PathBuf};

    use crate::api::admin::agent_audit;
    use crate::api::AppState;

    /// Базовый импорт config/ в git (один раз): без него diff'ы пустые, а
    /// revert не работает. Не является строкой аудита.
    pub fn ensure_imported(config_dir: &Path) {
        let repo = match agent_audit::enclosing_repo_of(config_dir) {
            Some(r) => r,
            None => return, // вне git — аудит невозможен в принципе
        };
        let rel = match config_dir.strip_prefix(&repo) {
            Ok(p) => p.to_string_lossy().to_string(),
            Err(_) => return,
        };
        // Отслеживается ли уже что-то внутри config/<server>?
        let (out, _) = match agent_audit::git_pub(&repo, &["ls-files", "--", &rel]) {
            Ok(r) => r,
            Err(_) => return,
        };
        if !out.trim().is_empty() {
            return;
        }
        match agent_audit::git_commit_paths(&repo, &[format!("{rel}/")], "chore: initial import of OpenCode configs") {
            Ok(hash) => tracing::info!("opencode-audit: initial import of {} → {}", rel, hash),
            Err(e) if e == "no changes to commit" => {}
            Err(e) => tracing::warn!("opencode-audit: initial import failed for {rel}: {e}"),
        }
    }

    /// Коммит одного файла/каталога + строка в agent_changes.
    /// `abs_path` — абсолютный путь (repo-relative вычисляется сам).
    pub async fn record(
        state: &std::sync::Arc<AppState>,
        user_id: &str,
        username: &str,
        entity_type: &str,
        entity_name: &str,
        action: &str,
        abs_path: &Path,
    ) {
        record_files(state, user_id, username, entity_type, entity_name, action, &[abs_path]).await;
    }

    /// Коммит нескольких файлов одной сущности в одном коммите.
    pub async fn record_files(
        state: &std::sync::Arc<AppState>,
        user_id: &str,
        username: &str,
        entity_type: &str,
        entity_name: &str,
        action: &str,
        abs_paths: &[&Path],
    ) {
        let Some(first) = abs_paths.first() else { return };
        let repo = match agent_audit::enclosing_repo_of(first) {
            Some(r) => r,
            None => {
                tracing::warn!("opencode-audit: {} is outside a git repo — skipping", first.display());
                return;
            }
        };
        let mut rels: Vec<String> = Vec::new();
        for abs_path in abs_paths {
            match abs_path.strip_prefix(&repo) {
                Ok(p) => rels.push(p.to_string_lossy().to_string()),
                Err(_) => {
                    tracing::warn!("opencode-audit: {} is outside the repo — skipping", abs_path.display());
                }
            }
        }
        if rels.is_empty() {
            return;
        }
        let message = format!("{entity_type}: {entity_name} — {action} by {username}");
        match agent_audit::git_commit_paths(&repo, &rels, &message) {
            Ok(hash) => {
                let summary = agent_audit::git_pub(&repo, &["show", "--stat", "--format=", &hash])
                    .map(|(out, _)| out.trim().to_string())
                    .unwrap_or_default();
                // Блокируем DB до записи строки аудита (git-коммит уже сделан).
                let db = state.db.lock().await;
                agent_audit::record_change(
                    &db, user_id, username, entity_type, entity_name, action, &hash, &summary,
                );
            }
            Err(e) if e == "no changes to commit" => {}
            Err(e) => {
                tracing::warn!("opencode-audit: git commit failed for {entity_type}/{entity_name}: {e}");
            }
        }
    }
}

// ─── rows / bodies ──────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct ServerRow {
    pub id: String,
    pub name: String,
    pub title: String,
    pub config_dir: String,
    pub url: String,
    pub username: String,
    /// Пароль не отдаётся; только флаг.
    pub password_set: bool,
    /// Базы 1С: name (маршрутизация) + title (непустой = доступна для авторизации в AI-1C).
    #[serde(default)]
    pub bases: Vec<crate::opencode::gateway::OnecBase>,
    pub compose_service: String,
    pub compose_profile: String,
    pub onec_user: String,
    pub onec_password_set: bool,
    pub enabled: bool,
    pub is_default: bool,
    /// Агенты, отдаваемые клиенту (GET /api/agent). Пусто = все.
    #[serde(default)]
    pub visible_agents: Vec<String>,
    /// Выгрузки code-index, назначенные серверу (алиасы). Пусто = без выгрузок.
    #[serde(default)]
    pub code_indexes: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct ServerBody {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub config_dir: Option<String>,
    pub url: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub bases: Option<Vec<crate::opencode::gateway::OnecBase>>,
    #[serde(default)]
    pub compose_service: Option<String>,
    #[serde(default)]
    pub compose_profile: Option<String>,
    #[serde(default)]
    pub onec_user: Option<String>,
    #[serde(default)]
    pub onec_password: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_default: bool,
    /// Агенты, отдаваемые клиенту (GET /api/agent). Пусто = все.
    #[serde(default)]
    pub visible_agents: Option<Vec<String>>,
    /// Выгрузки code-index (алиасы). Пусто = без выгрузок.
    #[serde(default)]
    pub code_indexes: Option<Vec<String>>,
}

fn default_true() -> bool {
    true
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Публичная версия valid_name (используется шлюзом для проверки id агентов).
pub fn is_valid_agent_name(name: &str) -> bool {
    valid_name(name)
}

/// Парсинг YAML frontmatter из файла агента: (meta, body).
/// Тело — без обрамляющих ---; если frontmatter отсутствует — meta пуст.
pub fn parse_frontmatter_pub(text: &str) -> (serde_yaml::Mapping, String) {
    parse_frontmatter(text)
}

/// Каталог агентов для config_dir (публичный — шлюз читает title из файлов).
pub fn agents_dir_pub(config_dir: &Path) -> PathBuf {
    agents_dir(config_dir)
}

fn read_row(db: &crate::db::Database, id: &str) -> Option<ServerRow> {
    db.conn
        .query_row(
            "SELECT id, name, title, config_dir, url, username, password, bases,
                    compose_service, compose_profile, onec_user, onec_password,
                    enabled, is_default, visible_agents, code_indexes, created_at, updated_at
             FROM opencode_servers WHERE id = ?1 OR name = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, i32>(12)? != 0,
                    row.get::<_, i32>(13)? != 0,
                    row.get::<_, String>(14)?,
                    row.get::<_, String>(15)?,
                    row.get::<_, String>(16)?,
                    row.get::<_, String>(17)?,
                ))
            },
        )
        .ok()
        .map(|(id, name, title, config_dir, url, username, pw, bases_raw, cs, cp, ou, opw, enabled, is_default, va_raw, ci_raw, created_at, updated_at)| {
            ServerRow {
                id,
                name,
                title,
                config_dir,
                url,
                username,
                password_set: !pw.is_empty(),
            bases: crate::opencode::gateway::OnecBase::parse(&bases_raw),
            compose_service: cs,
            compose_profile: cp,
            onec_user: ou,
            onec_password_set: !opw.is_empty(),
            enabled,
            is_default,
            visible_agents: serde_json::from_str(&va_raw).unwrap_or_default(),
            code_indexes: serde_json::from_str(&ci_raw).unwrap_or_default(),
            created_at,
            updated_at,
            }
        })
}

/// Полная строка (с паролями) — только для внутреннего использования.
fn read_full(db: &crate::db::Database, id: &str) -> Option<(String, String, String, String)> {
    // (url, username, password, onec_password)
    db.conn
        .query_row(
            "SELECT url, username, password, onec_password FROM opencode_servers WHERE id = ?1 OR name = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .ok()
}

// ─── CRUD ───────────────────────────────────────────────────────────

pub async fn list(State(state): State<Arc<AppState>>) -> Json<Vec<ServerRow>> {
    let db = state.db.lock().await;
    let mut stmt = db
        .conn
        .prepare("SELECT id FROM opencode_servers ORDER BY name")
        .unwrap();
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    Json(ids.iter().filter_map(|id| read_row(&db, id)).collect())
}

pub async fn get_by_id(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<ServerRow>, axum::response::Response> {
    use axum::response::IntoResponse;
    let db = state.db.lock().await;
    match read_row(&db, &id) {
        Some(r) => Ok(Json(r)),
        None => Err(NotFound.into_response()),
    }
}

/// Ответ создания: строка сервера + порт, compose-сервис и предупреждения
/// (ошибки compose/.env/docker не блокируют создание — только лог/ответ).
#[derive(Debug, Serialize)]
pub struct CreateServerResponse {
    pub server: ServerRow,
    pub port: u16,
    pub compose_service: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ServerBody>,
) -> Result<Json<CreateServerResponse>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_name(&body.name) {
        return Err(BadRequest(
            "name: ^[a-z0-9_-]+$ (max 64)".into(),
        )
        .into_response());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let (root, is_dev) = {
        let db = state.db.lock().await;
        (project_root(&db), env_kind(&db) == "dev")
    };
    // Конфиг-каталог: явный путь или <root>/config/<name>.
    let config_dir = body
        .config_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("config").join(&body.name));
    // Существующий непустой каталог допустим — сервер «присоединяется»
    // к уже развёрнутому config/<server> (агенты/скилы/конфиг не трогаем).
    let db = state.db.lock().await;
    let exists: bool = db
        .conn
        .query_row(
            "SELECT 1 FROM opencode_servers WHERE name = ?1",
            [&body.name],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if exists {
        return Err(BadRequest(format!(
            "сервер {:#} уже существует",
            body.name
        ))
        .into_response());
    }
    // Порт и URL: следующий свободный (начальный из настроек шлюза).
    let port = next_port(&db, &root);
    let url = format!("http://127.0.0.1:{port}");
    // Пароль Basic-auth: заданный или сгенерированный (в .env для compose).
    let password = body.password.clone().filter(|p| !p.trim().is_empty()).unwrap_or_else(|| {
        format!("oc-{}", uuid::Uuid::new_v4().simple())
    });
    // Compose: сервис + профиль. Дефолт — server-<name> / <name>.
    let compose_service = body
        .compose_service
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("server-{}", body.name));
    let compose_profile = body
        .compose_profile
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| body.name.clone());
    db.conn
        .execute(
            "INSERT INTO opencode_servers (id, name, title, config_dir, url, username, password, bases, compose_service, compose_profile, onec_user, onec_password, enabled, is_default, visible_agents, code_indexes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![
                id,
                body.name,
                body.title.unwrap_or_default(),
                config_dir.to_string_lossy().to_string(),
                url,
                body.username.unwrap_or_else(|| "opencode".into()),
                password,
                serde_json::to_string(&body.bases.clone().unwrap_or_default()).unwrap_or_else(|_| "[]".into()),
                compose_service,
                compose_profile,
                body.onec_user.clone().unwrap_or_default(),
                body.onec_password.clone().unwrap_or_default(),
                body.enabled as i32,
                body.is_default as i32,
                serde_json::to_string(&body.visible_agents.clone().unwrap_or_default()).unwrap_or_else(|_| "[]".into()),
                serde_json::to_string(&body.code_indexes.clone().unwrap_or_default()).unwrap_or_else(|_| "[]".into()),
            ],
        )
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    if body.is_default {
        let _ = db.conn.execute(
            "UPDATE opencode_servers SET is_default = 0 WHERE id != ?1",
            [&id],
        );
    }
    drop(db);
    // Подготовить каталоги: config/<name> + projects/<name>.
    let _ = std::fs::create_dir_all(&config_dir);
    let _ = std::fs::create_dir_all(root.join("projects").join(&body.name));
    // Compose-сервис, пароль в .env, автозапуск контейнера.
    let mut warnings: Vec<String> = Vec::new();
    if let Err(e) = add_compose_service(&root, &compose_service, &compose_profile, &body.name, port, is_dev) {
        warnings.push(format!("compose: {e}"));
    }
    if let Err(e) = set_env_password(&root, &body.name, &password) {
        warnings.push(format!(".env: {e}"));
    }
    // --profile перед подкомандой (docker compose [options] <command>).
    let up_out = compose(
        &root,
        &[
            "--profile",
            &compose_profile,
            "up",
            "-d",
            &compose_service,
        ],
    )
    .await;
    match up_out {
        Ok((true, _)) => {}
        Ok((false, text)) => warnings.push(format!("docker compose up: {}", text.trim())),
        Err(e) => warnings.push(format!("docker compose up: {e}")),
    }
    if !warnings.is_empty() {
        tracing::warn!("opencode create {}: {}", body.name, warnings.join("; "));
    }
    let Json(row) = get_by_id(State(state), AxPath(id))
        .await
        .map_err(|_| AppError::msg("не удалось сохранить сервер").into_response())?;
    Ok(Json(CreateServerResponse {
        server: row,
        port,
        compose_service,
        warnings,
    }))
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
    Json(body): Json<ServerBody>,
) -> Result<Json<ServerRow>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_name(&body.name) {
        return Err(BadRequest(
            "name: ^[a-z0-9_-]+$ (max 64)".into(),
        )
        .into_response());
    }
    let db = state.db.lock().await;
    let old = match read_row(&db, &id) {
        Some(r) => r,
        None => return Err(NotFound.into_response()),
    };
    // Незаданные опционалы = не менять (частичное обновление).
    let password = body.password.clone().unwrap_or_default();
    let onec_password = body.onec_password.clone().unwrap_or_default();
    let config_dir = match body.config_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => p.to_string(),
        None => old.config_dir,
    };
    let title = body.title.clone().unwrap_or_else(|| old.title.clone());
    let username = body.username.clone().unwrap_or_else(|| old.username.clone());
    let bases_raw = match &body.bases {
        Some(b) => serde_json::to_string(b).unwrap_or_else(|_| "[]".into()),
        None => serde_json::to_string(&old.bases).unwrap_or_else(|_| "[]".into()),
    };
    let compose_service = body.compose_service.clone().unwrap_or_else(|| old.compose_service.clone());
    let compose_profile = body.compose_profile.clone().unwrap_or_else(|| old.compose_profile.clone());
    let onec_user = body.onec_user.clone().unwrap_or_else(|| old.onec_user.clone());
    // visible_agents: None = не менять, Some([]) = сбросить (все агенты видны).
    let va_raw = match &body.visible_agents {
        Some(v) => serde_json::to_string(v).unwrap_or_else(|_| "[]".into()),
        None => serde_json::to_string(&old.visible_agents).unwrap_or_else(|_| "[]".into()),
    };
    // code_indexes: None = не менять, Some([]) = сбросить (без выгрузок).
    let ci_raw = match &body.code_indexes {
        Some(v) => serde_json::to_string(v).unwrap_or_else(|_| "[]".into()),
        None => serde_json::to_string(&old.code_indexes).unwrap_or_else(|_| "[]".into()),
    };
    db.conn
        .execute(
            "UPDATE opencode_servers SET name = ?1, title = ?2, config_dir = ?3, url = ?4, username = ?5,
             bases = ?6, compose_service = ?7, compose_profile = ?8, onec_user = ?9, enabled = ?10, is_default = ?11,
             visible_agents = ?12, code_indexes = ?13, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = ?14",
            rusqlite::params![
                body.name,
                title,
                config_dir,
                body.url.trim_end_matches('/'),
                username,
                bases_raw,
                compose_service,
                compose_profile,
                onec_user,
                body.enabled as i32,
                body.is_default as i32,
                va_raw,
                ci_raw,
                old.id,
            ],
        )
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    if !password.is_empty() {
        db.conn
            .execute("UPDATE opencode_servers SET password = ?1 WHERE id = ?2", [&password, &old.id])
            .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    }
    if !onec_password.is_empty() {
        db.conn
            .execute(
                "UPDATE opencode_servers SET onec_password = ?1 WHERE id = ?2",
                [&onec_password, &old.id],
            )
            .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    }
    if body.is_default {
        let _ = db.conn.execute(
            "UPDATE opencode_servers SET is_default = 0 WHERE id != ?1",
            [&old.id],
        );
    }
    drop(db);
    get_by_id(State(state), AxPath(old.id))
        .await
        .map_err(|_| AppError::msg("не удалось сохранить сервер").into_response())
}

pub async fn delete(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    // Сначала читаем строку (compose-сервис/профиль/имя), потом удаляем.
    let (row, root, is_dev) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        (row, project_root(&db), env_kind(&db) == "dev")
    };
    let db = state.db.lock().await;
    db.conn
        .execute("DELETE FROM opencode_servers WHERE id = ?1", [&row.id])
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    drop(db);
    // Очистка compose: удалить сервис + volume + пароль из .env, затем
    // остановить контейнер по имени (после удаления сервиса compose его не найдёт).
    // Каталог config/<name> не трогаем (файлы конфигурации остаются).
    let mut warnings: Vec<String> = Vec::new();
    if !row.compose_service.is_empty() {
        if let Err(e) = remove_compose_service(&root, &row.compose_service, &row.name) {
            warnings.push(format!("compose: {e}"));
        }
        if let Err(e) = remove_env_password(&root, &row.name) {
            warnings.push(format!(".env: {e}"));
        }
        // Останавливаем контейнер по имени (имя = как в compose-блоке при создании).
        let container_name = if is_dev {
            format!("1c-opencode-dev-{name}", name = row.name)
        } else {
            format!(
                "1c-opencode-{container}",
                container = row.compose_service.strip_prefix("server-").unwrap_or(&row.compose_service)
            )
        };
        match tokio::process::Command::new("docker")
            .args(["stop", &container_name])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
        {
            Ok(out) if out.status.success() => {}
            Ok(_) => {} // контейнер уже остановлен/не существует — не ошибка
            Err(e) => warnings.push(format!("docker stop: {e}")),
        }
    }
    if !warnings.is_empty() {
        tracing::warn!("opencode delete {}: {}", row.name, warnings.join("; "));
    }
    Ok(Json(json!({ "ok": true, "id": row.id, "warnings": warnings })))
}

// ─── compose lifecycle / logs ───────────────────────────────────────

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// Окружение инстанса (server_settings `opencode_env`): "dev" | "prod".
/// Влияет на имя контейнера при автогенерации compose-сервиса:
/// prod — `1c-opencode-server-<name>`, dev — `1c-opencode-dev-<name>`.
pub fn env_kind(db: &crate::db::Database) -> String {
    db.conn
        .query_row(
            "SELECT value FROM server_settings WHERE key = 'opencode_env'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .map(|v| v.trim().to_lowercase())
        .filter(|v| v == "dev" || v == "prod")
        .unwrap_or_else(|| "prod".into())
}

/// Начальный порт для новых серверов (server_settings `opencode_base_port`,
/// дефолт 4040). Фактический порт = max(начальный, max_занятый + 1).
pub fn base_port(db: &crate::db::Database) -> u16 {
    db.conn
        .query_row(
            "SELECT value FROM server_settings WHERE key = 'opencode_base_port'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(4040)
}

/// Занятые порты OpenCode: все `ports: ["NNNN:..."]` из docker-compose.yml
/// (корень + dev/ — оба окружения делят один хост, порты должны различаться)
/// и хост-порты из URL строк opencode_servers.
pub fn used_ports(db: &crate::db::Database, root: &Path) -> Vec<u16> {
    let mut ports = std::collections::BTreeSet::new();
    // Оба compose-файла: корень (prod) и dev/ — независимо от того, где root
    // (root может быть и prod-корнем, и самим dev-каталогом).
    let mut candidates: Vec<PathBuf> = vec![root.join("docker-compose.yml")];
    for cand in [
        Some(root.join("dev/docker-compose.yml")),
        root.parent().map(|p| p.join("dev/docker-compose.yml")),
        root.parent().map(|p| p.join("docker-compose.yml")),
    ]
    .into_iter()
    .flatten()
    {
        if !candidates.contains(&cand) && cand.is_file() {
            candidates.push(cand);
        }
    }
    for f in &candidates {
        match std::fs::read_to_string(f) {
            Ok(text) => {
                // Строки вида: ports: ["4040:4096"] (хост-порт до двоеточия).
                for line in text.lines() {
                    let line = line.trim();
                    let Some(rest) = line.strip_prefix("ports:") else { continue };
                    let rest = rest.trim().trim_start_matches('[').trim();
                    // "4040:4096" (возможно в кавычках, дальше — запятая/закрытие):
                    // цифры хост-порта до первого двоеточия.
                    let digits: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '"' || *c == '\'')
                        .filter(|c| c.is_ascii_digit())
                        .collect();
                    if !digits.is_empty() {
                        if let Ok(p) = digits.parse::<u16>() {
                            ports.insert(p);
                        }
                    }
                }
            }
            Err(_) => {}
        }
    }
    if let Ok(urls) = db
        .conn
        .prepare("SELECT url FROM opencode_servers")
        .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect::<Vec<_>>()))
    {
        for u in urls {
            if let Some(host_port) = u.split(':').last() {
                if let Ok(p) = host_port.trim_end_matches('/').parse::<u16>() {
                    ports.insert(p);
                }
            }
        }
    }
    ports.into_iter().collect()
}

/// Следующий свободный порт: max(начальный, max_занятый + 1).
pub fn next_port(db: &crate::db::Database, root: &Path) -> u16 {
    let base = base_port(db);
    let used = used_ports(db, root);
    let mut p = base;
    while used.contains(&p) {
        p += 1;
    }
    p
}

/// Добавить сервис в docker-compose.yml (корень проекта) по шаблону
/// существующих: блок services + named volume. Возвращает имя сервиса.
fn add_compose_service(
    root: &Path,
    service: &str,
    profile: &str,
    name: &str,
    port: u16,
    is_dev: bool,
) -> Result<(), String> {
    let path = root.join("docker-compose.yml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("не читается {}: {e}", path.display()))?;
    if text.contains(&format!("\n  {service}:\n")) {
        return Err(format!("сервис {service} уже есть в docker-compose.yml"));
    }
    // Литерал ${KEY} в compose-шаблоне (конкатенация, без фигурных скобок в format!).
    // Ключ = тот же, что пишет set_env_password в .env: <ИМЯ_UPPER>_OPENCODE_PASSWORD.
    let env_key_upper = name.to_uppercase().replace('-', "_");
    let env_ref = String::from("$").to_owned() + "{" + &env_key_upper + "_OPENCODE_PASSWORD}";
    // Имя контейнера: prod — 1c-opencode-server-<name>, dev — 1c-opencode-dev-<name>.
    let container_name = if is_dev {
        format!("1c-opencode-dev-{name}")
    } else {
        format!("1c-opencode-{}", service.strip_prefix("server-").unwrap_or(service))
    };
    let block = format!(
        "\n  {service}:\n    <<: *common\n    container_name: {container}\n    profiles: [\"{profile}\"]\n    command: [\"serve\", \"--port\", \"4096\", \"--hostname\", \"0.0.0.0\"]\n    ports: [\"{port}:4096\"]\n    environment:\n      OPENCODE_PASSWORD: \"{env_ref}\"\n    volumes:\n      - ./projects/{name}:/work\n      - opencode-{name}:/root/.local/share/opencode\n      - ./config/{name}:/root/.config/opencode\n    working_dir: /work\n",
        container = container_name,
    );
    let volume_line = format!("  opencode-{name}:\n");
    // Вставка в конец секции services — перед топ-уровневым ключом (volumes:).
    let mut out = text.trim_end_matches('\n').to_string();
    if let Some(pos) = out.find("\nvolumes:") {
        out.insert_str(pos + 1, &block);
        // Named volume в конец файла (в секцию volumes).
        if !out.contains(&volume_line) {
            out.push_str("\n");
            out.push_str(&volume_line);
        }
    } else {
        // Нет секции volumes — добавляем её вместе с блоком.
        out.push_str(&block);
        out.push_str("\nvolumes:\n");
        out.push_str(&volume_line);
    }
    std::fs::write(&path, &out).map_err(|e| format!("не пишется {}: {e}", path.display()))?;
    Ok(())
}

/// Удалить сервис из docker-compose.yml: блок в services + named volume.
fn remove_compose_service(root: &Path, service: &str, name: &str) -> Result<(), String> {
    let path = root.join("docker-compose.yml");
    if !path.is_file() {
        return Ok(()); // compose нет — нечего чистить
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut out = text.clone();
    // Блок сервиса: от "  <service>:" до следующего топ-уровневого ключа или конца services.
    if let Some(start) = out.find(&format!("\n  {service}:\n")) {
        let rest = &out[start + 1..];
        // Конец блока — первая строка с indent <= 2, начинающаяся с буквы (новый сервис/ключ),
        // или "\nvolumes:".
        let end_rel = rest
            .find("\nvolumes:")
            .or_else(|| {
                rest.split('\n')
                    .enumerate()
                    .skip(1)
                    .find(|(_, line)| {
                        !line.is_empty()
                            && !line.starts_with("  ")
                            && line.chars().next().map_or(false, |c| c.is_ascii_alphabetic())
                    })
                    .map(|(i, _)| i + rest[..i].matches('\n').count())
            });
        let end = start + 1 + match end_rel {
            Some(e) => e,
            None => rest.len(),
        };
        out.replace_range(start..end, "\n");
    }
    // Named volume (строка с indent 2; может быть последней строкой без \n —
    // ищем по началу строки через предшествующий перевод).
    let vol_prefix = format!("  opencode-{name}:");
    while let Some(pos) = out.find(&vol_prefix) {
        // Начало строки: предыдущий '\n' или начало файла.
        let line_start = out[..pos].rfind('\n').map(|e| e + 1).unwrap_or(0);
        if &out[line_start..line_start + vol_prefix.len()] == vol_prefix {
            let line_end = out[pos..].find('\n').map(|e| pos + e).unwrap_or(out.len());
            out.replace_range(line_start..line_end, "");
        } else {
            break; // совпадение не в начале строки (например, внутри другого имени)
        }
    }
    // Схлопываем серии пустых строк до одной (иначе каждый цикл create→delete
    // оставляет «хвост» пустых строк перед volumes:).
    let mut collapsed = String::with_capacity(out.len());
    let mut prev_blank = false;
    for line in out.lines() {
        let blank = line.trim().is_empty();
        if blank && prev_blank {
            continue;
        }
        collapsed.push_str(line);
        collapsed.push('\n');
        prev_blank = blank;
    }
    out = collapsed;
    std::fs::write(&path, &out).map_err(|e| e.to_string())?;
    Ok(())
}

/// Строка пароля в .env (корень проекта): `<ИМЯ_UPPER>_OPENCODE_PASSWORD=...`.
fn env_password_key(name: &str) -> String {
    format!("{}_OPENCODE_PASSWORD", name.to_uppercase().replace('-', "_"))
}

fn set_env_password(root: &Path, name: &str, password: &str) -> Result<(), String> {
    let path = root.join(".env");
    let key = env_password_key(name);
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(pos) = text.find(&format!("{key}=")) {
        // Есть строка — заменяем до конца строки.
        let line_end = text[pos..].find('\n').map(|e| pos + e).unwrap_or(text.len());
        text.replace_range(pos..line_end, &format!("{key}={password}"));
    } else {
        if !text.ends_with('\n') && !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&format!("{key}={password}\n"));
    }
    std::fs::write(&path, &text).map_err(|e| e.to_string())?;
    Ok(())
}

fn remove_env_password(root: &Path, name: &str) -> Result<(), String> {
    let path = root.join(".env");
    if !path.is_file() {
        return Ok(());
    }
    let key = env_password_key(name);
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    if let Some(pos) = text.find(&format!("{key}=")) {
        let line_start = text[..pos].rfind('\n').map(|e| e + 1).unwrap_or(0);
        let line_end = text[pos..].find('\n').map(|e| pos + e).unwrap_or(text.len());
        let mut out = text.clone();
        out.replace_range(line_start..line_end, "");
        std::fs::write(&path, &out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Следующий свободный порт (для UI-предпросмотра) + начальный из настроек.
pub async fn next_port_preview(State(state): State<Arc<AppState>>) -> Json<Value> {
    let (base, used, next) = {
        let db = state.db.lock().await;
        let root = project_root(&db);
        (base_port(&db), used_ports(&db, &root), next_port(&db, &root))
    };
    Json(json!({ "base_port": base, "used_ports": used, "next_port": next }))
}


async fn compose(root: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let mut cmd = tokio::process::Command::new("docker");
    cmd.arg("compose")
        .arg("--project-directory")
        .arg(root)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let out = tokio::time::timeout(CMD_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "docker compose timed out (120s)".to_string())?
        .map_err(|e| format!("failed to run docker: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        text.push_str(&format!("\n[stderr]\n{err}"));
    }
    Ok((out.status.success(), text))
}

#[derive(Debug, Deserialize)]
pub struct LifecycleBody {
    pub server: String,
    #[serde(default)]
    pub action: Option<String>, // up | stop | restart (дефолт из пути)
}

async fn lifecycle(
    state: &Arc<AppState>,
    default_action: &str,
    body: LifecycleBody,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let action = body.action.clone().unwrap_or_else(|| default_action.into());
    if !matches!(action.as_str(), "up" | "stop" | "restart") {
        return Err(BadRequest("action: up|stop|restart".into()).into_response());
    }
    let (root, service, profile) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &body.server) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        if row.compose_service.is_empty() {
            return Err(BadRequest(format!(
                "у сервера {} не задан compose-сервис",
                row.name
            ))
            .into_response());
        }
        (project_root(&db), row.compose_service.clone(), row.compose_profile)
    };
    if !root.join("docker-compose.yml").is_file() {
        return Err(BadRequest(format!(
            "нет docker-compose.yml в {}",
            root.display()
        ))
        .into_response());
    }
    // --profile перед подкомандой (docker compose [options] <command>).
    let mut args: Vec<String> = vec![];
    if !profile.is_empty() {
        args.push("--profile".into());
        args.push(profile);
    }
    args.push(action.clone().into());
    args.push(service.clone());
    let (ok, text) = match compose(&root, &args.iter().map(|s| s.as_str()).collect::<Vec<_>>())
        .await
    {
        Ok(r) => r,
        Err(e) => return Err(AppError::msg(e.to_string()).into_response()),
    };
    if !ok {
        return Err((StatusCode::BAD_GATEWAY, text).into_response());
    }
    Ok(Json(json!({ "ok": true, "server": body.server, "action": action.clone(), "output": text })))
}

pub async fn up(
    State(state): State<Arc<AppState>>,
    Json(body): Json<LifecycleBody>,
) -> Result<Json<Value>, axum::response::Response> {
    lifecycle(&state, "up", body).await
}

pub async fn stop(
    State(state): State<Arc<AppState>>,
    Json(body): Json<LifecycleBody>,
) -> Result<Json<Value>, axum::response::Response> {
    lifecycle(&state, "stop", body).await
}

pub async fn restart(
    State(state): State<Arc<AppState>>,
    Json(body): Json<LifecycleBody>,
) -> Result<Json<Value>, axum::response::Response> {
    lifecycle(&state, "restart", body).await
}

#[derive(Debug, Deserialize)]
pub struct LogsQuery {
    pub server: String,
    #[serde(default)]
    pub tail: Option<usize>,
}

pub async fn server_logs(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LogsQuery>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let (root, service) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &q.server) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        if row.compose_service.is_empty() {
            return Err(BadRequest(
                "у сервера не задан compose-сервис".into(),
            )
            .into_response());
        }
        (project_root(&db), row.compose_service)
    };
    let tail = q.tail.unwrap_or(200).clamp(1, 2000).to_string();
    let args = vec!["logs", "--tail", &tail, &service];
    match compose(&root, &args).await {
        Ok((_, text)) => Ok(Json(json!({ "server": q.server, "logs": text }))),
        Err(e) => Err(AppError::msg(e.to_string()).into_response()),
    }
}

// ─── конфиг (opencode.jsonc) ────────────────────────────────────────

fn config_file(config_dir: &Path) -> PathBuf {
    config_dir.join("opencode.jsonc")
}

pub async fn config_get(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let path = config_file(Path::new(&row.config_dir));
    if !path.is_file() {
        return Ok(Json(json!({ "exists": false, "content": null })));
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    // Валидация JSONC: убрать комментарии и хвостовые запятые → serde_json.
    let stripped = strip_jsonc(&content).map_err(|e| AppError::msg(e).into_response())?;
    match serde_json::from_str::<Value>(&stripped) {
        Ok(mut cfg) => {
            // Нормализуем: если providers есть, но models[] — не массив, удаляем.
            if cfg.is_object() {
                if let Some(models) = cfg.get("models") {
                    if !models.is_array() {
                        cfg.as_object_mut().unwrap().remove("models");
                    }
                }
                // Печатаем нормализованный JSON (2-отступ).
                let normalized = serde_json::to_string_pretty(&cfg).unwrap_or_default();
                Ok(Json(json!({ "exists": true, "content": normalized, "error": null })))
            } else {
                Err(BadRequest("opencode.jsonc: ожидается JSON-объект".into()).into_response())
            }
        }
        Err(e) => Ok(Json(json!({ "exists": true, "content": content, "error": e.to_string() }))),
    }
}

/// Минимальная очистка JSONC: строки сохраняются, `//` и `/* */` вне строк
/// вырезаются, хвостовые запятые перед `}`/`]` — тоже.
fn strip_jsonc(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            // Строка: копируем как есть (с экранированием).
            out.push(c);
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                out.push(ch);
                if ch == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                i += 1;
                if ch == '"' {
                    break;
                }
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            let mut closed = false;
            while i + 1 < chars.len() {
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err("незакрытый комментарий /* */".to_string());
            }
        } else if c == ',' {
            // Хвостовая запятая: дальше только пробелы до } или ].
            let rest = &chars[i + 1..];
            let next_significant = rest.iter().find(|c| !c.is_whitespace());
            if matches!(next_significant, Some('}') | Some(']')) {
                i += 1; // пропускаем запятую
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct ConfigBody {
    pub content: String,
}

pub async fn config_put(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(id): AxPath<String>,
    Json(body): Json<ConfigBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let stripped = strip_jsonc(&body.content).map_err(|e| BadRequest(format!("некорректный JSON: {e}")).into_response())?;
    if let Err(e) = serde_json::from_str::<Value>(&stripped) {
        return Err(BadRequest(format!("некорректный JSON: {e}")).into_response());
    }
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let path = config_file(Path::new(&row.config_dir));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    }
    std::fs::write(&path, &body.content)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    tracing::info!("opencode: config saved for {} ({})", row.name, path.display());
    audit::ensure_imported(Path::new(&row.config_dir));
    audit::record(
        &state, &ident.user_id, &ident.username, "oc-config", &row.name, "update", &path,
    ).await;
    Ok(Json(json!({ "ok": true, "path": path.to_string_lossy().to_string() })))
}


/// Результат опроса LLM-сервера за лимитами модели.
#[derive(Debug, Clone)]
struct ModelLimits {
    context: u32,
    output: u32,
    input_modalities: Vec<String>,
}

impl Default for ModelLimits {
    fn default() -> Self {
        Self { context: 64256, output: 8192, input_modalities: vec!["text".into()] }
    }
}

/// Извлекает лимиты из одного элемента `data[]` (llama.cpp meta / OpenAI context_length).
fn apply_limits_from_entry(entry: &Value) -> ModelLimits {
    let mut limits = ModelLimits::default();
    // llama.cpp: meta.n_ctx
    if let Some(n_ctx) = entry.get("meta").and_then(|m| m.get("n_ctx")).and_then(|v| v.as_u64()) {
        if n_ctx > 0 {
            limits.context = (n_ctx.min(u32::MAX as u64)) as u32;
            // output: ~1/16 контекста, clamp [8192, 32768]
            limits.output = (limits.context / 16).clamp(8192, 32768);
        }
    }
    // OpenAI/vLLM: context_length
    if let Some(cl) = entry.get("context_length").and_then(|v| v.as_u64()) {
        if cl > 0 && limits.context == 64256 {
            limits.context = (cl.min(u32::MAX as u64)) as u32;
            limits.output = (limits.context / 16).clamp(8192, 32768);
        }
    }
    // Модальности: llama.cpp capabilities[] содержит "multimodal" → image.
    let caps = entry.get("capabilities").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    if caps.iter().any(|c| c.as_str() == Some("multimodal")) {
        limits.input_modalities = vec!["text".into(), "image".into()];
    }
    limits
}

/// Опрашивает `{base_url}/models` (timeout 5 c) и извлекает лимиты для модели `model_name`.
/// Если сервер не ответил или модель не найдена — дефолты.
async fn fetch_model_limits(base_url: &str, model_name: &str) -> ModelLimits {
    let url = format!("{}/models", base_url.trim().trim_end_matches('/'));
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("opencode: fetch limits {} — client error: {}", url, e);
            return ModelLimits::default();
        }
    };
    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!("opencode: fetch limits {} — HTTP {}", url, r.status());
            return ModelLimits::default();
        }
        Err(e) => {
            tracing::warn!("opencode: fetch limits {} — unavailable: {}", url, e);
            return ModelLimits::default();
        }
    };
    let body: Value = match resp.json().await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("opencode: fetch limits {} — bad JSON: {}", url, e);
            return ModelLimits::default();
        }
    };
    // Ищем модель в data[] (llama.cpp / OpenAI-совместимые).
    let Some(data) = body.get("data").and_then(|d| d.as_array()) else {
        return ModelLimits::default();
    };
    if let Some(entry) = data.iter().find(|x| x.get("id").and_then(|i| i.as_str()) == Some(model_name)) {
        apply_limits_from_entry(entry)
    } else if data.len() == 1 {
        // Модель не в списке — берём единственную (обычно одна модель на сервер).
        apply_limits_from_entry(&data[0])
    } else {
        ModelLimits::default()
    }
}

/// Статус провайдера для UI: доступен ли сервер и какой контекст.
#[derive(Debug, Clone, serde::Serialize)]
struct ProviderStatus {
    available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Опрашивает провайдера (timeout 3 c) и возвращает статус для UI.
async fn probe_provider_status(base_url: &str, model_name: &str) -> ProviderStatus {
    let url = format!("{}/models", base_url.trim().trim_end_matches('/'));
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return ProviderStatus { available: false, context: None, error: Some(format!("недоступен: {url}")) };
        }
    };
    match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => {
            let limits = fetch_model_limits(base_url, model_name).await;
            ProviderStatus { available: true, context: Some(limits.context), error: None }
        }
        _ => ProviderStatus {
            available: false,
            context: None,
            error: Some(format!("недоступен: {url}")),
        },
    }
}

/// Определяет baseURL провайдера: из model_providers админки или генерация из имени.
fn resolve_provider_base_url(
    pname: &str,
    admin_providers: &[crate::api::admin::model_providers::ModelProviderRow],
) -> Option<String> {
    if let Some(ap) = admin_providers.iter().find(|p| {
        p.enabled && (p.name == pname || pname.ends_with(&format!("-{}", p.name)))
    }) {
        return Some(ap.base_url.clone());
    }
    // Провайдера нет в админке — генерируем из имени: local-<port> → http://localhost:<port>/v1
    let port = pname.strip_prefix("local-").and_then(|s| s.parse::<u16>().ok())?;
    Some(format!("http://localhost:{}/v1", port))
}

/// GET /opencode/servers/{id}/config/models — список моделей из секции
/// `providers` opencode.jsonc (полные имена `local-<порт>/<модель>`),
/// текущий default model и статусы провайдеров. Файл не модифицирует;
/// нестандартный ключ models[] в ответ не попадает.
pub async fn config_models_get(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let path = config_file(Path::new(&row.config_dir));
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    let cfg: Value = strip_jsonc(&content).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));

    // Список моделей — только из providers (models[] не храним и не читаем).
    let mut names: Vec<String> = Vec::new();
    if let Some(provs) = cfg.get("providers").and_then(|v| v.as_object()) {
        for (pname, pval) in provs {
            if let Some(models) = pval.get("models").and_then(|v| v.as_object()) {
                for mname in models.keys() {
                    let full = format!("{}/{}", pname, mname);
                    if !names.contains(&full) { names.push(full); }
                }
            }
        }
    }

    // Default model (одна строка).
    let default_model = cfg.get("model").and_then(|v| v.as_str()).map(String::from);

    // Статусы провайдеров (доступность + контекст) для UI.
    let admin_providers = crate::api::admin::model_providers::list(axum::extract::State(state.clone())).await.0;
    let mut status_map: serde_json::Map<String, Value> = serde_json::Map::new();
    for name in &names {
        let Some((pname, mname)) = name.split_once('/') else { continue };
        if status_map.contains_key(pname) { continue; }
        let base_url = cfg.get("providers")
            .and_then(|p| p.get(pname))
            .and_then(|p| p.get("settings"))
            .and_then(|s| s.get("baseURL"))
            .and_then(|v| v.as_str())
            .map(String::from)
            .or_else(|| resolve_provider_base_url(pname, &admin_providers));
        if let Some(bu) = base_url {
            let st = probe_provider_status(&bu, mname).await;
            status_map.insert(pname.to_string(), serde_json::to_value(st).unwrap_or(Value::Null));
        }
    }
    Ok(Json(json!({ "models": names, "model": default_model, "providers_status": status_map })))
}

// ─── агенты и скилы (файлы в config/<server>) ──────────────────────

fn agents_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("agents")
}

fn skills_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("skills")
}

fn valid_skill_name(name: &str) -> bool {
    // ^[a-z0-9]+(-[a-z0-9]+)*$
    let mut parts = name.split('-');
    !name.is_empty()
        && name.len() <= 64
        && parts.all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

/// Разбор frontmatter. При ошибке YAML-парсинга (например, `key: text: more`
/// без кавычек — вложенная карта недопустима) не отбрасываем всё молча, а
/// спасаем построчно простые скаляры `key: value`: так хотя бы title/mode
/// останутся на месте. Сложные структуры (permissions и т.п.) при ошибке
/// теряются — это осознанно: валидность проверяется при сохранении.
fn parse_frontmatter(text: &str) -> (serde_yaml::Mapping, String) {
    let mut meta = serde_yaml::Mapping::new();
    let body = text.to_string();
    let lines: Vec<&str> = text.lines().collect();
    if lines.first().map(|l| l.trim()) != Some("---") {
        return (meta, body);
    }
    if let Some(end) = lines[1..].iter().position(|l| l.trim() == "---") {
        let fm_lines: Vec<&str> = lines[1..=end].to_vec();
        let rest_start = end + 2;
        let body = text.lines().skip(rest_start).collect::<Vec<_>>().join("\n");
        match serde_yaml::from_str::<serde_yaml::Value>(&fm_lines.join("\n")) {
            Ok(serde_yaml::Value::Mapping(m)) => meta = m,
            _ => {
                tracing::warn!("opencode: frontmatter не распарсился как YAML — спасаю построчно");
                for line in &fm_lines {
                    let l = line.trim();
                    if l.is_empty() || l.starts_with('#') || l.starts_with('-') {
                        continue;
                    }
                    // Только верхний уровень: без отступа, с `key:`.
                    if line.starts_with(' ') || line.starts_with('\t') {
                        continue;
                    }
                    let Some((k, v)) = l.split_once(':') else { continue };
                    let k = k.trim();
                    let v = v.trim();
                    // Пропускаем вложенные/сложные значения.
                    if k.is_empty() || v.is_empty() || v.starts_with('-') || v.starts_with('{') || v.starts_with('[') {
                        continue;
                    }
                    // Двойная проверка: строка должна быть валидной парой
                    // «ключ: скаляр». `key: value` парсится как карта из одной
                    // пары — берём значение. Сложные значения (карты/массивы)
                    // отбрасываем.
                    if let Ok(serde_yaml::Value::Mapping(m)) = serde_yaml::from_str::<serde_yaml::Value>(&format!("{}: {}", k, v)) {
                        if let Some((_, val)) = m.iter().next() {
                            match val {
                                serde_yaml::Value::String(s) => {
                                    meta.insert(serde_yaml::Value::String(k.to_string()), serde_yaml::Value::String(s.clone()));
                                }
                                other => {
                                    // Числа, булевы и т.п. — сериализуем как строку.
                                    if let Ok(s) = serde_yaml::to_string(other) {
                                        meta.insert(serde_yaml::Value::String(k.to_string()), serde_yaml::Value::String(s.trim_end().to_string()));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        return (meta, body);
    }
    (meta, body)
}

/// Валидация frontmatter перед сохранением: парсим как YAML-карту.
/// Возвращает Ok(()) или Err(текст ошибки) — agent_put отдаёт 400.
pub fn validate_frontmatter(fm: &str) -> Result<(), String> {
    let inner = fm.trim().trim_start_matches("---").trim_end_matches("---").trim();
    if inner.is_empty() {
        return Ok(());
    }
    match serde_yaml::from_str::<serde_yaml::Value>(inner) {
        Ok(serde_yaml::Value::Mapping(m)) => validate_permissions(&m),
        Ok(_) => Err("frontmatter должен быть YAML-картой (ключ: значение)".into()),
        Err(e) => Err(format!("YAML: {} — оберните значения с двоеточием в кавычки", e)),
    }
}

/// Ключ `permissions` (если есть) — список правил {action, resource, effect}.
/// Неверный эффект или форма правила ломают конфиг OpenCode — ловим на входе.
fn validate_permissions(meta: &serde_yaml::Mapping) -> Result<(), String> {
    let Some(perms) = meta.get("permissions") else { return Ok(()) };
    let serde_yaml::Value::Sequence(rules) = perms else {
        return Err("permissions должен быть списком правил (- action/resource/effect)".into());
    };
    for (i, rule) in rules.iter().enumerate() {
        let serde_yaml::Value::Mapping(m) = rule else {
            return Err(format!("permissions[{}]: правило должно быть картой action/resource/effect", i + 1));
        };
        let get = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        if get("action").is_empty() {
            return Err(format!("permissions[{}]: нет action", i + 1));
        }
        if !m.contains_key("resource") {
            return Err(format!("permissions[{}]: нет resource ('*' — все)", i + 1));
        }
        match get("effect").as_str() {
            "allow" | "ask" | "deny" => {}
            e => return Err(format!(
                "permissions[{}]: effect «{e}» не поддерживается (allow/ask/deny)", i + 1
            )),
        }
    }
    Ok(())
}

fn fm_str(meta: &serde_yaml::Mapping, key: &str) -> String {
    meta.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub async fn agents_list(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let dir = agents_dir(Path::new(&row.config_dir));
    let mut agents: Vec<Value> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            // Плоские файлы: agents/<имя>.md (frontmatter + Markdown).
            if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let name = match p.file_stem().and_then(|n| n.to_str()).map(str::to_string) {
                Some(n) if !n.starts_with('.') => n,
                _ => continue,
            };
            let content = match std::fs::read_to_string(&p) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let (meta, body) = parse_frontmatter(&content);
            agents.push(json!({
                "name": name,
                "title": fm_str(&meta, "title"),
                "description": fm_str(&meta, "description"),
                "mode": fm_str(&meta, "mode"),
                "model": fm_str(&meta, "model"),
                "frontmatter": serde_yaml::to_string(&meta).unwrap_or_default(),
                "body": body,
            }));
        }
    }
    agents.sort_by(|a, b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
    Ok(Json(json!({ "server": row.name, "dir": dir.to_string_lossy().to_string(), "agents": agents })))
}

#[derive(Debug, Deserialize)]
pub struct AgentFileBody {
    #[serde(default)]
    pub name: Option<String>,
    /// Полный YAML frontmatter (описание, mode, model, permissions и т.д.).
    /// Сохраняется как есть — правки полей не теряют остальные ключи.
    #[serde(default)]
    pub frontmatter: String,
    pub body: String,
}

fn render_agent_file(body: &AgentFileBody) -> String {
    let fm = body.frontmatter.trim();
    if fm.is_empty() {
        return format!("{}\n", body.body.trim_end());
    }
    // frontmatter без обрамляющих --- (клиент может прислать и с ними).
    let inner = fm.trim_start_matches("---").trim_end_matches("---").trim();
    format!("---\n{}\n---\n\n{}\n", inner, body.body.trim_end())
}

pub async fn agent_put(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, name)): AxPath<(String, String)>,
    Json(body): Json<AgentFileBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_name(&name) {
        return Err(BadRequest(
            "name: ^[a-z0-9_-]+$ (max 64)".into(),
        )
        .into_response());
    }
    // Валидация YAML до записи: не даём сломать файл невалидным frontmatter.
    if let Err(e) = validate_frontmatter(&body.frontmatter) {
        return Err(BadRequest(e).into_response());
    }
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let dir = agents_dir(Path::new(&row.config_dir));
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    let path = dir.join(format!("{name}.md"));
    let existed = path.is_file();
    std::fs::write(&path, render_agent_file(&body))
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    tracing::info!("opencode: agent {} saved for {}", name, row.name);
    audit::ensure_imported(Path::new(&row.config_dir));
    audit::record(
        &state, &ident.user_id, &ident.username, "oc-agent", &name,
        if existed { "update" } else { "create" }, &path,
    ).await;
    Ok(Json(json!({ "ok": true, "name": name, "path": path.to_string_lossy().to_string() })))
}

pub async fn agent_delete(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, name)): AxPath<(String, String)>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_name(&name) {
        return Err(BadRequest("invalid name".into()).into_response());
    }
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let path = agents_dir(Path::new(&row.config_dir)).join(format!("{name}.md"));
    if !path.is_file() {
        return Err(NotFound.into_response());
    }
    std::fs::remove_file(&path)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    audit::record(
        &state, &ident.user_id, &ident.username, "oc-agent", &name, "delete", &path,
    ).await;
    Ok(Json(json!({ "ok": true, "name": name })))
}

pub async fn skills_list(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let dir = skills_dir(Path::new(&row.config_dir));
    let mut skills: Vec<Value> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() || p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true) {
                continue;
            }
            let md = p.join("SKILL.md");
            if !md.is_file() {
                continue;
            }
            let content = match std::fs::read_to_string(&md) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let (meta, body) = parse_frontmatter(&content);
            skills.push(json!({
                "name": p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                "description": fm_str(&meta, "description"),
                "body": body,
            }));
        }
    }
    skills.sort_by(|a, b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
    Ok(Json(json!({ "server": row.name, "dir": dir.to_string_lossy().to_string(), "skills": skills })))
}

#[derive(Debug, Deserialize)]
pub struct SkillFileBody {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub body: String,
}

pub async fn skill_put(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, name)): AxPath<(String, String)>,
    Json(body): Json<SkillFileBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_skill_name(&name) {
        return Err(BadRequest(
            "name: ^[a-z0-9]+(-[a-z0-9]+)*$ (max 64)".into(),
        )
        .into_response());
    }
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let dir = skills_dir(Path::new(&row.config_dir)).join(&name);
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    let mut fm = String::from("---\n");
    fm.push_str(&format!("name: {name}\n"));
    if let Some(d) = &body.description {
        if !d.is_empty() {
            fm.push_str(&format!("description: {}\n", d.replace('"', "\\\"")));
        }
    }
    fm.push_str("---\n\n");
    fm.push_str(body.body.trim_end());
    fm.push('\n');
    let path = dir.join("SKILL.md");
    let existed = path.is_file();
    std::fs::write(&path, &fm)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    tracing::info!("opencode: skill {} saved for {}", name, row.name);
    audit::ensure_imported(Path::new(&row.config_dir));
    audit::record(
        &state, &ident.user_id, &ident.username, "oc-skill", &name,
        if existed { "update" } else { "create" }, &path,
    ).await;
    Ok(Json(json!({ "ok": true, "name": name, "path": path.to_string_lossy().to_string() })))
}

pub async fn skill_delete(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, name)): AxPath<(String, String)>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_skill_name(&name) {
        return Err(BadRequest("invalid name".into()).into_response());
    }
    let row = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        }
    };
    let dir = skills_dir(Path::new(&row.config_dir)).join(&name);
    if !dir.is_dir() {
        return Err(NotFound.into_response());
    }
    std::fs::remove_dir_all(&dir)
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    audit::record(
        &state, &ident.user_id, &ident.username, "oc-skill", &name, "delete", &dir,
    ).await;
    Ok(Json(json!({ "ok": true, "name": name })))
}

// ─── инструменты 1С (каталог + тест) ───────────────────────────────

fn tools_catalog_path(config_dir: &Path) -> PathBuf {
    config_dir.join("plugins").join("1c-tools").join("catalog.json")
}

/// Basic-креды сервера для синхронизации каталога.
pub async fn tools_sync(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let (_config_dir, onec_user, onec_password) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        let full = read_full(&db, &id);
        (row.config_dir, row.onec_user, full.map(|f| f.3).unwrap_or_default())
    };
    if onec_user.is_empty() || onec_password.is_empty() {
        return Err(BadRequest(
            "у сервера не заданы onec_user/onec_password (креды 1С для синхронизации)".into(),
        )
        .into_response());
    }
    // База: первая из bases, резолвим через мапу agent/bases.conf.
    let bases = {
        let db = state.db.lock().await;
        read_row(&db, &id).map(|r| r.bases).unwrap_or_default()
    };
    let base_url = resolve_base_url(&state, first_base(&bases).as_deref()).await;
    let rpc_url = match base_url {
        Some(u) => format!("{}/hs/mcp/rpc", u.trim_end_matches('/')),
        None => {
            return Err(BadRequest(
                "нет ни одной базы в bases, и её не удалось резолвить (bases.conf / .env)".into(),
            )
            .into_response())
        }
    };
    let payload = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    let resp = client
        .post(&rpc_url)
        .header("Content-Type", "application/json")
        .header("Authorization", basic_auth(&onec_user, &onec_password))
        .json(&payload)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("1С: {e}")).into_response())?;
    // ВАЖНО: статус ошибки НЕ прокидываем из ответа 1С — при 401 от базы
    // клиент админки сбрасывает токен сессии и показывает экран логина.
    // Ошибки 1С всегда → 502 (BAD_GATEWAY).
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let hint = if status.as_u16() == 401 && text.trim().is_empty() {
            " — проверьте onec_user/onec_password в настройках сервера OpenCode (в базе нет такого пользователя или неверный пароль)".to_string()
        } else {
            String::new()
        };
        let detail = if text.trim().is_empty() {
            String::new()
        } else {
            format!(" — {}", text.chars().take(500).collect::<String>())
        };
        return Err((
            StatusCode::BAD_GATEWAY,
            format!("1С tools/list ({rpc_url}): HTTP {status}{hint}{detail}"),
        )
            .into_response());
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("1С tools/list: ответ не JSON: {e}")).into_response())?;
    if body.get("error").is_some() {
        return Err((
            StatusCode::BAD_GATEWAY,
            format!(
                "1С tools/list: {}",
                serde_json::to_string(&body["error"]).unwrap_or_default()
            ),
        )
            .into_response());
    }
    let tools = body["result"]["tools"].clone();
    // Каталог рядом с плагином.
    let (path, token) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        let secret = crate::auth::jwt_secret_pub(&db);
        (
            tools_catalog_path(Path::new(&row.config_dir)),
            plugin_token(&secret, &row.name),
        )
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    }
    // Токен плагина кладём рядом с каталогом: плагин шлёт его в X-OpenCode-Token.
    let mut catalog = json!({ "generated_at": chrono::Utc::now().to_rfc3339(), "tools": tools.clone() });
    catalog["gateway_token"] = json!(token);
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&catalog).unwrap_or_default(),
    )
    .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    let count = tools.as_array().map(|a| a.len()).unwrap_or(0);
    tracing::info!("opencode: tools catalog synced for {} ({} tools)", id, count);
    Ok(Json(json!({ "ok": true, "count": count, "path": path.to_string_lossy().to_string(), "token": token })))
}

/// GET /servers/{id}/tools/catalog — имена инструментов из catalog.json
/// (без синхронизации). Пустой список, если каталог ещё не сгенерирован.
pub async fn tools_catalog(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let path = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => tools_catalog_path(Path::new(&r.config_dir)),
            None => return Err(NotFound.into_response()),
        }
    };
    let tools: Vec<Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v["tools"].as_array().cloned())
        .unwrap_or_default();
    Ok(Json(json!({ "tools": tools })))
}

fn first_base(bases: &[crate::opencode::gateway::OnecBase]) -> Option<String> {
    bases.first().map(|b| b.name.clone())
}

/// Резолв имени базы → URL публикации через agent/bases.conf + ONEC_BASES из .env.
async fn resolve_base_url(state: &Arc<AppState>, base: Option<&str>) -> Option<String> {
    let base = base?.trim();
    if base.is_empty() {
        return None;
    }
    let root = {
        let db = state.db.lock().await;
        crate::api::admin::agent_files::project_root(&db)
    };
    // bases.conf: "имя=url;..."
    if let Ok(raw) = std::fs::read_to_string(root.join("backend").join("bases.conf")) {
        for (name, url) in crate::api::admin::agent_files::parse_bases_lines_pub(&raw) {
            if name.eq_ignore_ascii_case(base) {
                return Some(url);
            }
        }
    }
    // ONEC_BASES из .env.
    let env_path = root.join(".env");
    if let Ok(text) = std::fs::read_to_string(&env_path) {
        for line in text.lines() {
            let t = line.trim().strip_prefix("export ").unwrap_or(line.trim());
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == "ONEC_BASES" {
                    let mut v = v.trim().to_string();
                    if v.len() >= 2
                        && ((v.starts_with('"') && v.ends_with('"'))
                            || (v.starts_with('\'') && v.ends_with('\'')))
                    {
                        v = v[1..v.len() - 1].to_string();
                    }
                    for (name, url) in crate::api::admin::agent_files::parse_bases_lines_pub(&v) {
                        if name.eq_ignore_ascii_case(base) {
                            return Some(url);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Тестовый вызов инструмента 1С под cred'ами сервера (без JWT — сервисный).
#[derive(Debug, Deserialize)]
pub struct ToolTestBody {
    pub tool: String,
    #[serde(default)]
    pub arguments: Option<Value>,
}

pub async fn tools_test(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
    Json(body): Json<ToolTestBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let (onec_user, onec_password, bases) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        let full = read_full(&db, &id);
        (row.onec_user, full.map(|f| f.3).unwrap_or_default(), row.bases)
    };
    if onec_user.is_empty() || onec_password.is_empty() {
        return Err(BadRequest(
            "у сервера не заданы onec_user/onec_password".into(),
        )
        .into_response());
    }
    let base_url = resolve_base_url(&state, first_base(&bases).as_deref()).await;
    let rpc_url = match base_url {
        Some(u) => format!("{}/hs/mcp/rpc", u.trim_end_matches('/')),
        None => {
            return Err(BadRequest(
                "база не найдена в мапе (bases.conf / .env)".into(),
            )
            .into_response())
        }
    };
    let payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": body.tool, "arguments": body.arguments.unwrap_or(json!({})) },
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| AppError::msg(e.to_string()).into_response())?;
    let started = std::time::Instant::now();
    let resp = client
        .post(&rpc_url)
        .header("Content-Type", "application/json")
        .header("Authorization", basic_auth(&onec_user, &onec_password))
        .json(&payload)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("1С: {e}")).into_response())?;
    let status = resp.status();
    // Статус 1С не прокидываем (см. tools_sync): ошибки → 502.
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err((
            StatusCode::BAD_GATEWAY,
            format!(
                "1С tools/call ({rpc_url}): HTTP {}{}",
                status,
                if text.trim().is_empty() {
                    String::new()
                } else {
                    format!(" — {}", text.chars().take(500).collect::<String>())
                }
            ),
        )
            .into_response());
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("1С tools/call: ответ не JSON: {e}")).into_response())?;
    Ok(Json(json!({
        "ok": true,
        "status": status.as_u16(),
        "elapsed_ms": started.elapsed().as_millis() as u64,
        "result": body,
    })))
}

// ─── генерация плагина тулзов 1С (config/<server>/plugins/1c-tools/index.ts) ─

/// Путь каталога плагинов OpenCode в конфиг-директории сервера.
fn plugins_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("plugins")
}

/// Генерация плагина 1c-tools (OpenCode v2 API: Plugin.define + ctx.tool.transform).
/// Каталог инструментов вшивается в index.ts литералом — без fs/fetch в setup,
/// чтобы активация не подвисала. Вызовы идут через шлюз /onec/rpc с
/// X-OpenCode-Token + sessionID; шлюз подставляет JWT пользователя 1С (RLS).
fn generate_plugin(
    config_dir: &Path,
    catalog_json: &str,
    server_name: &str,
    gateway_url: &str,
    plugin_token: &str,
    pepek: Option<&str>,
) -> Result<usize, String> {
    let dir = plugins_dir(config_dir).join("1c-tools");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("mkdir plugins/1c-tools: {e}"))?;

    let catalog: Value = serde_json::from_str(catalog_json)
        .map_err(|e| format!("parse catalog: {e}"))?;
    let tools = catalog["tools"].as_array().cloned().unwrap_or_default();

    let mut entries = Vec::new();
    for t in &tools {
        let name = match t.get("name").and_then(|v| v.as_str()) {
            Some(n) if !n.is_empty() => n,
            _ => continue,
        };
        let desc_owned = t.get("description").and_then(|v| v.as_str()).map(|s| s.to_string())
            .unwrap_or_else(|| format!("Инструмент 1С: {name}"));
        let schema = t.get("inputSchema").cloned().unwrap_or(Value::Null);
        entries.push(format!(
            "  {{ name: {}, description: {}, input: {} }}",
            serde_json::to_string(name).unwrap_or_default(),
            serde_json::to_string(&desc_owned).unwrap_or_default(),
            serde_json::to_string(&schema).unwrap_or_else(|_| "null".into()),
        ));
    }

    let src = format!(
        r#"// Плагин 1c-tools (OpenCode v2): инструменты базы {server} как нативные тулзы.
// Сгенерировано админкой ai-1c-server — не редактировать вручную: кнопка
// «Сгенерировать плагин» перезапишет файл. Вызовы идут через шлюз /onec/rpc,
// который подставляет JWT пользователя 1С из реестра сессий (per-user RLS).
// Доступ к каждому тулзу гейтится правилами permissions: action «onec_<имя>»,
// resource «*» — настраивается в админке, вкладка Агенты → Разрешения.
// Префикс сервера (onec_{server}_) намеренно НЕ используется: UI и правила
// агентов работают с onec_<имя>; у каждого OpenCode-сервера одна база,
// контейнеры раздельные — изоляция по базам не нужна.
import {{ Plugin }} from "@opencode/plugin";

const GATEWAY = {gateway_url_json};
const TOKEN = {token_json};
// PEPK-токен: пароль шлюза (X-Onec-Pepek) — доверенный канал контейнера.
// Пусто, если пароль шлюза не задан.
const PEPK = {pepek_json};

const CATALOG: Array<{{ name: string; description: string; input: any }}> = [
{entries}
];

function rpcText(v: any): string {{
  if (v == null) return "(пустой ответ)";
  if (typeof v === "string") return v;
  const c = v?.result?.content;
  if (Array.isArray(c)) {{
    return c.map((b: any) => (b && typeof b.text === "string" ? b.text : JSON.stringify(b))).join("\n");
  }}
  if (v.error) return `ОШИБКА 1С: ${{JSON.stringify(v.error)}}`;
  return JSON.stringify(v);
}}

export default Plugin.define({{
  id: "onec-tools",
  async setup(ctx) {{
    await ctx.tool.transform((editor) => {{
      editor.namespace({{ name: "onec", description: `Инструменты 1С, база {server}` }});
      for (const t of CATALOG) {{
        editor.add({{
          name: t.name,
          description: t.description,
          input: t.input ?? {{ type: "object", properties: {{}} }},
          options: {{ namespace: "onec", codemode: false }},
          execute: async (input: any, context: any) => {{
            try {{
              // Разрешения OpenCode: правило action «onec_<имя>» (или
              // глобальное «*») — allow/ask/deny как у штатных тулзов.
              await ctx.permission.assert({{ sessionID: context.sessionID, action: "onec_" + t.name, resources: ["*"] }});
              const headers: Record<string, string> = {{ "Content-Type": "application/json", "X-OpenCode-Token": TOKEN }};
              if (PEPK) headers["X-Onec-Pepek"] = PEPK;
              const r = await fetch(GATEWAY + "/onec/rpc", {{
                method: "POST",
                headers,
                body: JSON.stringify({{ session_id: context.sessionID, params: {{ name: t.name, arguments: input }} }}),
                signal: context.signal,
              }});
              const v = await r.json().catch(() => null);
              if (!r.ok) return {{ content: `ОШИБКА шлюза ${{r.status}}: ${{v?.error ?? JSON.stringify(v)}}`, metadata: {{ error: true }} }};
              return {{ content: rpcText(v) }};
            }} catch (e: any) {{
              if (context?.signal?.aborted || e?.name === "AbortError") return {{ content: "ОТМЕНЕНО пользователем" }};
              return {{ content: `ОШИБКА вызова 1С: ${{String(e?.message || e)}}`, metadata: {{ error: true }} }};
            }}
          }},
        }});
      }}
    }});
  }},
}});
"#,
        server = server_name,
        gateway_url_json = serde_json::to_string(gateway_url).unwrap_or_default(),
        token_json = serde_json::to_string(plugin_token).unwrap_or_default(),
        pepek_json = serde_json::to_string(pepek.unwrap_or("")).unwrap_or_default(),
        entries = entries.join(",\n"),
    );

    std::fs::write(dir.join("index.ts"), src)
        .map_err(|e| format!("write index.ts: {e}"))?;

    // package.json в конфиг-директории: зависимость @opencode/plugin.
    let pkg_path = config_dir.join("package.json");
    let mut pkg: Value = std::fs::read_to_string(&pkg_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({ "name": format!("opencode-config-{server_name}"), "private": true }));
    let deps = pkg
        .get_mut("dependencies")
        .and_then(|d| d.as_object_mut())
        .map(|d| {
            d.insert("@opencode/plugin".into(), json!("2.1.4"));
            d.remove("@opencode-ai/plugin");
            true
        })
        .unwrap_or(false);
    if !deps {
        pkg["dependencies"] = json!({ "@opencode/plugin": "2.1.4" });
    }
    std::fs::write(&pkg_path, serde_json::to_string_pretty(&pkg).unwrap_or_default())
        .map_err(|e| format!("write package.json: {e}"))?;

    Ok(entries.len())
}

pub async fn tools_generate(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let (config_dir, catalog_path, name, gateway_url, token, pepek) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        let secret = crate::auth::jwt_secret_pub(&db);
        (
            row.config_dir.clone(),
            tools_catalog_path(Path::new(&row.config_dir)),
            row.name.clone(),
            crate::opencode::gateway_url(&db),
            crate::opencode::plugin_token(&secret, &row.name),
            crate::opencode::gateway_password(&db),
        )
    };
    let catalog_json = std::fs::read_to_string(&catalog_path)
        .map_err(|e| AppError::msg(format!("каталог не найден: {e}")).into_response())?;
    let config_dir = Path::new(&config_dir);
    match generate_plugin(config_dir, &catalog_json, &name, &gateway_url, &token, pepek.as_deref()) {
        Ok(count) => {
            audit::ensure_imported(config_dir);
            // Аудит: плагин (index.ts) + каталог (catalog.json).
            let plugin_file = plugins_dir(config_dir).join("1c-tools").join("index.ts");
            if plugin_file.is_file() {
                audit::record(
                    &state, &ident.user_id, &ident.username, "oc-tools", &name, "generate", &plugin_file,
                ).await;
            }
            Ok(Json(json!({
                "ok": true,
                "count": count,
                "dir": plugins_dir(config_dir).join("1c-tools").to_string_lossy().to_string(),
                // Для проверки устаревания плагина в tools_apply.
                "gateway": gateway_url.clone(),
                "token": token.clone(),
            })))
        }
        Err(e) => Err(AppError::msg(e).into_response()),
    }
}

/// Одна кнопка: sync (1С → catalog.json) + generate (index.ts) + restart контейнера.
/// Если каталог не менялся — рестарт пропускаем (флаг restarted=false).
pub async fn tools_apply(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;

    // 1. Каталог до синхронизации (для сравнения).
    let catalog_path = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => tools_catalog_path(Path::new(&r.config_dir)),
            None => return Err(NotFound.into_response()),
        }
    };
    let old_tools: Option<Vec<Value>> = std::fs::read_to_string(&catalog_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v["tools"].as_array().cloned());

    // 2. Sync: 1С → catalog.json (пишет сам).
    let sync_resp = tools_sync(State(state.clone()), AxPath(id.clone())).await;
    let sync_val = match sync_resp {
        Ok(Json(v)) => v,
        Err(r) => return Err(r),
    };

    // 3. Generate: catalog.json → plugins/1c-tools/index.ts.
    let gen_resp = tools_generate(
        State(state.clone()),
        Extension(ident.clone()),
        AxPath(id.clone()),
    )
    .await;
    let gen_val = match gen_resp {
        Ok(Json(v)) => v,
        Err(r) => return Err(r),
    };

    // 4. Рестарт контейнера — только если каталог реально изменился ИЛИ плагин
    // не перегенерирован с актуальными константами (PEPK/GATEWAY/TOKEN).
    let new_tools: Vec<Value> = std::fs::read_to_string(&catalog_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v["tools"].as_array().cloned())
        .unwrap_or_default();
    let catalog_changed = match &old_tools {
        None => true, // каталога не было — считаем изменённым
        Some(old) => old.len() != new_tools.len()
            || old.iter().zip(new_tools.iter()).any(|(a, b)| a["name"] != b["name"]),
    };
    let plugin_file = catalog_path.parent().map(|p| p.join("plugins/1c-tools/index.ts"));
    let plugin_stale = match &plugin_file {
        Some(p) if p.is_file() => {
            // Плагин устарел, если нет маркера текущей генерации. Маркер — строка
            // с PEPK-константой (появилась в версии с PEPK) и/или GATEWAY/TOKEN.
            let src = std::fs::read_to_string(p).unwrap_or_default();
            let has_pepek = src.contains("const PEPK");
            let gateway_now = gen_val.get("gateway").and_then(|v| v.as_str()).unwrap_or_default();
            let token_now = gen_val.get("token").and_then(|v| v.as_str()).unwrap_or_default();
            let has_gateway = if gateway_now.is_empty() { true } else { src.contains(&format!("const GATEWAY = \"{}\"", gateway_now)) };
            let has_token = if token_now.is_empty() { true } else { src.contains(&format!("const TOKEN = \"{}\"", token_now)) };
            !(has_pepek && has_gateway && has_token)
        }
        _ => false, // файла нет — рестарт не поможет, сгенерировали только что
    };
    let changed = catalog_changed || plugin_stale;
    let mut restarted = false;
    if changed {
        let row = {
            let db = state.db.lock().await;
            read_row(&db, &id)
        };
        match row {
            Some(r) if !r.compose_service.is_empty() => {
                let root = {
                    let db = state.db.lock().await;
                    project_root(&db)
                };
                if root.join("docker-compose.yml").is_file() {
                    // Имя сервиса в compose может отличаться от поля (например,
                    // server-ka2 против ka2) — пробовали точное имя и префикс.
                    let service = r.compose_service.as_str();
                    let candidates: Vec<String> = if service.is_empty() {
                        vec![]
                    } else {
                        let mut v = vec![service.to_string()];
                        for prefix in ["server-", "opencode-"] {
                            let c = format!("{prefix}{service}");
                            if !v.contains(&c) {
                                v.push(c);
                            }
                        }
                        v
                    };
                    let mut tried: Vec<String> = vec![];
                    for svc in candidates {
                        let (ok, text) = compose(
                            &root,
                            &["restart", svc.as_str()],
                        )
                        .await
                        .map_err(|e| AppError::msg(e).into_response())?;
                        tried.push(format!("{svc}: ok={ok}"));
                        if ok {
                            restarted = true;
                            break;
                        }
                    }
                    if !restarted && !tried.is_empty() {
                        return Err(AppError::msg(format!(
                            "docker compose restart не удался: {}",
                            tried.join("; ")
                        ))
                        .into_response());
                    }
                }
            }
            _ => {} // без compose-сервиса — рестарт не делаем (плагин подхватится при следующем старте)
        }
    }

    Ok(Json(json!({
        "ok": true,
        "synced": sync_val["count"],
        "generated": gen_val["count"],
        "changed": changed,
        "restarted": restarted,
        "dir": gen_val["dir"],
    })))
}

/// Установка зависимостей плагина (@opencode/plugin) в node_modules конфиг-директории.
pub async fn tools_install_deps(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let config_dir = {
        let db = state.db.lock().await;
        match read_row(&db, &id) {
            Some(r) => r.config_dir.clone(),
            None => return Err(NotFound.into_response()),
        }
    };
    let dir = Path::new(&config_dir);
    if !dir.join("node_modules/@opencode/plugin").exists() {
        let out = match tokio::time::timeout(
            std::time::Duration::from_secs(300),
            tokio::process::Command::new("npm")
                .arg("install")
                .args(["--no-audit", "--no-fund"])
                .current_dir(dir)
                .output(),
        )
        .await
        {
            Ok(out) => out.map_err(|e| AppError::msg(format!("npm install: {e}"))),
            Err(_) => return Err(AppError::msg("npm install: таймаут 300с").into_response()),
        };
        let out = match out {
            Ok(o) => o,
            Err(e) => return Err(e.into_response()),
        };
        if !out.status.success() {
            return Err(AppError::msg(format!(
                "npm install: {}",
                String::from_utf8_lossy(&out.stderr).chars().take(400).collect::<String>()
            ))
            .into_response());
        }
    }
    Ok(Json(json!({ "ok": true, "dir": dir.join("node_modules").to_string_lossy().to_string() })))
}

/// Токен тулзов сервера (для отладки/проверки).
pub async fn plugin_token_endpoint(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let db = state.db.lock().await;
    let row = match read_row(&db, &id) {
        Some(r) => r,
        None => return Err(NotFound.into_response()),
    };
    let secret = crate::auth::jwt_secret_pub(&db);
    Ok(Json(json!({ "token": plugin_token(&secret, &row.name) })))
}

// ─── проекты сервера (projects/<server>/<project>) ──────────────────

/// Путь пакета плагина внутри контейнера OpenCode (config_dir монтируется в
/// `/root/.config/opencode`; один экземпляр плагина на сервер).
const ENV_AUTH_PACKAGE: &str = "/root/.config/opencode/plugins/mcp-env-auth";
/// Ассеты плагина mcp-env-auth вшиваются в бинарник.
const ENV_AUTH_SERVER_TS: &str = include_str!("../../assets/opencode-plugins/mcp-env-auth/server.ts");
const ENV_AUTH_PACKAGE_JSON: &str = include_str!("../../assets/opencode-plugins/mcp-env-auth/package.json");

/// Имя проекта — один безопасный сегмент пути (без `/`, `\`, `..` и скрытых).
fn valid_project_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && !name.contains("..")
}

fn projects_dir(root: &Path, server_name: &str) -> PathBuf {
    root.join("projects").join(server_name)
}

fn project_dir(root: &Path, server_name: &str, project: &str) -> PathBuf {
    projects_dir(root, server_name).join(project)
}

fn project_config_path(dir: &Path) -> PathBuf {
    dir.join(".opencode").join("opencode.jsonc")
}

/// Разбор JSONC-конфига проекта (с комментариями/хвостовыми запятыми).
/// Требует корневой объект: битые файлы (два корневых объекта и т.п.) — ошибка.
fn parse_project_config(text: &str) -> Result<Value, String> {
    let stripped = strip_jsonc(text)?;
    let v: Value = serde_json::from_str(&stripped).map_err(|e| e.to_string())?;
    if !v.is_object() {
        return Err("ожидается JSON-объект".into());
    }
    Ok(v)
}

fn env_auth_installed(cfg: &Value) -> bool {
    cfg.get("plugins")
        .and_then(|p| p.as_array())
        .map(|arr| {
            arr.iter()
                .any(|e| e.get("package").and_then(|v| v.as_str()) == Some(ENV_AUTH_PACKAGE))
        })
        .unwrap_or(false)
}

fn mcp_server_names(cfg: &Value) -> Vec<String> {
    cfg.get("mcp")
        .and_then(|m| m.get("servers"))
        .and_then(|s| s.as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

/// Объект по ключу: отсутствующий создаётся, не-объект — ошибка.
fn ensure_object_mut<'a>(
    parent: &'a mut serde_json::Map<String, Value>,
    key: &str,
    what: &str,
) -> Result<&'a mut serde_json::Map<String, Value>, String> {
    if !parent.contains_key(key) {
        parent.insert(key.to_string(), json!({}));
    }
    parent
        .get_mut(key)
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| format!("{what}: ожидается JSON-объект"))
}

fn base64_encode(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn is_eacces(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(13)
}

/// Контейнер запущенного compose-сервиса (docker compose ps -q). `None` —
/// сервис не задан или контейнер остановлен.
async fn compose_service_of(root: &Path, service: &str, profile: &str) -> Result<Option<String>, String> {
    if service.trim().is_empty() {
        return Ok(None);
    }
    let root_s = root.to_string_lossy().to_string();
    let mut args: Vec<String> = vec![
        "compose".into(),
        "--project-directory".into(),
        root_s,
    ];
    if !profile.trim().is_empty() {
        args.push("--profile".into());
        args.push(profile.to_string());
    }
    args.push("ps".into());
    args.push("-q".into());
    args.push(service.to_string());
    let out = tokio::time::timeout(
        CMD_TIMEOUT,
        tokio::process::Command::new("docker")
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output(),
    )
    .await
    .map_err(|_| "docker compose ps: таймаут 120с".to_string())?
    .map_err(|e| format!("docker compose ps: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "docker compose ps {}: {}",
            service,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .map(|s| s.to_string()))
}

/// Запись файла в контейнер через `docker exec` (fallback при EACCES на хосте).
/// Содержимое передаётся base64-аргументом — без проблем с кавычками/переводами.
async fn docker_exec_write(container_id: &str, container_path: &str, content: &str) -> Result<(), String> {
    let parent = Path::new(container_path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("/");
    let encoded = base64_encode(content.as_bytes());
    let script = format!(
        "mkdir -p {} && printf '%s' '{}' | base64 -d > {}",
        sh_single_quote(parent),
        encoded,
        sh_single_quote(container_path),
    );
    let out = tokio::time::timeout(
        CMD_TIMEOUT,
        tokio::process::Command::new("docker")
            .args(["exec", container_id, "sh", "-c", &script])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output(),
    )
    .await
    .map_err(|_| "docker exec: таймаут 120с".to_string())?
    .map_err(|e| format!("docker exec: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "docker exec запись {}: {}",
            container_path,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Сначала пишем на хост; при EACCES (каталоги проекта часто root:root из
/// контейнера) — через `docker exec` в запущенный контейнер сервиса.
async fn write_project_file(
    root: &Path,
    service: &str,
    profile: &str,
    host_path: &Path,
    container_path: &str,
    content: &str,
) -> Result<(), String> {
    let host_try = (|| -> std::io::Result<()> {
        if let Some(parent) = host_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(host_path, content)
    })();
    match host_try {
        Ok(()) => Ok(()),
        Err(e) if is_eacces(&e) => {
            let cid = compose_service_of(root, service, profile).await?.ok_or_else(|| {
                format!(
                    "нет прав на запись {} (EACCES), а контейнер сервиса «{}» не запущен — запустите сервер или исправьте права",
                    host_path.display(),
                    if service.trim().is_empty() { "не задан" } else { service }
                )
            })?;
            docker_exec_write(&cid, container_path, content).await
        }
        Err(e) => Err(format!("запись {}: {e}", host_path.display())),
    }
}

/// GET /api/admin/opencode/servers/{id}/projects — список проектов сервера.
pub async fn projects_list(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let (row, root) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        let root = project_root(&db);
        (row, root)
    };
    let dir = projects_dir(&root, &row.name);
    let plugin_dir = plugins_dir(Path::new(&row.config_dir)).join("mcp-env-auth");
    let plugin_files = plugin_dir.join("server.ts").is_file() && plugin_dir.join("package.json").is_file();
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !valid_project_name(&name) {
                continue;
            }
            names.push(name);
        }
    }
    names.sort();
    let mut projects = Vec::new();
    for name in names {
        let pdir = dir.join(&name);
        let cfg_path = project_config_path(&pdir);
        let has_config = cfg_path.is_file();
        let has_env = pdir.join(".env").is_file();
        let mut config_error: Option<String> = None;
        let mut env_auth = false;
        let mut mcp_servers: Vec<String> = Vec::new();
        if has_config {
            match std::fs::read_to_string(&cfg_path) {
                Ok(text) => match parse_project_config(&text) {
                    Ok(cfg) => {
                        env_auth = env_auth_installed(&cfg);
                        mcp_servers = mcp_server_names(&cfg);
                    }
                    Err(e) => config_error = Some(e),
                },
                Err(e) => config_error = Some(format!("read: {e}")),
            }
        }
        projects.push(json!({
            "name": name,
            "has_config": has_config,
            "has_env": has_env,
            "config_error": config_error,
            "env_auth": env_auth,
            "mcp_servers": mcp_servers,
        }));
    }
    Ok(Json(json!({
        "server": row.name,
        "dir": dir.to_string_lossy().to_string(),
        "plugin_files": plugin_files,
        "projects": projects,
    })))
}

/// GET /api/admin/opencode/servers/{id}/projects/{project}/config.
pub async fn project_config_get(
    State(state): State<Arc<AppState>>,
    AxPath((id, project)): AxPath<(String, String)>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_project_name(&project) {
        return Err(BadRequest("некорректное имя проекта".into()).into_response());
    }
    let (row, root) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        (row, project_root(&db))
    };
    let pdir = project_dir(&root, &row.name, &project);
    if !pdir.is_dir() {
        return Err(NotFound.into_response());
    }
    let has_env = pdir.join(".env").is_file();
    let path = project_config_path(&pdir);
    if !path.is_file() {
        return Ok(Json(json!({
            "exists": false, "content": null, "error": null,
            "has_env": has_env, "env_auth": false, "mcp_servers": [],
        })));
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| AppError::msg(format!("чтение {}: {e}", path.display())).into_response())?;
    match parse_project_config(&content) {
        Ok(cfg) => {
            let normalized = format!("{}\n", serde_json::to_string_pretty(&cfg).unwrap_or_default());
            Ok(Json(json!({
                "exists": true,
                "content": normalized,
                "error": null,
                "has_env": has_env,
                "env_auth": env_auth_installed(&cfg),
                "mcp_servers": mcp_server_names(&cfg),
            })))
        }
        Err(e) => Ok(Json(json!({
            "exists": true,
            "content": content,
            "error": e,
            "has_env": has_env,
            "env_auth": false,
            "mcp_servers": [],
        }))),
    }
}

/// PUT /api/admin/opencode/servers/{id}/projects/{project}/config.
pub async fn project_config_put(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, project)): AxPath<(String, String)>,
    Json(body): Json<ConfigBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_project_name(&project) {
        return Err(BadRequest("некорректное имя проекта".into()).into_response());
    }
    let cfg = match parse_project_config(&body.content) {
        Ok(c) => c,
        Err(e) => return Err(BadRequest(format!("некорректный JSON: {e}")).into_response()),
    };
    let normalized = format!("{}\n", serde_json::to_string_pretty(&cfg).unwrap_or_default());
    let (row, root) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        (row, project_root(&db))
    };
    let pdir = project_dir(&root, &row.name, &project);
    if !pdir.is_dir() {
        return Err(NotFound.into_response());
    }
    let path = project_config_path(&pdir);
    let container_path = format!("/work/{project}/.opencode/opencode.jsonc");
    write_project_file(
        &root,
        &row.compose_service,
        &row.compose_profile,
        &path,
        &container_path,
        &normalized,
    )
    .await
    .map_err(|e| AppError::msg(e).into_response())?;
    tracing::info!("opencode: project config saved for {}/{} ({})", row.name, project, path.display());
    audit::record(
        &state,
        &ident.user_id,
        &ident.username,
        "oc-project-config",
        &format!("{}/{}", row.name, project),
        "update",
        &path,
    )
    .await;
    Ok(Json(json!({ "ok": true, "path": path.to_string_lossy().to_string() })))
}

#[derive(Debug, Default, Deserialize)]
pub struct EnvAuthInstallBody {
    /// Имя MCP-сервера (ключ mcp.servers и options.servers). Пусто — все
    /// существующие mcp.servers проекта.
    #[serde(default)]
    pub mcp_name: Option<String>,
    /// URL для новой записи mcp.servers.<mcp_name> (если её ещё нет).
    #[serde(default)]
    pub mcp_url: Option<String>,
}

/// POST /api/admin/opencode/servers/{id}/projects/{project}/env-auth/install —
/// ставит плагин mcp-env-auth в config_dir сервера и вливает его запись +
/// mcp.servers в проектный opencode.jsonc (pretty-print, без дублей).
pub async fn env_auth_install(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, project)): AxPath<(String, String)>,
    Json(body): Json<EnvAuthInstallBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_project_name(&project) {
        return Err(BadRequest("некорректное имя проекта".into()).into_response());
    }
    let (row, root) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        (row, project_root(&db))
    };
    let pdir = project_dir(&root, &row.name, &project);
    if !pdir.is_dir() {
        return Err(NotFound.into_response());
    }
    let cfg_path = project_config_path(&pdir);
    let created = !cfg_path.is_file();
    let mut cfg = if created {
        json!({})
    } else {
        let text = std::fs::read_to_string(&cfg_path)
            .map_err(|e| AppError::msg(format!("чтение {}: {e}", cfg_path.display())).into_response())?;
        match parse_project_config(&text) {
            Ok(c) => c,
            Err(e) => {
                return Err(BadRequest(format!("opencode.jsonc проекта содержит ошибку: {e}")).into_response())
            }
        }
    };
    // Какие MCP-серверы получают заголовок Authorization.
    let requested = body.mcp_name.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let target_names: Vec<String> = match requested {
        Some(n) => vec![n.to_string()],
        None => mcp_server_names(&cfg),
    };
    let cfg_obj = cfg.as_object_mut().unwrap();
    if target_names.is_empty() {
        return Err(BadRequest(
            "укажите MCP-сервер (mcp_name) — в конфиге проекта нет mcp.servers".into(),
        )
        .into_response());
    }
    let mcp_url = body.mcp_url.as_deref().map(str::trim).filter(|s| !s.is_empty());
    for name in &target_names {
        let mcp = ensure_object_mut(cfg_obj, "mcp", "mcp")
            .map_err(|e| BadRequest(e).into_response())?;
        let servers = ensure_object_mut(mcp, "servers", "mcp.servers")
            .map_err(|e| BadRequest(e).into_response())?;
        if !servers.contains_key(name) {
            let url = match mcp_url {
                Some(u) => u.to_string(),
                None => {
                    return Err(BadRequest(format!(
                        "не задан URL для mcp.servers.{name} (mcp_url)"
                    ))
                    .into_response())
                }
            };
            servers.insert(
                name.clone(),
                json!({
                    "type": "remote",
                    "url": url,
                    "oauth": false,
                    "disabled": false,
                }),
            );
        }
    }

    // plugins[]: одна запись с нашим package (дубликаты убираем).
    if !cfg_obj.contains_key("plugins") {
        cfg_obj.insert("plugins".into(), json!([]));
    }
    let plugins_val = cfg_obj.get_mut("plugins").unwrap();
    let plugins = match plugins_val.as_array_mut() {
        Some(a) => a,
        None => return Err(BadRequest("plugins: ожидается JSON-массив".into()).into_response()),
    };
    let mut kept: Vec<Value> = Vec::with_capacity(plugins.len() + 1);
    let mut insert_at: Option<usize> = None;
    for entry in std::mem::take(plugins) {
        let is_ours =
            entry.get("package").and_then(|v| v.as_str()) == Some(ENV_AUTH_PACKAGE);
        if is_ours {
            if insert_at.is_none() {
                insert_at = Some(kept.len());
                kept.push(entry);
            }
            // дубликат — отбрасываем
        } else {
            kept.push(entry);
        }
    }
    let pos = match insert_at {
        Some(i) => i,
        None => {
            kept.push(json!({ "package": ENV_AUTH_PACKAGE }));
            kept.len() - 1
        }
    };
    {
        let entry = kept[pos]
            .as_object_mut()
            .ok_or_else(|| BadRequest("plugins: элемент не объект".into()).into_response())?;
        entry.insert("package".into(), json!(ENV_AUTH_PACKAGE));
        let options = ensure_object_mut(entry, "options", "plugins[].options")
            .map_err(|e| BadRequest(e).into_response())?;
        options.insert("envFile".to_string(), json!(".env"));
        options.insert("onMissing".to_string(), json!("disable"));
        options.insert("watch".to_string(), json!(true));
        let pservers = ensure_object_mut(options, "servers", "plugins[].options.servers")
            .map_err(|e| BadRequest(e).into_response())?;
        for name in &target_names {
            if !pservers.get(name).map(|v| v.is_object()).unwrap_or(false) {
                pservers.insert(name.clone(), json!({ "headers": {} }));
            }
            let spec = pservers.get_mut(name).unwrap().as_object_mut().unwrap();
            let headers = ensure_object_mut(spec, "headers", "plugins[].options.servers[].headers")
                .map_err(|e| BadRequest(e).into_response())?;
            headers.insert("Authorization".into(), json!("Bearer ${AI1C_TOKEN}"));
        }
    }
    *plugins = kept;

    // Файлы плагина в конфиг-каталог сервера (одна копия на сервер).
    let plugin_host_dir = plugins_dir(Path::new(&row.config_dir)).join("mcp-env-auth");
    let server_ts_path = plugin_host_dir.join("server.ts");
    let package_json_path = plugin_host_dir.join("package.json");
    write_project_file(
        &root,
        &row.compose_service,
        &row.compose_profile,
        &server_ts_path,
        "/root/.config/opencode/plugins/mcp-env-auth/server.ts",
        ENV_AUTH_SERVER_TS,
    )
    .await
    .map_err(|e| AppError::msg(format!("плагин mcp-env-auth: {e}")).into_response())?;
    write_project_file(
        &root,
        &row.compose_service,
        &row.compose_profile,
        &package_json_path,
        "/root/.config/opencode/plugins/mcp-env-auth/package.json",
        ENV_AUTH_PACKAGE_JSON,
    )
    .await
    .map_err(|e| AppError::msg(format!("плагин mcp-env-auth: {e}")).into_response())?;

    // Проектный opencode.jsonc — pretty-print (ассеты плагина — тем же коммитом).
    let config_text = format!("{}\n", serde_json::to_string_pretty(&cfg).unwrap_or_default());
    let container_cfg = format!("/work/{project}/.opencode/opencode.jsonc");
    write_project_file(
        &root,
        &row.compose_service,
        &row.compose_profile,
        &cfg_path,
        &container_cfg,
        &config_text,
    )
    .await
    .map_err(|e| AppError::msg(e).into_response())?;
    tracing::info!("opencode: mcp-env-auth installed for {}/{}", row.name, project);
    audit::record_files(
        &state,
        &ident.user_id,
        &ident.username,
        "oc-project-config",
        &format!("{}/{}", row.name, project),
        "update",
        &[&cfg_path, &server_ts_path, &package_json_path],
    )
    .await;
    Ok(Json(json!({
        "ok": true,
        "path": cfg_path.to_string_lossy().to_string(),
        "created": created,
        "has_env": pdir.join(".env").is_file(),
        "env_auth": true,
        "mcp_servers": target_names,
    })))
}

/// POST /api/admin/opencode/servers/{id}/projects/{project}/env-auth/uninstall —
/// убирает запись плагина mcp-env-auth из проектного opencode.jsonc.
pub async fn env_auth_uninstall(
    State(state): State<Arc<AppState>>,
    Extension(ident): Extension<crate::auth::AuthIdentity>,
    AxPath((id, project)): AxPath<(String, String)>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    if !valid_project_name(&project) {
        return Err(BadRequest("некорректное имя проекта".into()).into_response());
    }
    let (row, root) = {
        let db = state.db.lock().await;
        let row = match read_row(&db, &id) {
            Some(r) => r,
            None => return Err(NotFound.into_response()),
        };
        (row, project_root(&db))
    };
    let pdir = project_dir(&root, &row.name, &project);
    if !pdir.is_dir() {
        return Err(NotFound.into_response());
    }
    let cfg_path = project_config_path(&pdir);
    if !cfg_path.is_file() {
        return Ok(Json(json!({ "ok": true, "removed": false })));
    }
    let text = std::fs::read_to_string(&cfg_path)
        .map_err(|e| AppError::msg(format!("чтение {}: {e}", cfg_path.display())).into_response())?;
    let mut cfg = match parse_project_config(&text) {
        Ok(c) => c,
        Err(e) => {
            return Err(BadRequest(format!("opencode.jsonc проекта содержит ошибку: {e}")).into_response())
        }
    };
    let (removed, empty_plugins) = match cfg.get_mut("plugins") {
        Some(v) => match v.as_array_mut() {
            Some(arr) => {
                let before = arr.len();
                arr.retain(|e| e.get("package").and_then(|v| v.as_str()) != Some(ENV_AUTH_PACKAGE));
                (before != arr.len(), arr.is_empty())
            }
            None => return Err(BadRequest("plugins: ожидается JSON-массив".into()).into_response()),
        },
        None => (false, false),
    };
    if !removed {
        return Ok(Json(json!({ "ok": true, "removed": false })));
    }
    if empty_plugins {
        cfg.as_object_mut().unwrap().remove("plugins");
    }
    let config_text = format!("{}\n", serde_json::to_string_pretty(&cfg).unwrap_or_default());
    let container_cfg = format!("/work/{project}/.opencode/opencode.jsonc");
    write_project_file(
        &root,
        &row.compose_service,
        &row.compose_profile,
        &cfg_path,
        &container_cfg,
        &config_text,
    )
    .await
    .map_err(|e| AppError::msg(e).into_response())?;
    tracing::info!("opencode: mcp-env-auth uninstalled for {}/{}", row.name, project);
    audit::record(
        &state,
        &ident.user_id,
        &ident.username,
        "oc-project-config",
        &format!("{}/{}", row.name, project),
        "update",
        &cfg_path,
    )
    .await;
    Ok(Json(json!({ "ok": true, "removed": true })))
}

// ─── сессии (реестр шлюза) ─────────────────────────────────────────

pub async fn sessions_list() -> Json<Value> {
    let entries = crate::opencode::gateway::sessions_snapshot();
    Json(json!({ "count": entries.len(), "sessions": entries }))
}

#[derive(Debug, Deserialize)]
pub struct SessionDropBody {
    pub session_id: String,
}

pub async fn session_drop(
    Json(body): Json<SessionDropBody>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let ok = crate::opencode::gateway::drop_session(&body.session_id);
    if !ok {
        return Err(NotFound.into_response());
    }
    Ok(Json(json!({ "ok": true, "session_id": body.session_id })))
}

// ─── сессии OpenCode (все: активные + закрытые) ─────────────────────

#[derive(Debug, Deserialize)]
pub struct ServerSessionsQuery {
    /// Сколько последних сессий отдавать (по умолчанию 200).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// session_id из пути запроса в opencode_requests (/api/session/{id}/prompt).
fn sid_from_path(path: &str) -> Option<String> {
    path.strip_prefix("/api/session/")
        .and_then(|rest| rest.split('/').next())
        .filter(|s| !s.is_empty() && s.starts_with("ses_"))
        .map(str::to_string)
}

/// Привязка сессии → (пользователь 1С, база): объединение реестра шлюза
/// (живые, в памяти) и истории запросов из БД (permanently). Реестр важнее —
/// он свежий; БД добирает закрытые сессии.
fn session_bindings(db: &crate::db::Database) -> std::collections::HashMap<String, (Option<String>, Option<String>)> {
    let mut map = std::collections::HashMap::new();
    // 1. История из opencode_requests: последнее по ts на session_id.
    if let Ok(mut stmt) = db.conn.prepare(
        "SELECT path, user_id, base FROM opencode_requests ORDER BY id DESC") {
        let rows: Vec<(String, Option<String>, Option<String>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .flatten()
            .collect();
        for (path, user_id, base) in rows {
            if let Some(sid) = sid_from_path(&path) {
                map.entry(sid)
                    .or_insert((user_id.clone(), base.filter(|b| !b.is_empty())));
            }
        }
    }
    // 2. Реестр шлюза (без JWT, только user/base) — поверх истории.
    for e in crate::opencode::gateway::sessions_snapshot() {
        let sid = e.get("session_id").and_then(|v| v.as_str()).unwrap_or_default();
        if sid.is_empty() { continue; }
        map.insert(
            sid.to_string(),
            (
                e.get("user").and_then(|v| v.as_str()).map(String::from),
                e.get("base").and_then(|v| v.as_str()).map(String::from),
            ),
        );
    }
    map
}

/// GET /opencode/servers/{id}/sessions — все сессии сервера OpenCode
/// (активные и закрытые) из его API + привязка пользователя 1С/базы.
pub async fn server_sessions(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
    Query(q): Query<ServerSessionsQuery>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let limit = q.limit.unwrap_or(200).min(1000);
    let (url, username, password) = {
        let db = state.db.lock().await;
        match read_full(&db, &id) {
            Some((u, un, p, _)) => (u.trim_end_matches('/').to_string(), un, p),
            None => return Err(NotFound.into_response()),
        }
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build();
    let resp = match client.as_ref() {
        Ok(c) => c
            .get(format!("{url}/api/session"))
            .basic_auth(username.clone(), Some(password.clone()))
            .send()
            .await,
        Err(_) => return Err(StatusCode::BAD_GATEWAY.into_response()),
    };
    let v: Value = match resp {
        Ok(r) if r.status().is_success() => match r.json().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("opencode sessions: не удалось разобрать ответ {}: {e}", url);
                return Err(StatusCode::BAD_GATEWAY.into_response());
            }
        },
        Ok(r) => {
            let status = r.status();
            tracing::warn!("opencode sessions: {} /api/session → {}", url, status);
            return Err(status.into_response());
        }
        Err(e) => {
            tracing::warn!("opencode sessions: {} недоступен: {e}", url);
            return Err(StatusCode::BAD_GATEWAY.into_response());
        }
    };
    let arr = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    let bindings = {
        let db = state.db.lock().await;
        session_bindings(&db)
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    // «Активна» — была активна в последние 5 минут (idle ≈ время последнего события).
    const ACTIVE_WINDOW_MS: u64 = 5 * 60 * 1000;
    let mut sessions: Vec<Value> = Vec::new();
    // Сортировка по убыванию даты обновления (updated → idle → created).
    let mut sorted: Vec<&Value> = arr.iter().collect();
    sorted.sort_by(|a, b| {
        let key = |v: &Value| -> u64 {
            v.get("time").and_then(|t| t.get("updated"))
                .or_else(|| v.get("time").and_then(|t| t.get("idle")))
                .or_else(|| v.get("time").and_then(|t| t.get("created")))
                .and_then(|x| x.as_u64())
                .unwrap_or(0)
        };
        key(b).cmp(&key(a))
    });
    for s in sorted.iter().take(limit) {
        let sid = s.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let idle = s.get("time").and_then(|t| t.get("idle")).and_then(|v| v.as_u64());
        let active = idle.map(|i| now_ms.saturating_sub(i) <= ACTIVE_WINDOW_MS).unwrap_or(false);
        let (user, base) = bindings.get(&sid).cloned().unwrap_or((None, None));
        sessions.push(json!({
            "id": sid,
            "title": s.get("title"),
            "agent": s.get("agent"),
            "model": s.get("model").and_then(|m| m.get("id")).and_then(|v| v.as_str()),
            "provider": s.get("model").and_then(|m| m.get("providerID")).and_then(|v| v.as_str()),
            "created": s.get("time").and_then(|t| t.get("created")),
            "updated": s.get("time").and_then(|t| t.get("updated")),
            "idle": idle,
            "viewed": s.get("time").and_then(|t| t.get("viewed")),
            "outcome": s.get("outcome"),
            "active": active,
            "tokens_in": s.get("tokens").and_then(|t| t.get("input")).and_then(|v| v.as_u64()),
            "tokens_out": s.get("tokens").and_then(|t| t.get("output")).and_then(|v| v.as_u64()),
            "cost": s.get("cost"),
            "user": user,
            "base": base,
        }));
    }
    Ok(Json(json!({ "count": sessions.len(), "sessions": sessions })))
}

/// GET /opencode/servers/{id}/sessions/{sid}/messages — диалог сессии.
pub async fn server_session_messages(
    State(state): State<Arc<AppState>>,
    AxPath((id, sid)): AxPath<(String, String)>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    let (url, username, password) = {
        let db = state.db.lock().await;
        match read_full(&db, &id) {
            Some((u, un, p, _)) => (u.trim_end_matches('/').to_string(), un, p),
            None => return Err(NotFound.into_response()),
        }
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build();
    let resp = match client.as_ref() {
        Ok(c) => c
            .get(format!("{url}/api/session/{sid}/message"))
            .basic_auth(username.clone(), Some(password.clone()))
            .send()
            .await,
        Err(_) => return Err(StatusCode::BAD_GATEWAY.into_response()),
    };
    let v: Value = match resp {
        Ok(r) if r.status().is_success() => match r.json().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("opencode messages: не удалось разобрать ответ {}: {e}", url);
                return Err(StatusCode::BAD_GATEWAY.into_response());
            }
        },
        Ok(r) => {
            let status = r.status();
            tracing::warn!("opencode messages: {} /api/session/{}/message → {}", url, sid, status);
            return Err(status.into_response());
        }
        Err(e) => {
            tracing::warn!("opencode messages: {} недоступен: {e}", url);
            return Err(StatusCode::BAD_GATEWAY.into_response());
        }
    };
    let arr = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    // Нормализуем сообщения для UI (только читабельные поля).
    let mut messages: Vec<Value> = Vec::new();
    // API отдаёт сообщения от новых к старым — обращаем порядок, чтобы диалог
    // читался сверху вниз (user → assistant → user → …).
    for m in arr.iter().rev() {
        let typ = m.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if typ == "idle" || typ == "system" { continue; }
        let role = if typ == "user" { "user" } else { "assistant" };
        // Текст: user — поле text; assistant — массив content (text-части).
        let mut text = String::new();
        if let Some(t) = m.get("text").and_then(|v| v.as_str()) {
            text.push_str(t);
        } else if let Some(parts) = m.get("content").and_then(|c| c.as_array()) {
            for p in parts {
                if p.get("type").and_then(|v| v.as_str()) == Some("text") {
                    if !text.is_empty() { text.push('\n'); }
                    text.push_str(p.get("text").and_then(|v| v.as_str()).unwrap_or_default());
                }
            }
        }
        // Tool calls: assistant content parts с type="tool".
        let mut tools: Vec<Value> = Vec::new();
        if let Some(parts) = m.get("content").and_then(|c| c.as_array()) {
            for p in parts {
                if p.get("type").and_then(|v| v.as_str()) == Some("tool") {
                    let name = p.get("name").and_then(|v| v.as_str()).unwrap_or("?");
                    let status = p.get("state").and_then(|s| s.get("status")).and_then(|v| v.as_str()).unwrap_or("");
                    let call_id = p.get("callID").and_then(|v| v.as_str());

                    // Аргументы вызова.
                    let input = p.get("state").and_then(|s| s.get("input")).cloned();

                    // Результат: склеить все text parts из state.content[].
                    let mut output = String::new();
                    if let Some(content_parts) = p.get("state").and_then(|s| s.get("content")).and_then(|c| c.as_array()) {
                        for cp in content_parts {
                            if cp.get("type").and_then(|v| v.as_str()) == Some("text") {
                                if !output.is_empty() { output.push('\n'); }
                                output.push_str(cp.get("text").and_then(|v| v.as_str()).unwrap_or_default());
                            }
                        }
                    }
                    let truncated = p.get("state").and_then(|s| s.get("metadata")).and_then(|m2| m2.get("truncated")).and_then(|v| v.as_bool()).unwrap_or(false);

                    // Длительность: time.completed - time.created.
                    let duration_ms = p.get("time").and_then(|t| t.get("completed")).and_then(|v| v.as_i64())
                        .zip(p.get("time").and_then(|t| t.get("created")).and_then(|v| v.as_i64()))
                        .map(|(end, start)| end.saturating_sub(start));

                    tools.push(json!({
                        "name": name,
                        "status": status,
                        "call_id": call_id,
                        "input": input,
                        "output": if output.is_empty() { Value::Null } else { Value::String(output) },
                        "duration_ms": duration_ms,
                        "truncated": truncated,
                    }));
                }
            }
        }
        messages.push(json!({
            "role": role,
            "text": text,
            "time": m.get("time").and_then(|t| t.get("created")),
            "agent": m.get("agent"),
            "model": m.get("model").and_then(|m2| m2.get("id")).and_then(|v| v.as_str()),
            "tools": tools,
        }));
    }
    Ok(Json(json!({ "count": messages.len(), "messages": messages })))
}

// ─── токен AI-1C (анонимный режим) ──────────────────────────────────

#[derive(Debug, Serialize)]
pub struct Ai1cTokenStatus {
    pub token_set: bool,
}

#[derive(Debug, Deserialize)]
pub struct Ai1cTokenBody {
    /// Пустая строка — очистить токен (выключить анонимный допуск).
    pub token: String,
}

/// GET /api/admin/opencode/ai1c/token — только флаг, сам токен не отдаётся.
pub async fn ai1c_token_get(State(state): State<Arc<AppState>>) -> Json<Ai1cTokenStatus> {
    let db = state.db.lock().await;
    Json(Ai1cTokenStatus {
        token_set: crate::opencode::ai1c_token(&db).is_some(),
    })
}

/// PUT /api/admin/opencode/ai1c/token — сохранить/очистить токен.
pub async fn ai1c_token_put(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Ai1cTokenBody>,
) -> Result<Json<Ai1cTokenStatus>, axum::response::Response> {
    use axum::response::IntoResponse;
    let token = body.token.trim().to_string();
    if token.len() > 256 {
        return Err(BadRequest("токен слишком длинный (макс 256)".into()).into_response());
    }
    let db = state.db.lock().await;
    if let Err(e) = db.conn.execute(
        "INSERT INTO server_settings (key, value) VALUES ('ai1c_ai_token', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![token],
    ) {
        return Err(AppError::msg(format!("db: {e}")).into_response());
    }
    Ok(Json(Ai1cTokenStatus { token_set: !token.is_empty() }))
}

// ─── логи обращений к шлюзу ──────────────────────────────────────────

/// GET /api/admin/opencode/logs?limit= — обращения к шлюзу :9020 из общего
/// кольцевого буфера логов (target ai_1c_server::opencode).
pub async fn logs(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Json<Vec<crate::log_buffer::LogEntry>> {
    let limit: usize = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(300);
    Json(state.logs.entries(None, limit, None, Some("ai_1c_server::opencode")))
}

// ─── статистика запросов (opencode_requests) ────────────────────────

/// GET /api/admin/opencode/stats?from=&to=&client=&base= — список промптов
/// и сводка (по клиентам 1С/AI-1C, по базам, по серверам). Период — ISO UTC
/// (ts в таблице хранится в том же формате, строковое сравнение корректно).
pub async fn stats(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Json<Value> {
    let from = q.get("from").cloned().filter(|v| !v.is_empty());
    let to = q.get("to").cloned().filter(|v| !v.is_empty());
    let client = q.get("client").cloned().filter(|v| !v.is_empty() && v != "all");
    let base = q.get("base").cloned().filter(|v| !v.is_empty());
    let limit: usize = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(50).clamp(1, 500);
    let offset: usize = q.get("offset").and_then(|v| v.parse().ok()).unwrap_or(0);

    // WHERE-условия (строковые — ts ISO UTC сортируется лексикографически).
    let mut where_clauses: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = &from {
        where_clauses.push(format!("ts >= ?{}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &to {
        where_clauses.push(format!("ts <= ?{}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &client {
        where_clauses.push(format!("client = ?{}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &base {
        where_clauses.push(format!("base = ?{}", params.len() + 1));
        params.push(v.clone());
    }
    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", where_clauses.join(" AND "))
    };

    let data = {
        let db = state.db.lock().await;
        let mut total: i64 = 0;
        let mut by_client: Vec<(String, i64)> = Vec::new();
        let mut by_base: Vec<(String, i64)> = Vec::new();
        let mut by_server: Vec<(String, i64)> = Vec::new();
        let mut items: Vec<Value> = Vec::new();

        let str_params: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p as &dyn rusqlite::ToSql).collect();

        {
            let sql = format!("SELECT COUNT(*) FROM opencode_requests{where_sql}");
            if let Ok(mut s) = db.conn.prepare(&sql) {
                total = s.query_row(str_params.as_slice(), |r| r.get(0)).unwrap_or(0);
            }
        }

        let group = |table_col: &str, out: &mut Vec<(String, i64)>| {
            let sql = format!(
                "SELECT COALESCE({table_col}, ''), COUNT(*) FROM opencode_requests{where_sql} \
                 GROUP BY COALESCE({table_col}, '') ORDER BY COUNT(*) DESC LIMIT 50"
            );
            if let Ok(mut s) = db.conn.prepare(&sql) {
                if let Ok(rows) = s.query_map(str_params.as_slice(), |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                    for row in rows.flatten() {
                        out.push(row);
                    }
                }
            }
        };

        let mut by_agent: Vec<(String, i64)> = Vec::new();
        group("client", &mut by_client);
        group("base", &mut by_base);
        group("server", &mut by_server);
        group("agent", &mut by_agent);

        // Суммарные токены за период (по заполненным строкам).
        let mut tokens_in_total: i64 = 0;
        let mut tokens_out_total: i64 = 0;
        {
            let sql = format!(
                "SELECT COALESCE(SUM(tokens_in), 0), COALESCE(SUM(tokens_out), 0) FROM opencode_requests{where_sql}"
            );
            if let Ok(mut s) = db.conn.prepare(&sql) {
                if let Ok((a, b)) = s.query_row(str_params.as_slice(), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
                    tokens_in_total = a;
                    tokens_out_total = b;
                }
            }
        }

        let sql = format!(
            "SELECT id, ts, client, user_id, base, server, path, status, prompt, agent, tokens_in, tokens_out, duration_ms \
             FROM opencode_requests{where_sql} ORDER BY ts DESC, id DESC LIMIT ?{} OFFSET ?{}",
            params.len() + 1,
            params.len() + 2
        );
        if let Ok(mut s) = db.conn.prepare(&sql) {
            let limit_i = limit as i64;
            let offset_i = offset as i64;
            let all_params: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p as &dyn rusqlite::ToSql)
                .chain(std::iter::once(&limit_i as &dyn rusqlite::ToSql))
                .chain(std::iter::once(&offset_i as &dyn rusqlite::ToSql))
                .collect();
            if let Ok(rows) = s.query_map(all_params.as_slice(), |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "ts": r.get::<_, String>(1)?,
                    "client": r.get::<_, String>(2)?,
                    "user_id": r.get::<_, Option<String>>(3)?,
                    "base": r.get::<_, Option<String>>(4)?,
                    "server": r.get::<_, String>(5)?,
                    "path": r.get::<_, String>(6)?,
                    "status": r.get::<_, i32>(7)?,
                    "prompt": r.get::<_, Option<String>>(8)?,
                    "agent": r.get::<_, Option<String>>(9)?,
                    "tokens_in": r.get::<_, Option<i64>>(10)?,
                    "tokens_out": r.get::<_, Option<i64>>(11)?,
                    "duration_ms": r.get::<_, Option<i64>>(12)?,
                }))
            }) {
                for row in rows.flatten() {
                    items.push(row);
                }
            }
        }

        json!({
            "total": total,
            "items": items,
            "by_client": by_client.into_iter().map(|(k, v)| json!({"key": k, "count": v})).collect::<Vec<_>>(),
            "by_base": by_base.into_iter().map(|(k, v)| json!({"key": k, "count": v})).collect::<Vec<_>>(),
            "by_server": by_server.into_iter().map(|(k, v)| json!({"key": k, "count": v})).collect::<Vec<_>>(),
            "by_agent": by_agent.into_iter().map(|(k, v)| json!({"key": k, "count": v})).collect::<Vec<_>>(),
            "tokens_in_total": tokens_in_total,
            "tokens_out_total": tokens_out_total,
        })
    };

    Json(json!({ "ok": true, "data": data }))
}

// ─── статус ─────────────────────────────────────────────────────────

pub async fn status(State(state): State<Arc<AppState>>) -> Json<Value> {
    let (root, gw_url, port, env) = {
        let db = state.db.lock().await;
        (project_root(&db), gateway_url(&db), super::gateway_port(), env_kind(&db).to_string())
    };
    let alive = super::gateway_alive(port).await;
    // Живость каждого сервера: GET /global/health.
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build();
    let rows: Vec<(String, String, String)> = {
        let db = state.db.lock().await;
        let mut stmt = db
            .conn
            .prepare("SELECT id, name, url FROM opencode_servers ORDER BY name")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .flatten()
            .collect()
    };
    let secret = {
        let db = state.db.lock().await;
        crate::auth::jwt_secret_pub(&db)
    };
    let mut servers: Vec<Value> = Vec::new();
    for (id, name, url) in &rows {
        let healthy = match client.as_ref() {
            Ok(c) => c
                .get(format!("{url}/global/health"))
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false),
            Err(_) => false,
        };
        let config_dir = {
            let db = state.db.lock().await;
            read_row(&db, id).map(|r| r.config_dir.clone()).unwrap_or_default()
        };
        let cfg_path = Path::new(&config_dir);
        // Токен плагина устарел, если в index.ts зашито значение, не совпадающее
        // с HMAC от ТЕКУЩЕГО JWT_SECRET (ротация секрета инвалидирует токен —
        // шлюз отдаст 401 «неверный токен плагина», пока не нажато «Применить»).
        let plugin_file = cfg_path.join("plugins/1c-tools/index.ts");
        let (plugin_generated, plugin_stale) = match std::fs::read_to_string(&plugin_file) {
            Ok(src) => {
                let expected = crate::opencode::plugin_token(&secret, name);
                let stale = !expected.is_empty() && !src.contains(&format!("const TOKEN = \"{}\"", expected));
                (true, stale)
            }
            Err(_) => (false, false),
        };
        servers.push(json!({
            "id": id,
            "name": name,
            "url": url,
            "healthy": healthy,
            "plugin_generated": plugin_generated,
            "plugin_stale": plugin_stale,
            "deps_installed": cfg_path.join("node_modules/@opencode/plugin").exists(),
        }));
    }
    let (password_set, session_count) = {
        let db = state.db.lock().await;
        let pw = crate::opencode::gateway_password(&db).is_some();
        (pw, super::gateway::sessions_snapshot().len())
    };
    let (maintenance_mode, maintenance_message) = {
        let db = state.db.lock().await;
        (crate::opencode::maintenance_mode(&db), crate::opencode::maintenance_message(&db))
    };
    Json(json!({
        "project_root": root.to_string_lossy().to_string(),
        "gateway_url": gw_url,
        "port": port,
        "env": env,
        "alive": alive,
        "password_set": password_set,
        "session_count": session_count,
        "maintenance_mode": maintenance_mode,
        "maintenance_message": maintenance_message,
        "servers": servers,
    }))
}

/// GET /servers/{id}/mcp-options — enabled MCP servers (name, transport, running)
/// for the ConfigTab picker. RBAC: section `opencode`.
pub async fn mcp_options(
    State(state): State<Arc<AppState>>,
    AxPath(id): AxPath<String>,
) -> Result<Json<Value>, axum::response::Response> {
    use axum::response::IntoResponse;
    // Validate server exists (404 if not).
    {
        let db = state.db.lock().await;
        if read_row(&db, &id).is_none() {
            return Err(NotFound.into_response());
        }
    }
    let rows: Vec<(String, String, String)> = {
        let db = state.db.lock().await;
        let prepared = db.conn.prepare(
            "SELECT id, name, transport FROM mcp_servers WHERE enabled = 1 ORDER BY name",
        );
        match prepared {
            Ok(mut stmt) => stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map(|r| r.flatten().collect())
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    };
    let mut servers = Vec::new();
    for (sid, name, transport) in rows {
        servers.push(json!({
            "name": name,
            "transport": transport,
            "running": state.mcp.is_running(&sid).await,
        }));
    }
    Ok(Json(json!({ "servers": servers })))
}

// ─── agent access control (per-user restrictions) ──────────────────

/// GET /api/admin/opencode/agent-access — list all user access records.
pub async fn agent_access_list(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    let db = state.db.lock().await;
    let mut stmt = db
        .conn
        .prepare("SELECT user_login, agents, updated_at FROM opencode_agent_access ORDER BY user_login")
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("db: {e}") })),
            ).into_response()
        })?;

    let mut records = Vec::new();
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("query: {e}") })),
            ).into_response()
        })?;

    for row in rows.flatten() {
        let agents: serde_json::Value = serde_json::from_str(&row.1).unwrap_or(json!([]));
        records.push(json!({
            "user_login": row.0,
            "agents": agents,
            "updated_at": row.2,
        }));
    }

    Ok(Json(json!({ "records": records })))
}

/// GET /api/admin/opencode/agent-access/{user_login} — get access for one user.
pub async fn agent_access_get(
    State(state): State<Arc<AppState>>,
    AxPath(user_login): AxPath<String>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    let db = state.db.lock().await;
    let result = db.conn.query_row(
        "SELECT agents, updated_at FROM opencode_agent_access WHERE user_login = ?1",
        [&user_login],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    );

    match result {
        Ok((agents_json, updated_at)) => {
            let agents: serde_json::Value =
                serde_json::from_str(&agents_json).unwrap_or(json!([]));
            Ok(Json(json!({
                "user_login": user_login,
                "agents": agents,
                "updated_at": updated_at,
            })))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            // No record = all agents allowed.
            Ok(Json(json!({
                "user_login": user_login,
                "agents": null,
                "updated_at": null,
            })))
        }
        Err(e) => Err((
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("db: {e}") })),
        ).into_response()),
    }
}

/// PUT /api/admin/opencode/agent-access/{user_login} — set access for one user.
pub async fn agent_access_put(
    State(state): State<Arc<AppState>>,
    AxPath(user_login): AxPath<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    let agents = body.get("agents").cloned().unwrap_or(json!([]));
    if !agents.is_array() {
        return Err((
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "error": "agents must be an array" })),
        ).into_response());
    }

    let agents_json = serde_json::to_string(&agents).unwrap_or_else(|_| "[]".to_string());
    let db = state.db.lock().await;
    db.conn
        .execute(
            "INSERT OR REPLACE INTO opencode_agent_access (user_login, agents, updated_at) VALUES (?1, ?2, datetime('now'))",
            rusqlite::params![&user_login, &agents_json],
        )
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("db: {e}") })),
            ).into_response()
        })?;

    Ok(Json(json!({
        "ok": true,
        "user_login": user_login,
        "agents": agents,
    })))
}

/// DELETE /api/admin/opencode/agent-access/{user_login} — remove access record (restore all).
pub async fn agent_access_delete(
    State(state): State<Arc<AppState>>,
    AxPath(user_login): AxPath<String>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    let db = state.db.lock().await;
    db.conn
        .execute(
            "DELETE FROM opencode_agent_access WHERE user_login = ?1",
            [&user_login],
        )
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("db: {e}") })),
            ).into_response()
        })?;

    Ok(Json(json!({ "ok": true, "user_login": user_login })))
}

/// GET /api/admin/opencode/onec-users — list users from 1C bases.
pub async fn onec_users_list(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    let db = state.db.lock().await;
    let mut stmt = db
        .conn
        // Пользователи с настроенным доступом (есть запись в opencode_agent_access) — первыми.
        .prepare(
            "SELECT u.id, u.username, u.source_base FROM onec_users u \
             LEFT JOIN opencode_agent_access a ON LOWER(u.username) = LOWER(a.user_login) \
             ORDER BY CASE WHEN a.user_login IS NOT NULL THEN 0 ELSE 1 END, u.username"
        )
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("db: {e}") })),
            ).into_response()
        })?;

    let mut users = Vec::new();
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("query: {e}") })),
            ).into_response()
        })?;

    for row in rows.flatten() {
        users.push(json!({
            "id": row.0,
            "username": row.1,
            "source_base": row.2,
        }));
    }

    Ok(Json(json!({ "users": users })))
}

/// POST /api/admin/opencode/onec-users/sync — sync users from all enabled bases.
pub async fn onec_users_sync(
    State(state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, axum::response::Response> {
    use axum::http::StatusCode;

    // Собираем URL и имена всех включённых баз + креденшелы из .env.
    let (bases, username, password) = {
        let db = state.db.lock().await;
        let mut stmt = db
            .conn
            .prepare("SELECT name, url FROM bases_published WHERE enabled = 1 ORDER BY name")
            .unwrap();
        let bases: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .flatten()
            .collect();

        // Креденшелы из .env проекта агента.
        let root = super::super::api::admin::agent_files::project_root(&db);
        let username = super::super::api::admin::agent_files::dotenv_value_pub(&root, "MCP_ONEC_USERNAME")
            .unwrap_or_default();
        let password = super::super::api::admin::agent_files::dotenv_value_pub(&root, "MCP_ONEC_PASSWORD")
            .unwrap_or_default();

        (bases, username, password)
    };

    if username.is_empty() || password.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "в .env проекта нет MCP_ONEC_USERNAME/MCP_ONEC_PASSWORD"
            })),
        )
            .into_response());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| {
            (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": format!("http client: {e}") })))
                .into_response()
        })?;

    let mut total_new = 0u32;
    let mut errors: Vec<String> = Vec::new();

    for (base_name, base_url) in &bases {
        let rpc_url = format!("{}/hs/mcp/rpc", base_url.trim_end_matches('/'));
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "get_users", "arguments": {} },
        });

        let resp = match client
            .post(&rpc_url)
            .basic_auth(&username, Some(&password))
            .json(&payload)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("{base_name}: недоступна ({e})"));
                continue;
            }
        };

        let status = resp.status();
        let body: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("{base_name}: не-JSON ответ (HTTP {status}): {e}"));
                continue;
            }
        };

        if !status.is_success() {
            errors.push(format!("{base_name}: HTTP {status}"));
            continue;
        }

        // Парсим result.content[0].text → {"users": "a, b, c"}
        let text = match body
            .get("result")
            .and_then(|r| r.get("content"))
            .and_then(|c| c.get(0))
            .and_then(|b| b.get("text"))
            .and_then(|t| t.as_str())
        {
            Some(t) => t,
            None => {
                errors.push(format!("{base_name}: нет result.content[0].text в ответе"));
                continue;
            }
        };

        let inner: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("{base_name}: ответ get_users не JSON: {e}"));
                continue;
            }
        };

        let raw_users = match inner.get("users").and_then(|u| u.as_str()) {
            Some(s) => s,
            None => {
                errors.push(format!("{base_name}: нет поля users в ответе"));
                continue;
            }
        };

        // Дедуп внутри ответа базы + INSERT OR IGNORE по LOWER(username).
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let db = state.db.lock().await;
        for part in raw_users.split(',') {
            let u = part.trim().to_string();
            if u.is_empty() || !seen.insert(u.to_lowercase()) {
                continue;
            }
            let id = uuid::Uuid::new_v4().to_string();
            let _ = db.conn.execute(
                "INSERT OR IGNORE INTO onec_users (id, username, source_base) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, &u, base_name],
            );
            // Проверяем действительно ли вставили (IGNORE может пропустить дубликат).
            let exists: bool = db
                .conn
                .query_row(
                    "SELECT COUNT(*) > 0 FROM onec_users WHERE LOWER(username) = LOWER(?1)",
                    [&u],
                    |row| row.get(0),
                )
                .unwrap_or(false);
            if exists {
                total_new += 1;
            }
        }
    }

    Ok(Json(serde_json::json!({
        "ok": true,
        "bases_processed": bases.len(),
        "new_users_added": total_new,
        "errors": errors,
    })))
}

// ─── routes ─────────────────────────────────────────────────────────

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/servers", get(list).post(create))
        .route("/servers/next-port", get(next_port_preview))
        .route(
            "/servers/{id}",
            get(get_by_id).put(update).delete(delete),
        )
        .route("/servers/{id}/up", post(up))
        .route("/servers/{id}/stop", post(stop))
        .route("/servers/{id}/restart", post(restart))
        .route("/servers/{id}/logs", get(server_logs))
        .route(
            "/servers/{id}/config",
            get(config_get).put(config_put),
        )
        .route("/servers/{id}/projects", get(projects_list))
        .route(
            "/servers/{id}/projects/{project}/config",
            get(project_config_get).put(project_config_put),
        )
        .route(
            "/servers/{id}/projects/{project}/env-auth/install",
            post(env_auth_install),
        )
        .route(
            "/servers/{id}/projects/{project}/env-auth/uninstall",
            post(env_auth_uninstall),
        )
        .route("/servers/{id}/config/models", get(config_models_get))
        .route("/servers/{id}/mcp-options", get(mcp_options))
        .route("/servers/{id}/agents", get(agents_list))
        .route("/servers/{id}/agents/{name}", put(agent_put))
        .route("/servers/{id}/agents/{name}", axum::routing::delete(agent_delete))
        .route("/servers/{id}/skills", get(skills_list))
        .route("/servers/{id}/skills/{name}", put(skill_put))
        .route("/servers/{id}/skills/{name}", axum::routing::delete(skill_delete))
        .route("/servers/{id}/tools/sync", post(tools_sync))
        .route("/servers/{id}/tools/catalog", get(tools_catalog))
        .route("/servers/{id}/tools/generate", post(tools_generate))
        .route("/servers/{id}/tools/apply", post(tools_apply))
        .route("/servers/{id}/tools/install-deps", post(tools_install_deps))
        .route("/servers/{id}/tools/test", post(tools_test))
        .route("/servers/{id}/plugin/token", get(plugin_token_endpoint))
        .route("/sessions", get(sessions_list))
        .route("/sessions/drop", post(session_drop))
        .route("/servers/{id}/sessions", get(server_sessions))
        .route(
            "/servers/{id}/sessions/{sid}/messages",
            get(server_session_messages),
        )
        // Статистика по сессиям (секция dashboard — см. auth::section_for).
        .merge(crate::opencode::stats::routes())
        .route("/ai1c/token", get(ai1c_token_get).put(ai1c_token_put))
        .route("/logs", get(logs))
        .route("/stats", get(stats))
        .route("/status", get(status))
        // Agent access control (per-user restrictions)
        .route("/agent-access", get(agent_access_list))
        .route(
            "/agent-access/{user_login}",
            get(agent_access_get).put(agent_access_put).delete(agent_access_delete),
        )
        // 1C users sync for access management
        .route("/onec-users", get(onec_users_list))
        .route("/onec-users/sync", post(onec_users_sync))
}
