-- Per-user agent access control for OpenCode gateway.
-- No row = all agents allowed; empty JSON array = no agents allowed.

CREATE TABLE IF NOT EXISTS opencode_agent_access (
    user_login TEXT PRIMARY KEY,
    agents TEXT NOT NULL DEFAULT '[]',  -- JSON: [{"server_id": "...", "agent": "..."}]
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_opencode_agent_access_user ON opencode_agent_access(user_login);