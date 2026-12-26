use rusqlite::params;

use crate::index::database::Database;

use super::context::TurnContext;

#[derive(Debug, Clone, Default)]
pub(super) struct ProbeSnapshot {
    pub series_periods: usize,
    pub metric_alternatives: usize,
    pub metric_alternative: Option<String>,
    pub sources: usize,
    pub peers: usize,
    pub documents: usize,
    pub thread_artifacts: usize,
    pub has_document_artifact: bool,
    pub watched: bool,
}

/// Run the readiness counts together on one local SQLite connection. This is
/// deliberately side-effect free: planning never fetches or invokes a model.
pub(super) fn gather(database: &Database, context: &TurnContext) -> Result<ProbeSnapshot, String> {
    database
        .with_connection(|connection| {
            let mut snapshot = ProbeSnapshot::default();
            if let Some(entity) = context.primary_entity() {
                snapshot.documents = connection.query_row(
                    "SELECT COUNT(*) FROM documents WHERE company_id=?1",
                    [&entity.id],
                    |row| row.get::<_, i64>(0),
                )? as usize;
                snapshot.metric_alternatives = connection.query_row(
                    "SELECT COUNT(DISTINCT metric) FROM facts WHERE company_id=?1",
                    [&entity.id],
                    |row| row.get::<_, i64>(0),
                )? as usize;
                snapshot.watched = connection.query_row(
                    "SELECT EXISTS(
                       SELECT 1 FROM entities WHERE id=?1 AND in_portfolio=1
                       UNION ALL
                       SELECT 1 FROM idea_events WHERE entity_id=?1 AND event='followed'
                     )",
                    [&entity.id],
                    |row| row.get::<_, i64>(0),
                )? == 1;
                if let Some(metric) = context.primary_metric() {
                    snapshot.series_periods = connection.query_row(
                        "SELECT COUNT(DISTINCT period) FROM facts WHERE company_id=?1 AND metric=?2",
                        params![&entity.id, metric],
                        |row| row.get::<_, i64>(0),
                    )? as usize;
                    snapshot.metric_alternative = connection
                        .query_row(
                            "SELECT metric FROM facts
                             WHERE company_id=?1 AND metric<>?2
                             GROUP BY metric ORDER BY COUNT(*) DESC,metric COLLATE BINARY LIMIT 1",
                            params![&entity.id, metric],
                            |row| row.get::<_, String>(0),
                        )
                        .ok();
                    snapshot.sources = connection.query_row(
                        "SELECT COUNT(DISTINCT source_document_id) FROM facts
                         WHERE company_id=?1 AND metric=?2",
                        params![&entity.id, metric],
                        |row| row.get::<_, i64>(0),
                    )? as usize;
                    let period = context.subject.periods.last().map(String::as_str).unwrap_or("");
                    snapshot.peers = connection.query_row(
                        "SELECT COUNT(DISTINCT company_id) FROM facts
                         WHERE company_id<>?1 AND metric=?2 AND (?3='' OR period=?3)",
                        params![&entity.id, metric, period],
                        |row| row.get::<_, i64>(0),
                    )? as usize;
                }
            } else {
                snapshot.documents = connection.query_row(
                    "SELECT COUNT(*) FROM documents",
                    [],
                    |row| row.get::<_, i64>(0),
                )? as usize;
            }
            if let Some(thread_id) = context.thread_id {
                snapshot.thread_artifacts = connection.query_row(
                    "SELECT COUNT(*) FROM artifacts WHERE thread_id=?1 AND archived_at IS NULL",
                    [thread_id.to_string()],
                    |row| row.get::<_, i64>(0),
                )? as usize;
                snapshot.has_document_artifact = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM artifacts
                     WHERE thread_id=?1 AND archived_at IS NULL
                       AND kind IN ('pdf','docx','pptx','markdown'))",
                    [thread_id.to_string()],
                    |row| row.get::<_, i64>(0),
                )? == 1;
            }
            Ok(snapshot)
        })
        .map_err(|error| error.to_string())
}
