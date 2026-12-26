use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

use crate::{
    contracts::{Finding, FindingLifecycle, Severity},
    index::database::{Database, DatabaseError},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FindingDismissal {
    pub finding_fingerprint: String,
    pub structure_fingerprint: String,
    pub reason: String,
    pub dismissed_by: String,
    #[ts(type = "string")]
    pub dismissed_at: DateTime<Utc>,
    #[ts(type = "string | null")]
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FindingNote {
    pub id: Uuid,
    pub finding_fingerprint: String,
    pub period: Option<String>,
    pub note: String,
    pub author_id: String,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum FindingStoreError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("finding or run was not found")]
    NotFound,
    #[error("stored finding data is invalid: {0}")]
    StoredData(String),
    #[error("{0}")]
    InvalidInput(String),
}

pub fn persist_for_run(
    database: &Database,
    run_id: Uuid,
    findings: Vec<Finding>,
) -> Result<Vec<Finding>, FindingStoreError> {
    let previous = previous_findings(database, run_id)?;
    let previous_by_fingerprint: BTreeMap<String, StoredFinding> = previous
        .into_iter()
        .map(|finding| (finding.finding.fingerprint.clone(), finding))
        .collect();
    let dismissals = active_dismissals(database)?;
    let current_fingerprints: BTreeSet<String> = findings
        .iter()
        .map(|finding| finding.fingerprint.clone())
        .collect();

    let mut classified = Vec::new();
    for mut finding in findings {
        let input_fingerprint = input_fingerprint(&finding)?;
        finding.lifecycle = if let Some(dismissal) = dismissals.get(&finding.fingerprint) {
            if dismissal.structure_fingerprint == input_fingerprint {
                FindingLifecycle::Dismissed
            } else {
                FindingLifecycle::ChangedAfterDismissal
            }
        } else if let Some(previous) = previous_by_fingerprint.get(&finding.fingerprint) {
            compare_lifecycle(&previous.finding, &finding)?
        } else {
            FindingLifecycle::New
        };
        classified.push((finding, input_fingerprint));
    }

    for (fingerprint, previous) in &previous_by_fingerprint {
        if current_fingerprints.contains(fingerprint) {
            continue;
        }
        let original = original_observation(database, run_id, previous)?;
        let mut carried = original
            .as_ref()
            .map(|(_, f)| f.clone())
            .unwrap_or_else(|| previous.finding.clone());
        let reason = original
            .as_ref()
            .map(|(origin, f)| {
                super::integrity_terminal::diff::resolution_reason(database, *origin, run_id, f)
            })
            .unwrap_or_else(|| {
                Some(
                    "The original finding has no saved observation available for rechecking".into(),
                )
            });
        if let Some(reason) = reason {
            carried.lifecycle = if dismissals
                .get(fingerprint)
                .is_some_and(|d| d.structure_fingerprint == previous.input_fingerprint)
            {
                FindingLifecycle::Dismissed
            } else {
                FindingLifecycle::Unchanged
            };
            carried.verdict = crate::contracts::Verdict::NotChecked;
            carried.headline = format!("Not checked: {}", carried.headline);
            carried.rule = format!(
                "Resolution was not established in this run: {reason}. Original rule: {}",
                carried.rule
            );
            carried.weakest_link_confidence = 0.0;
        } else {
            carried.lifecycle = FindingLifecycle::Resolved;
        }
        classified.push((carried, previous.input_fingerprint.clone()));
    }
    classified.sort_by(|(left, _), (right, _)| {
        lifecycle_rank(left.lifecycle)
            .cmp(&lifecycle_rank(right.lifecycle))
            .then_with(|| severity_rank(right.severity).cmp(&severity_rank(left.severity)))
            .then_with(|| left.fingerprint.cmp(&right.fingerprint))
    });

    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM findings WHERE run_id = ?1",
            params![run_id.to_string()],
        )?;
        for (finding, input_fingerprint) in &classified {
            transaction.execute(
                "INSERT INTO findings (
                    id, run_id, fingerprint, detector, severity, lifecycle, payload, input_fingerprint
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    finding.id.to_string(),
                    run_id.to_string(),
                    finding.fingerprint,
                    finding.detector,
                    enum_json(&finding.severity)?,
                    enum_json(&finding.lifecycle)?,
                    serde_json::to_string(finding).map_err(json_to_sql_error)?,
                    input_fingerprint,
                ],
            )?;
        }
        transaction.commit()
    })?;
    Ok(classified.into_iter().map(|(finding, _)| finding).collect())
}

