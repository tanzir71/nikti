CREATE TABLE pilot_sessions (
    id TEXT PRIMARY KEY, goal TEXT NOT NULL, url TEXT NOT NULL, phase TEXT NOT NULL,
    workflow TEXT, plan TEXT NOT NULL, result TEXT, selected TEXT,
    failures INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE TABLE pilot_steps (
    id INTEGER PRIMARY KEY, session_id TEXT NOT NULL REFERENCES pilot_sessions(id),
    action TEXT NOT NULL, target TEXT NOT NULL, observation_hash TEXT, result TEXT NOT NULL,
    at INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE TABLE pilot_approvals (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES pilot_sessions(id),
    action TEXT NOT NULL, url TEXT NOT NULL, decision TEXT NOT NULL,
    consumed INTEGER DEFAULT 0, at INTEGER NOT NULL DEFAULT(unixepoch()),
    CHECK(action IN ('read','download')), CHECK(action='read' OR decision!='always')
);
CREATE TABLE pilot_permissions (
    host TEXT PRIMARY KEY COLLATE NOCASE, at INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE TABLE pilot_documents (
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    session_id TEXT PRIMARY KEY REFERENCES pilot_sessions(id),
    source_url TEXT NOT NULL, content_hash TEXT NOT NULL
);
CREATE TABLE mcp_servers (
    id TEXT PRIMARY KEY, command TEXT NOT NULL, arguments TEXT NOT NULL, working_directory TEXT NOT NULL,
    command_hash TEXT NOT NULL, consent_at INTEGER, allowed_tools TEXT NOT NULL
);
CREATE INDEX pilot_history ON pilot_steps(session_id, id);
