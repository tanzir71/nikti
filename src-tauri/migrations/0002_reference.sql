CREATE TABLE egress_allowlist (
  host TEXT NOT NULL COLLATE NOCASE, kind TEXT NOT NULL, owner TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
  PRIMARY KEY(host,kind,owner)
);
CREATE TABLE network_log (
  id TEXT PRIMARY KEY, requested_at INTEGER NOT NULL, host TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('public_data','model','sip','mcp','update')),
  tier TEXT NOT NULL, reason TEXT NOT NULL, bytes_sent INTEGER NOT NULL,
  bytes_received INTEGER NOT NULL DEFAULT 0, status INTEGER, blocked_reason TEXT
);
CREATE INDEX network_time ON network_log(requested_at DESC);