pub fn list_for_run(database: &Database, run_id: Uuid) -> Result<Vec<Finding>, FindingStoreError> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT payload FROM findings
                 WHERE run_id = ?1
                 ORDER BY CASE lifecycle
                     WHEN 'escalated' THEN 0 WHEN 'new' THEN 1 WHEN 'worsened' THEN 2
                     WHEN 'changed_after_dismissal' THEN 3 WHEN 'resolved' THEN 4
                     WHEN 'unchanged' THEN 5 WHEN 'dismissed' THEN 6 ELSE 7 END,
                     CASE severity WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                     fingerprint COLLATE BINARY",
            )?;
            statement
                .query_map(params![run_id.to_string()], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })?
        .into_iter()
        .map(|payload| {
            serde_json::from_str(&payload)
                .map_err(|error| FindingStoreError::StoredData(error.to_string()))
        })
        .collect()
}

pub fn replace_interpretations(
    database: &Database,
    run_id: Uuid,
    findings: &[Finding],
) -> Result<(), FindingStoreError> {
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        for finding in findings {
            let changed = transaction.execute(
                "UPDATE findings SET payload = ?3
                 WHERE run_id = ?1 AND fingerprint = ?2",
                params![
                    run_id.to_string(),
                    finding.fingerprint,
                    serde_json::to_string(finding).map_err(json_to_sql_error)?,
                ],
            )?;
            if changed != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
        }
        transaction.commit()
    })?;
    Ok(())
}

pub fn dismiss(
    database: &Database,
    run_id: Uuid,
    finding_fingerprint: &str,
    reason: &str,
    dismissed_by: &str,
    expires_at: Option<DateTime<Utc>>,
) -> Result<FindingDismissal, FindingStoreError> {
    validate_text(reason, "dismissal reason", 1_000)?;
    validate_text(dismissed_by, "dismissed by", 200)?;
    let now = Utc::now();
    let (structure_fingerprint, payload) = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT input_fingerprint, payload FROM findings
                     WHERE run_id = ?1 AND fingerprint = ?2",
                    params![run_id.to_string(), finding_fingerprint],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
        })?
        .ok_or(FindingStoreError::NotFound)?;
    let mut finding: Finding = serde_json::from_str(&payload)
        .map_err(|error| FindingStoreError::StoredData(error.to_string()))?;
    finding.lifecycle = FindingLifecycle::Dismissed;
    let payload = serde_json::to_string(&finding)?;
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO dismissals (
                finding_fingerprint, structure_fingerprint, reason, dismissed_by, dismissed_at, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(finding_fingerprint) DO UPDATE SET
                structure_fingerprint = excluded.structure_fingerprint,
                reason = excluded.reason,
                dismissed_by = excluded.dismissed_by,
                dismissed_at = excluded.dismissed_at,
                expires_at = excluded.expires_at",
            params![
                finding_fingerprint,
                structure_fingerprint,
                reason.trim(),
                dismissed_by.trim(),
                now.timestamp(),
                expires_at.map(|value| value.timestamp())
            ],
        )?;
        transaction.execute(
            "UPDATE findings SET lifecycle = 'dismissed', payload = ?3
             WHERE run_id = ?1 AND fingerprint = ?2",
            params![run_id.to_string(), finding_fingerprint, payload],
        )?;
        transaction.commit()
    })?;
    Ok(FindingDismissal {
        finding_fingerprint: finding_fingerprint.into(),
        structure_fingerprint,
        reason: reason.trim().into(),
        dismissed_by: dismissed_by.trim().into(),
        dismissed_at: now,
        expires_at,
    })
}

