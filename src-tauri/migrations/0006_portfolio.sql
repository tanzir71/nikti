CREATE TABLE calls (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('listen','copilot','agent')),
  status TEXT NOT NULL CHECK(status IN ('planned','approved','dialling','disclosure','consent','questions','closing','ended')),
  title TEXT NOT NULL, company TEXT, thread_id TEXT REFERENCES threads(id), plan TEXT NOT NULL,
  created_at INTEGER NOT NULL, started_at INTEGER, ended_at INTEGER, consent_at INTEGER,
  scheduled_at INTEGER, plan_hash TEXT NOT NULL, recording INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE call_turns (
  id TEXT PRIMARY KEY, call_id TEXT NOT NULL REFERENCES calls(id), speaker TEXT NOT NULL,
  start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL CHECK(end_ms>=start_ms), text TEXT NOT NULL,
  marker TEXT, claim TEXT
);
CREATE TABLE call_events (
  id TEXT PRIMARY KEY, call_id TEXT NOT NULL REFERENCES calls(id),
  kind TEXT NOT NULL, at INTEGER NOT NULL, detail TEXT NOT NULL
);
CREATE TABLE call_recordings (
  call_id TEXT PRIMARY KEY REFERENCES calls(id), path TEXT NOT NULL, sha256 TEXT NOT NULL,
  transcript_hash TEXT NOT NULL, consent_event TEXT REFERENCES call_events(id), channels INTEGER NOT NULL
);
CREATE TABLE call_approvals (
  call_id TEXT PRIMARY KEY REFERENCES calls(id), plan_hash TEXT NOT NULL, approved_at INTEGER NOT NULL,
  attempt_at INTEGER, scheduled_at INTEGER NOT NULL
);
CREATE TABLE do_not_call(number TEXT PRIMARY KEY, at INTEGER NOT NULL, call_id TEXT REFERENCES calls(id));
CREATE TABLE claim_sources_person (
  turn_id TEXT PRIMARY KEY REFERENCES call_turns(id), question TEXT NOT NULL, answer TEXT NOT NULL,
  verdict TEXT NOT NULL DEFAULT 'unverified', verified_at INTEGER
);
CREATE INDEX call_transcript ON call_turns(call_id,start_ms);
CREATE INDEX call_log ON call_events(call_id,at);
