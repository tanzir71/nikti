-- Non-secret references only. The provider secret lives in the OS key store.
CREATE TABLE source_keys (
    owner TEXT PRIMARY KEY, handle TEXT NOT NULL UNIQUE, last_success INTEGER
);