pub fn add_note(
    database: &Database,
    finding_fingerprint: &str,
    period: Option<&str>,
    note: &str,
    author_id: &str,
) -> Result<FindingNote, FindingStoreError> {
    validate_text(finding_fingerprint, "finding fingerprint", 200)?;
    validate_text(note, "finding note", 4_000)?;
    validate_text(author_id, "note author", 200)?;
    if let Some(period) = period {
        validate_text(period, "note period", 100)?;
    }
    let item = FindingNote {
        id: Uuid::new_v4(),
        finding_fingerprint: finding_fingerprint.into(),
        period: period.map(str::to_owned),
        note: note.trim().into(),
        author_id: author_id.trim().into(),
        created_at: Utc::now(),
    };
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO finding_notes (
                id, finding_fingerprint, period, note, author_id, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item.id.to_string(),
                item.finding_fingerprint,
                item.period,
                item.note,
                item.author_id,
                item.created_at.timestamp()
            ],
        )?;
        Ok(())
    })?;
    Ok(item)
}

pub fn notes(
    database: &Database,
    finding_fingerprint: &str,
) -> Result<Vec<FindingNote>, FindingStoreError> {
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, finding_fingerprint, period, note, author_id, created_at
             FROM finding_notes WHERE finding_fingerprint = ?1
             ORDER BY created_at, id COLLATE BINARY",
        )?;
        statement
            .query_map(params![finding_fingerprint], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    rows.into_iter()
        .map(
            |(id, finding_fingerprint, period, note, author_id, created_at)| {
                Ok(FindingNote {
                    id: Uuid::parse_str(&id)
                        .map_err(|error| FindingStoreError::StoredData(error.to_string()))?,
                    finding_fingerprint,
                    period,
                    note,
                    author_id,
                    created_at: Utc.timestamp_opt(created_at, 0).single().ok_or_else(|| {
                        FindingStoreError::StoredData("invalid note timestamp".into())
                    })?,
                })
            },
        )
        .collect()
}

#[derive(Debug, Clone)]
struct StoredFinding {
    finding: Finding,
    input_fingerprint: String,
}

/// A carried NotChecked row keeps its original evidence fingerprint. Locate
/// the last actual observation so repeated gaps never become proof of absence.
pub(crate) fn receipt_observation(
    database: &Database,
    run_id: Uuid,
    finding: &Finding,
) -> Result<Option<Uuid>, FindingStoreError> {
    let input: Option<String> = database.with_connection(|c| {
        c.query_row(
            "SELECT input_fingerprint FROM findings WHERE run_id=?1 AND fingerprint=?2",
            params![run_id.to_string(), finding.fingerprint],
            |r| r.get(0),
        )
        .optional()
    })?;
    let Some(input_fingerprint) = input else {
        return Ok(None);
    };
    let original = original_observation(
        database,
        run_id,
        &StoredFinding {
            finding: finding.clone(),
            input_fingerprint,
        },
    )?;
    Ok(original
        .filter(|(_, prior)| prior.evidence == finding.evidence && prior.metrics == finding.metrics)
        .map(|(id, _)| id))
}

fn original_observation(
    database: &Database,
    run_id: Uuid,
    previous: &StoredFinding,
) -> Result<Option<(Uuid, Finding)>, FindingStoreError> {
    let row:Option<(String,String)>=database.with_connection(|c|c.query_row(
        "SELECT observed.id,f.payload FROM findings f JOIN runs observed ON observed.id=f.run_id JOIN runs current ON current.id=?1 WHERE observed.thread_id=current.thread_id AND observed.rowid<current.rowid AND f.fingerprint=?2 AND f.input_fingerprint=?3 AND f.lifecycle<>'resolved' AND COALESCE(json_extract(f.payload,'$.verdict'),'confirmed')<>'not_checked' ORDER BY observed.rowid DESC LIMIT 1",
        params![run_id.to_string(),previous.finding.fingerprint,previous.input_fingerprint],|r|Ok((r.get(0)?,r.get(1)?))).optional())?;
    row.map(|(id, payload)| {
        Ok((
            Uuid::parse_str(&id).map_err(|e| FindingStoreError::StoredData(e.to_string()))?,
            serde_json::from_str(&payload)?,
        ))
    })
    .transpose()
}

