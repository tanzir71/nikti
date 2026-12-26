-- Legacy and unfinished requests have no measured duration.
ALTER TABLE network_log ADD COLUMN duration_ms INTEGER
    CHECK(duration_ms IS NULL OR (kind='sip' AND duration_ms>=0));
