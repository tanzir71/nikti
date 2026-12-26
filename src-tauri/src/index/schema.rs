use rusqlite::{Connection, OptionalExtension};

pub const CURRENT_VERSION: i64 = 7;
pub const REFERENCE_VERSION: i64 = 7;

fn invalid(detail: impl Into<String>) -> rusqlite::Error {
    rusqlite::Error::InvalidParameterName(format!(
        "workspace schema needs repair: {}",
        detail.into()
    ))
}

pub fn has_table(connection: &Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(connection
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn require(connection: &Connection, table: &str, columns: &[&str]) -> rusqlite::Result<()> {
    if !has_table(connection, table)? {
        return Err(invalid(format!("missing {table}")));
    }
    let mut statement = connection.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let names = statement
        .query_map([table], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for column in columns {
        if !names.iter().any(|name| name == column) {
            return Err(invalid(format!("missing {table}.{column}")));
        }
    }
    Ok(())
}

const PORTFOLIO_TABLES: &[(&str, &[&str])] = &[
    (
        "thread_documents",
        &["attached_at", "document_id", "thread_id"],
    ),
    (
        "thread_messages",
        &[
            "content",
            "created_at",
            "display_content",
            "id",
            "ordinal",
            "role",
            "thread_id",
            "via_follow_up",
        ],
    ),
    (
        "conversation_turns",
        &["assistant_message_id", "state", "user_message_id"],
    ),
    ("thread_message_grounding", &["grounding", "message_id"]),
    (
        "artifacts",
        &[
            "archived_at",
            "dataset",
            "document_family_id",
            "document_fingerprint",
            "document_template",
            "document_version",
            "id",
            "parent_artifact_id",
            "thread_id",
        ],
    ),
    ("automations", &["id", "thread_id"]),
    ("entities", &["aliases", "canonical_name", "id"]),
    (
        "facts",
        &["company_id", "id", "metric", "source_document_id", "value"],
    ),
    ("threads", &["archived_at", "id", "scope"]),
    ("app_metadata", &["key", "value"]),
    ("documents", &["content_hash", "id"]),
    (
        "chunks",
        &[
            "document_id",
            "extraction_method",
            "id",
            "ocr_confidence",
            "text",
        ],
    ),
    ("standard_models", &["id", "registry_version"]),
    ("sources", &["authority", "id"]),
    ("fact_claims", &["entity_id", "id", "model_id", "value"]),
    ("model_aliases", &["alias", "model_id"]),
    ("source_coverage", &["model_id", "source_id"]),
    ("fact_claim_versions", &["claim_id", "content_hash"]),
    ("resolved_facts", &["entity_id", "model_id"]),
    ("check_runs", &["id", "started_at"]),
    ("check_results", &["check_id", "id"]),
    ("disagreements", &["entity_id", "id"]),
    ("research_answers", &["id", "thread_id"]),
    ("currency_reviews", &["id", "input_fingerprint"]),
    ("analyst_datasets", &["document_id", "id", "thread_id"]),
    (
        "thread_message_fetch_reports",
        &["message_id", "report_json"],
    ),
    (
        "thread_message_response",
        &["discovery", "message_id", "mode"],
    ),
    (
        "follow_ups",
        &["anchor_id", "anchor_kind", "data_epoch", "id", "payload"],
    ),
    ("follow_up_events", &["at", "event", "follow_up_id", "id"]),
    ("data_epoch", &["id", "value"]),
    (
        "document_jobs",
        &[
            "depth",
            "formats",
            "id",
            "improve_wording",
            "options",
            "scope",
            "state",
            "target_node_id",
            "template",
            "thread_id",
        ],
    ),
    (
        "document_job_steps",
        &[
            "attempts",
            "fingerprint",
            "job_id",
            "kind",
            "node_id",
            "state",
        ],
    ),
    (
        "review_thresholds",
        &["description", "key", "unit", "updated_at", "value"],
    ),
    (
        "trend_signals",
        &["ratio", "signal", "source", "universe_id", "window_end"],
    ),
    (
        "interest_events",
        &["at", "entity_id", "id", "kind", "weight"],
    ),
    ("idea_events", &["at", "event", "id", "idea_id"]),
    (
        "pasted_tables",
        &["document_id", "id", "raw_sha256", "shape", "thread_id"],
    ),
    (
        "pasted_cells",
        &["column_index", "locator", "row_index", "table_id", "value"],
    ),
    (
        "trend_refresh_state",
        &[
            "next_index",
            "request_count",
            "sequence_sha256",
            "state",
            "updated_at",
            "window_end",
        ],
    ),
    (
        "trend_articles",
        &[
            "rank",
            "retrieved_at",
            "snapshot_sha256",
            "title",
            "universe_id",
            "url",
            "window_end",
        ],
    ),
    (
        "interest_topic_events",
        &["at", "id", "kind", "thread_id", "topic", "weight"],
    ),
    (
        "idea_screen_observations",
        &[
            "detail",
            "detector",
            "entity_id",
            "headline",
            "id",
            "input_fingerprint",
            "observed_at",
            "severity",
            "source_at",
            "state",
            "topic",
        ],
    ),
    (
        "universe_company_aliases",
        &["namespace", "observed_at", "universe_id", "value"],
    ),
    (
        "pack_sources",
        &[
            "id",
            "last_success_at",
            "manifest_version",
            "status",
            "tier",
        ],
    ),
    (
        "pack_series",
        &["display_precision", "series_id", "source_id", "value_kind"],
    ),
    (
        "pack_observations",
        &[
            "first_seen_at",
            "period",
            "series_id",
            "snapshot_sha256",
            "value",
        ],
    ),
    (
        "pack_readiness",
        &["best_series_id", "concept_id", "epoch", "state"],
    ),
    ("opendata_snapshots", &["origin"]),
    (
        "thread_state_versions",
        &["state_json", "thread_id", "version"],
    ),
    ("dataset_catalogue", &["dataset_id"]),
];

fn checked_version(connection: &Connection, current: i64) -> rusqlite::Result<i64> {
    let version = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if !(0..=current).contains(&version) {
        return Err(invalid(format!("unsupported version {version}")));
    }
    if version == 0
        && connection
            .prepare("SELECT 1 FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'")?
            .exists([])?
    {
        return Err(invalid("unversioned database is not empty"));
    }
    Ok(version)
}

pub fn reference_version(connection: &Connection) -> rusqlite::Result<i64> {
    let version = checked_version(connection, REFERENCE_VERSION)?;
    if version != 0 {
        if version >= 7 {
            require(connection, "network_log", &["duration_ms"])?;
        }
        require(connection, "response_cache", &["cache_key"])?;
        require(connection, "fetch_log", &["source_id", "url"])?;
        require(connection, "documents", &["source_url"])?;
        require(
            connection,
            "fact_claims",
            &["id", "entity_id", "model_id", "value"],
        )?;
        require(connection, "opendata_snapshots", &["origin"])?;
        require(connection, "open_data_settings", &["key", "value"])?;
        if has_table(connection, "threads")? {
            return Err(invalid(
                "portfolio database cannot be opened as public reference",
            ));
        }
    }
    Ok(version)
}

pub fn migration_version(connection: &Connection) -> rusqlite::Result<i64> {
    let version = checked_version(connection, CURRENT_VERSION)?;
    if version == 0 {
        return Ok(0);
    }
    if version >= 7 {
        require(connection,"pilot_approvals",&["session_id","action","url","decision","consumed"])?;
        require(connection,"pilot_sessions",&["goal","phase","plan"])?;
    }
    if version >= 6 {
        require(connection,"calls",&["kind","status","plan_hash","consent_at"])?;
        require(connection,"call_turns",&["call_id","start_ms","end_ms","text"])?;
    }
    if version >= 5 {
        require(connection,"workflow_versions",&["workflow_id","version","definition"])?;
        require(connection,"workflow_runs",&["workflow_id","status","output"])?;
    }
    if version >= 4 {
        require(connection, "file_insights", &["document_id", "content_hash", "figure", "page"])?;
        require(connection, "watch_folders", &["id", "directory"])?;
    }
    if version >= 3 {
        require(connection, "resolution_decisions", &["ledger_id", "assessment", "decided_by"])?;
        require(connection, "claim_tracking", &["ledger_id", "last_input", "status"])?;
    }
    if version >= 2 {
        require(connection, "call_questions", &["id", "thread_id", "question", "created_at", "answered_at"])?;
    }
    for (table, columns) in PORTFOLIO_TABLES {
        require(connection, table, columns)?;
    }
    for trigger in [
        "interest_topic_events_never_delete",
        "idea_screen_observations_never_delete",
        "pack_observations_never_delete",
        "pack_revisions_never_delete",
        "retain_thread_history",
        "retain_artifact_history",
    ] {
        if !connection
            .prepare("SELECT 1 FROM sqlite_master WHERE type='trigger' AND name=?1")?
            .exists([trigger])?
        {
            return Err(invalid(format!("{trigger} retention guard is missing")));
        }
    }
    if connection.prepare(
        r#"SELECT 1 FROM pragma_foreign_key_list('artifacts') WHERE "table"='threads' AND "from"='thread_id'"#
    )?.exists([])? {
        return Err(invalid("artifacts.thread_id must not cascade with thread history"));
    }
    let lineage: Option<String> = connection
        .query_row(
            "SELECT value FROM app_metadata WHERE key='schema_lineage'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if lineage.as_deref() != Some("integrity_conversation_v1") {
        return Err(invalid(
            "workspace schema marker is missing or inconsistent",
        ));
    }
    Ok(version)
}