fn previous_findings(
    database: &Database,
    run_id: Uuid,
) -> Result<Vec<StoredFinding>, FindingStoreError> {
    let previous_run = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT previous.id
                 FROM runs current
                 JOIN runs previous
                   ON previous.thread_id = current.thread_id
                  AND previous.rowid < current.rowid
                  AND previous.scope = current.scope COLLATE NOCASE
                  AND EXISTS(SELECT 1 FROM findings prior_finding WHERE prior_finding.run_id=previous.id)
                 WHERE current.id = ?1
                 ORDER BY previous.created_at DESC, previous.rowid DESC
                 LIMIT 1",
                params![run_id.to_string()],
                |row| row.get::<_, String>(0),
            )
            .optional()
    })?;
    let Some(previous_run) = previous_run else {
        return Ok(Vec::new());
    };
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT payload, input_fingerprint FROM findings
             WHERE run_id = ?1 ORDER BY fingerprint COLLATE BINARY",
        )?;
        statement
            .query_map(params![previous_run], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    rows.into_iter()
        .map(|(payload, input_fingerprint)| {
            Ok(StoredFinding {
                finding: serde_json::from_str(&payload)
                    .map_err(|error| FindingStoreError::StoredData(error.to_string()))?,
                input_fingerprint,
            })
        })
        .collect()
}

fn active_dismissals(
    database: &Database,
) -> Result<BTreeMap<String, FindingDismissal>, FindingStoreError> {
    let now = Utc::now().timestamp();
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT finding_fingerprint, structure_fingerprint, reason, dismissed_by,
                    dismissed_at, expires_at
             FROM dismissals WHERE expires_at IS NULL OR expires_at >= ?1
             ORDER BY finding_fingerprint COLLATE BINARY",
        )?;
        statement
            .query_map(params![now], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    rows.into_iter()
        .map(
            |(
                fingerprint,
                structure_fingerprint,
                reason,
                dismissed_by,
                dismissed_at,
                expires_at,
            )| {
                let item = FindingDismissal {
                    finding_fingerprint: fingerprint.clone(),
                    structure_fingerprint,
                    reason,
                    dismissed_by,
                    dismissed_at: timestamp(dismissed_at)?,
                    expires_at: expires_at.map(timestamp).transpose()?,
                };
                Ok((fingerprint, item))
            },
        )
        .collect()
}

/// Comparing two snapshots ignores row identity and the time the evidence table
/// was assembled. The source dates, values, rule and citations still participate.
pub(crate) fn compare_lifecycle(
    previous: &Finding,
    current: &Finding,
) -> Result<FindingLifecycle, serde_json::Error> {
    if severity_rank(current.severity) > severity_rank(previous.severity) {
        return Ok(FindingLifecycle::Escalated);
    }
    let normalized = |finding: &Finding| {
        let mut finding = finding.clone();
        finding.id = Uuid::nil();
        finding.fingerprint.clear();
        finding.evidence.as_of = DateTime::UNIX_EPOCH;
        input_fingerprint(&finding)
    };
    Ok(if normalized(previous)? == normalized(current)? {
        FindingLifecycle::Unchanged
    } else {
        FindingLifecycle::Worsened
    })
}

fn input_fingerprint(finding: &Finding) -> Result<String, serde_json::Error> {
    let mut input = finding.clone();
    input.lifecycle = FindingLifecycle::New;
    input.interpretation = None;
    let bytes = serde_json::to_vec(&input)?;
    Ok(format!("sha256:{}", hex::encode(Sha256::digest(bytes))))
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Low => 0,
        Severity::Medium => 1,
        Severity::High => 2,
    }
}

