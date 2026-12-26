ALTER TABLE network_log RENAME TO network_log_v4;
CREATE TABLE network_log (
  id TEXT PRIMARY KEY, requested_at INTEGER NOT NULL, host TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('public_data','model','sip','mcp','update','pilot','external')),
  tier TEXT NOT NULL, reason TEXT NOT NULL, bytes_sent INTEGER NOT NULL,
  bytes_received INTEGER NOT NULL DEFAULT 0, status INTEGER, blocked_reason TEXT
);
INSERT INTO network_log SELECT * FROM network_log_v4;
DROP TABLE network_log_v4;
CREATE INDEX network_time ON network_log(requested_at DESC);
