CREATE TABLE workflows (
    id TEXT PRIMARY KEY, version INTEGER NOT NULL,
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
    next_at INTEGER, cursor TEXT, missed_at INTEGER, updated_at INTEGER NOT NULL
);
CREATE TABLE workflow_versions (
    workflow_id TEXT NOT NULL REFERENCES workflows(id), version INTEGER NOT NULL,
    title TEXT NOT NULL, definition TEXT NOT NULL CHECK(json_valid(definition)),
    created_at INTEGER NOT NULL, PRIMARY KEY(workflow_id,version)
);
CREATE TABLE workflow_steps (
    workflow_id TEXT NOT NULL, version INTEGER NOT NULL, ordinal INTEGER NOT NULL,
    verb TEXT NOT NULL CHECK(verb IN ('when','read','compare','calculate','test','draft','tell','ask','call','fetch')),
    sentence TEXT NOT NULL, parameters TEXT NOT NULL CHECK(json_valid(parameters)),
    PRIMARY KEY(workflow_id,version,ordinal),
    FOREIGN KEY(workflow_id,version) REFERENCES workflow_versions(workflow_id,version)
);
CREATE TABLE workflow_runs (
    id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, version INTEGER NOT NULL,
    period TEXT, status TEXT NOT NULL, output TEXT NOT NULL CHECK(json_valid(output)),
    created_at INTEGER NOT NULL, notify INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY(workflow_id,version) REFERENCES workflow_versions(workflow_id,version)
);
CREATE TABLE workflow_run_steps (
    run_id TEXT NOT NULL REFERENCES workflow_runs(id), ordinal INTEGER NOT NULL,
    status TEXT NOT NULL, result TEXT NOT NULL,
    PRIMARY KEY(run_id,ordinal)
);
CREATE INDEX workflow_activity ON workflow_runs(created_at DESC);
CREATE TABLE sanction_match_reviews (
    id TEXT PRIMARY KEY, entity_id TEXT NOT NULL REFERENCES entities(id), source TEXT NOT NULL,
    record_id TEXT NOT NULL, fingerprint TEXT NOT NULL,
    same_entity INTEGER NOT NULL CHECK(same_entity IN (0,1)),
    decided_by TEXT NOT NULL, decided_at INTEGER NOT NULL
);
CREATE INDEX sanctions_latest ON sanction_match_reviews(entity_id,source,record_id,fingerprint,decided_at DESC);