fn lifecycle_rank(lifecycle: FindingLifecycle) -> u8 {
    match lifecycle {
        FindingLifecycle::Escalated => 0,
        FindingLifecycle::New => 1,
        FindingLifecycle::Worsened => 2,
        FindingLifecycle::ChangedAfterDismissal => 3,
        FindingLifecycle::Resolved => 4,
        FindingLifecycle::Unchanged => 5,
        FindingLifecycle::Dismissed => 6,
    }
}

fn validate_text(value: &str, label: &str, maximum: usize) -> Result<(), FindingStoreError> {
    let length = value.trim().chars().count();
    if length == 0 || length > maximum {
        return Err(FindingStoreError::InvalidInput(format!(
            "{label} must be 1-{maximum} characters"
        )));
    }
    Ok(())
}

fn enum_json<T: Serialize>(value: &T) -> Result<String, rusqlite::Error> {
    serde_json::to_string(value)
        .map(|value| value.trim_matches('"').to_owned())
        .map_err(json_to_sql_error)
}

fn json_to_sql_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

fn timestamp(value: i64) -> Result<DateTime<Utc>, FindingStoreError> {
    Utc.timestamp_opt(value, 0)
        .single()
        .ok_or_else(|| FindingStoreError::StoredData("invalid timestamp".into()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{
        contracts::{
            BBox, Citation, EvidenceRow, EvidenceTable, EvidenceValue, ProvenanceClass,
            RunFingerprint, Verdict,
        },
        runtime::run::{self, StepDefinition},
    };

    use super::*;

    fn run(database: &Database, thread_id: Uuid) -> Uuid {
        run::create(
            database,
            Some(thread_id),
            "Portfolio",
            &RunFingerprint {
                index_snapshot: "sha256:index".into(),
                model: None,
                served_provider: None,
                provider_tier: None,
                prompts_version: 1,
                adapters: BTreeMap::new(),
                backend_as_of: Utc::now(),
            },
            vec![StepDefinition {
                key: "detect".into(),
                kind: run::RunStepKind::Detect,
                input: serde_json::json!({}),
                depends_on: Vec::new(),
            }],
        )
        .unwrap()
        .id
    }

    fn finding(value: &str, severity: Severity) -> Finding {
        let as_of = "2026-07-29T09:14:00Z".parse().unwrap();
        let citation = Citation {
            document_id: "doc-1".into(),
            backend_record_id: "record-1".into(),
            page: 3,
            bbox: BBox {
                x1: 1.0,
                y1: 2.0,
                x2: 3.0,
                y2: 4.0,
            },
            record_as_of: as_of,
        };
        Finding {
            id: Uuid::new_v5(&Uuid::NAMESPACE_URL, b"finding-1"),
            fingerprint: "sha256:stable-structure".into(),
            detector: "counterparty_concentration".into(),
            severity,
            lifecycle: FindingLifecycle::New,
            verdict: crate::contracts::Verdict::Confirmed,
            headline: "Counterparty concentration above configured threshold".into(),
            rule: "Exact deterministic rule".into(),
            entities: vec!["alpha".into(), "beta".into()],
            evidence: EvidenceTable {
                columns: vec!["Value".into()],
                first: EvidenceRow {
                    id: "edge-1".into(),
                    cells: BTreeMap::from([(
                        "Value".into(),
                        EvidenceValue {
                            value: value.into(),
                            provenance: ProvenanceClass::Sourced,
                            citation: citation.clone(),
                        },
                    )]),
                    citation,
                },
                rest: Vec::new(),
                methodology: "exact".into(),
                as_of,
            },
            metrics: BTreeMap::from([("value".into(), value.into())]),
            interpretation: None,
            why_benign: Vec::new(),
            weakest_link_confidence: 1.0,
        }
    }

    #[test]
    fn dismissal_stays_suppressed_until_underlying_data_changes() {
        let database = Database::open_in_memory().unwrap();
        let thread_id = Uuid::new_v4();
        let first_run = run(&database, thread_id);
        let first = persist_for_run(
            &database,
            first_run,
            vec![finding("1000.00", Severity::Medium)],
        )
        .unwrap();
        assert_eq!(first[0].lifecycle, FindingLifecycle::New);
        dismiss(
            &database,
            first_run,
            &first[0].fingerprint,
            "Known anchor customer",
            "analyst-1",
            None,
        )
        .unwrap();
        assert_eq!(
            list_for_run(&database, first_run).unwrap()[0].lifecycle,
            FindingLifecycle::Dismissed
        );

        let same_run = run(&database, thread_id);
        let same = persist_for_run(
            &database,
            same_run,
            vec![finding("1000.00", Severity::Medium)],
        )
        .unwrap();
        assert_eq!(same[0].lifecycle, FindingLifecycle::Dismissed);

        let changed_run = run(&database, thread_id);
        let changed = persist_for_run(
            &database,
            changed_run,
            vec![finding("1250.00", Severity::Medium)],
        )
        .unwrap();
        assert_eq!(
            changed[0].lifecycle,
            FindingLifecycle::ChangedAfterDismissal
        );
    }

    #[test]
    fn missing_previous_finding_is_not_checked_without_saved_inputs_and_notes_survive() {
        let database = Database::open_in_memory().unwrap();
        let thread_id = Uuid::new_v4();
        let first_run = run(&database, thread_id);
        let first =
            persist_for_run(&database, first_run, vec![finding("1000", Severity::High)]).unwrap();
        add_note(
            &database,
            &first[0].fingerprint,
            Some("Q2 2026"),
            "Monitor the contract renewal.",
            "analyst-1",
        )
        .unwrap();

        let second_run = run(&database, thread_id);
        let second = persist_for_run(&database, second_run, Vec::new()).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].lifecycle, FindingLifecycle::Unchanged);
        assert_eq!(second[0].verdict, Verdict::NotChecked);
        assert!(second[0].rule.contains("Resolution was not established"));
        assert_eq!(notes(&database, &first[0].fingerprint).unwrap().len(), 1);
    }

    #[test]
    fn interrupted_runs_do_not_erase_history_and_other_scopes_do_not_inherit_it() {
        let database = Database::open_in_memory().unwrap();
        let thread = Uuid::new_v4();
        let first = run(&database, thread);
        let observed =
            persist_for_run(&database, first, vec![finding("1000", Severity::High)]).unwrap();
        let _interrupted = run(&database, thread);
        let current = run(&database, thread);
        let carried = persist_for_run(&database, current, vec![]).unwrap();
        assert_eq!(carried.len(), 1);
        assert_eq!(carried[0].fingerprint, observed[0].fingerprint);
        assert_eq!(carried[0].verdict, Verdict::NotChecked);
        let other = run(&database, thread);
        database
            .with_connection(|c| {
                c.execute(
                    "UPDATE runs SET scope='Another entity' WHERE id=?1",
                    [other.to_string()],
                )
            })
            .unwrap();
        assert!(
            persist_for_run(&database, other, vec![])
                .unwrap()
                .is_empty()
        );
        assert_eq!(list_for_run(&database, first).unwrap(), observed);
    }

    #[test]
    fn all_four_verdicts_round_trip_without_collapsing_unsupported_and_not_checked() {
        let database = Database::open_in_memory().unwrap();
        let run_id = run(&database, Uuid::new_v4());
        let expected = [
            Verdict::Confirmed,
            Verdict::Contradicted,
            Verdict::Unsupported,
            Verdict::NotChecked,
        ];
        let findings = expected
            .iter()
            .enumerate()
            .map(|(index, verdict)| {
                let mut item = finding("1000", Severity::Medium);
                item.id = Uuid::new_v5(&Uuid::NAMESPACE_URL, format!("verdict-{index}").as_bytes());
                item.fingerprint = format!("sha256:verdict-{index}");
                item.verdict = *verdict;
                item
            })
            .collect();
        persist_for_run(&database, run_id, findings).unwrap();
        let actual: BTreeSet<_> = list_for_run(&database, run_id)
            .unwrap()
            .into_iter()
            .map(|finding| finding.verdict)
            .collect();
        assert_eq!(actual, expected.into_iter().collect());
        assert!(actual.contains(&Verdict::Unsupported));
        assert!(actual.contains(&Verdict::NotChecked));
    }
}
