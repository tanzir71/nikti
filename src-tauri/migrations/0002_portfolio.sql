-- Open questions stay with the originating thread, including after archival.
CREATE TABLE call_questions (
  id TEXT PRIMARY KEY COLLATE BINARY,
  thread_id TEXT NOT NULL REFERENCES threads(id),
  question TEXT NOT NULL CHECK(length(trim(question)) BETWEEN 1 AND 8000),
  created_at INTEGER NOT NULL,
  answered_at INTEGER,
  UNIQUE(thread_id, question)
);
