CREATE TABLE IF NOT EXISTS government_publishers (
 id TEXT PRIMARY KEY, name_en TEXT NOT NULL, name_ar TEXT NOT NULL,
 kind TEXT NOT NULL, parent_id TEXT, hosts_json TEXT NOT NULL, topics_json TEXT NOT NULL,
 routes_json TEXT NOT NULL, evidence_url TEXT NOT NULL, verified_at TEXT NOT NULL,
 state TEXT NOT NULL DEFAULT 'unexamined', last_attempt_at TEXT, last_success_at TEXT,
 next_refresh_at TEXT, message TEXT, paused INTEGER NOT NULL DEFAULT 0,
 generation INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS government_discovery_queue (
 publisher_id TEXT NOT NULL REFERENCES government_publishers(id), url TEXT NOT NULL,
 generation INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'pending',
 attempts INTEGER NOT NULL DEFAULT 0, checked_at TEXT, message TEXT, priority INTEGER NOT NULL DEFAULT 1,
 PRIMARY KEY(publisher_id,url,generation)
);
CREATE TABLE IF NOT EXISTS government_publisher_findings (
 publisher_id TEXT NOT NULL REFERENCES government_publishers(id), code TEXT NOT NULL,
 message TEXT NOT NULL, evidence_url TEXT NOT NULL, recorded_at TEXT NOT NULL,
 PRIMARY KEY(publisher_id,code)
);
CREATE INDEX IF NOT EXISTS government_queue_pending ON government_discovery_queue(state,priority,publisher_id);
CREATE TABLE IF NOT EXISTS government_discovery_order (
 publisher_id TEXT NOT NULL, url TEXT NOT NULL, generation INTEGER NOT NULL,
 release_year INTEGER NOT NULL DEFAULT 0, page_number INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(publisher_id,url,generation),
 FOREIGN KEY(publisher_id,url,generation) REFERENCES government_discovery_queue(publisher_id,url,generation)
);
CREATE TABLE IF NOT EXISTS government_discovery_attempts (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 publisher_id TEXT NOT NULL, url TEXT NOT NULL, generation INTEGER NOT NULL,
 started_at TEXT NOT NULL, finished_at TEXT, outcome TEXT NOT NULL DEFAULT 'running', message TEXT
);
CREATE INDEX IF NOT EXISTS government_attempts_publisher ON government_discovery_attempts(publisher_id,id);
CREATE TABLE IF NOT EXISTS government_resource_hosts (
 publisher_id TEXT NOT NULL, host TEXT NOT NULL, evidence_url TEXT NOT NULL,
 PRIMARY KEY(publisher_id,host)
);
CREATE TABLE IF NOT EXISTS government_publications (
 id TEXT PRIMARY KEY, publisher_id TEXT NOT NULL, title TEXT NOT NULL, language TEXT NOT NULL,
 kind TEXT NOT NULL, url TEXT NOT NULL, listing_url TEXT NOT NULL, format TEXT NOT NULL,
 topics_json TEXT NOT NULL, period TEXT, version_date TEXT,
 first_seen_at TEXT NOT NULL, last_seen_at TEXT NOT NULL, generation INTEGER NOT NULL,
 removed_at TEXT, document_id TEXT, last_attempt_at TEXT, error TEXT
);
CREATE TABLE IF NOT EXISTS bundled_data_imports (
 version TEXT PRIMARY KEY, manifest_sha256 TEXT NOT NULL, imported_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS government_inventory_snapshots (
 id TEXT PRIMARY KEY, source_url TEXT NOT NULL, captured_at TEXT NOT NULL,
 expected_entities INTEGER, captured_entities INTEGER NOT NULL, complete INTEGER NOT NULL,
 evidence TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS government_directory_entities (
 directory_url TEXT PRIMARY KEY, title TEXT NOT NULL, publisher_id TEXT,
 finding TEXT NOT NULL, seen_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS government_directory_seen (
 directory_url TEXT NOT NULL, generation INTEGER NOT NULL,
 PRIMARY KEY(directory_url,generation)
);
CREATE TABLE IF NOT EXISTS government_dataset_seen (
 publisher_id TEXT NOT NULL, dataset_id TEXT NOT NULL, generation INTEGER NOT NULL,
 PRIMARY KEY(publisher_id,dataset_id)
);
