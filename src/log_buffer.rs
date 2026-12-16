//! In-memory ring buffer of `tracing` events, exposed via `GET /api/admin/logs`.
//!
//! Captures everything the server logs (startup, MCP lifecycle, MCP stderr,
//! admin errors) without depending on the log file location.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde::Serialize;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::Layer;

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub ts: String,
    pub level: String,
    pub target: String,
    pub msg: String,
}

#[derive(Debug, Clone)]
pub struct LogBuffer {
    inner: Arc<Mutex<VecDeque<LogEntry>>>,
    cap: usize,
    db_writer: Arc<Mutex<Option<rusqlite::Connection>>>,
}

impl LogBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(VecDeque::with_capacity(cap.min(10000)))),
            cap,
            db_writer: Arc::new(Mutex::new(None)),
        }
    }

    /// Подключить запись в SQLite (вызывается после открытия БД).
    pub fn attach_db(&self, conn: rusqlite::Connection) {
        if let Ok(mut guard) = self.db_writer.lock() {
            *guard = Some(conn);
        }
    }

    pub fn push(&self, entry: LogEntry) {
        if let Ok(mut q) = self.inner.lock() {
            while q.len() >= self.cap {
                q.pop_front();
            }
            q.push_back(entry.clone());
        }

        // Асинхронная запись в SQLite (если подключена).
        if let Ok(guard) = self.db_writer.lock() {
            if let Some(conn) = guard.as_ref() {
                let _ = conn.execute(
                    "INSERT INTO logs (ts, level, target, msg) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![entry.ts, entry.level, entry.target, entry.msg],
                );
            }
        }
    }

    pub fn clear(&self) {
        if let Ok(mut q) = self.inner.lock() {
            q.clear();
        }
    }

    /// Newest last. `level` is a minimum severity ("warn" → warn + error).
    /// `target` is a prefix match ("ai_1c_server::mcp" covers `::session`, ...).
    pub fn entries(
        &self,
        level: Option<Level>,
        limit: usize,
        search: Option<&str>,
        target: Option<&str>,
    ) -> Vec<LogEntry> {
        let q = match self.inner.lock() {
            Ok(q) => q,
            Err(_) => return Vec::new(),
        };
        let limit = limit.clamp(1, 2000);
        let needle = search.map(|s| s.to_lowercase());
        let target_prefix = target.map(|s| s.to_string());
        q.iter()
            .filter(|e| {
                if let Some(min) = &level {
                    if severity(&e.level) > severity(&min.to_string()) {
                        return false;
                    }
                }
                if let Some(n) = &needle {
                    let hay = format!("{} {} {}", e.target, e.msg, e.level).to_lowercase();
                    if !hay.contains(n) {
                        return false;
                    }
                }
                if let Some(t) = &target_prefix {
                    if !e.target.starts_with(t.as_str()) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .take(limit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }

    pub fn layer<S: Subscriber>(&self) -> LogBufferLayer {
        LogBufferLayer { buf: self.clone() }
    }

    /// Distinct sorted targets, only our own crate (empty prefix pruned).
    pub fn targets(&self) -> Vec<String> {
        let q = match self.inner.lock() {
            Ok(q) => q,
            Err(_) => return Vec::new(),
        };
        let mut set = std::collections::BTreeSet::new();
        for e in q.iter() {
            if e.target.starts_with("ai_1c_server") {
                set.insert(e.target.clone());
            }
        }
        set.into_iter().collect()
    }

    /// Чтение истории логов из SQLite (пагинация по limit).
    pub fn history(
        &self,
        level: Option<Level>,
        limit: usize,
        search: Option<&str>,
        target: Option<&str>,
        offset: i64,
    ) -> Vec<LogEntry> {
        let guard = match self.db_writer.lock() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };
        let conn = match guard.as_ref() {
            Some(c) => c,
            None => return Vec::new(),
        };

        let mut sql = String::from("SELECT ts, level, target, msg FROM logs");
        let mut conditions = Vec::new();
        let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if let Some(min_level) = &level {
            let min_sev = severity(&min_level.to_string());
            let levels = match min_sev {
                0 => vec!["ERROR"],
                1 => vec!["ERROR", "WARN"],
                2 => vec!["ERROR", "WARN", "INFO"],
                3 => vec!["ERROR", "WARN", "INFO", "DEBUG"],
                _ => vec!["ERROR", "WARN", "INFO", "DEBUG", "TRACE"],
            };
            conditions.push(format!("level IN ({})", levels.iter().map(|_| "?").collect::<Vec<_>>().join(",")));
            params.extend(levels.into_iter().map(|s| Box::new(s.to_string()) as Box<dyn rusqlite::types::ToSql>));
        }

        if let Some(t) = &target {
            conditions.push("target LIKE ?".to_string());
            params.push(Box::new(format!("{}%", t)));
        }

        if let Some(n) = &search {
            conditions.push("(msg LIKE ? OR target LIKE ?)".to_string());
            let needle = format!("%{}%", n.to_lowercase());
            params.push(Box::new(needle.clone()));
            params.push(Box::new(needle));
        }

        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }

        sql.push_str(" ORDER BY id DESC LIMIT ? OFFSET ?");
        let limit_u32 = (limit as u32).max(1);
        params.push(Box::new(limit_u32));
        params.push(Box::new(offset.max(0)));

        let mut stmt = match conn.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };

        let param_refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            Ok(LogEntry {
                ts: row.get(0)?,
                level: row.get(1)?,
                target: row.get(2)?,
                msg: row.get(3)?,
            })
        });

        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Ротация логов: удалить записи старше N дней.
    pub fn rotate(&self, days: i64) -> Result<usize, Box<dyn std::error::Error>> {
        let guard = match self.db_writer.lock() {
            Ok(g) => g,
            Err(_) => return Ok(0),
        };
        let conn = match guard.as_ref() {
            Some(c) => c,
            None => return Ok(0),
        };

        let deleted = conn.execute(
            "DELETE FROM logs WHERE ts < datetime('now', ?1)",
            rusqlite::params![format!("-{} days", days)],
        )?;

        Ok(deleted)
    }
}

/// Lower number = more severe.
fn severity(level: &str) -> u8 {
    match level.to_uppercase().as_str() {
        "ERROR" => 0,
        "WARN" => 1,
        "INFO" => 2,
        "DEBUG" => 3,
        "TRACE" => 4,
        _ => 5,
    }
}

#[derive(Default)]
struct FieldVisitor {
    message: Option<String>,
    rest: Vec<String>,
}

impl FieldVisitor {
    fn finish(self) -> String {
        match (self.message, self.rest.is_empty()) {
            (Some(m), true) => m,
            (Some(m), false) => format!("{} {}", m, self.rest.join(" ")),
            (None, _) => self.rest.join(" "),
        }
    }
}

impl tracing::field::Visit for FieldVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let v = format!("{value:?}");
        if field.name() == "message" {
            self.message = Some(v);
        } else {
            self.rest.push(format!("{}={v}", field.name()));
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(value.to_string());
        } else {
            self.rest.push(format!("{}={value}", field.name()));
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogBufferLayer {
    buf: LogBuffer,
}

impl<S: Subscriber> Layer<S> for LogBufferLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut visitor = FieldVisitor::default();
        event.record(&mut visitor);
        self.buf.push(LogEntry {
            ts: Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
            level: meta.level().to_string(),
            target: meta.target().to_string(),
            msg: visitor.finish(),
        });
    }
}
