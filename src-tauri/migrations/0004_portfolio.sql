CREATE INDEX idx_library_records ON fact_claims(source_document_id,active,record_as_of DESC,period DESC,id);
CREATE TABLE file_insights (
    document_id TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    content_hash TEXT NOT NULL,
    page INTEGER,
    bbox TEXT,
    figure TEXT,
    sentence TEXT NOT NULL,
    magnitude TEXT,
    created_at INTEGER NOT NULL,
    CHECK (figure IS NULL OR page>0)
);
CREATE TABLE library_files (
    document_id TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    origin TEXT NOT NULL,
    collection TEXT NOT NULL,
    opens INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE watch_folders (
    id TEXT PRIMARY KEY,
    directory TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL
);
CREATE TABLE folder_receipts (
    id TEXT PRIMARY KEY,
    folder_id TEXT NOT NULL,
    name TEXT NOT NULL,
    signature TEXT NOT NULL,
    document_id TEXT REFERENCES documents(id),
    result TEXT NOT NULL,
    detail TEXT,
    created_at INTEGER NOT NULL,
    undone_at INTEGER,
    UNIQUE(folder_id,name,signature)
);
CREATE INDEX idx_insight_hash ON documents(content_hash);
CREATE INDEX idx_folder_receipts ON folder_receipts(created_at);
