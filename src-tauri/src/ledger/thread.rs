//! Freeze the selected comparison as a local review turn. Explicitly select
//! the cited documents so later follow-ups use the same starting scope.
use super::{Assessment, Entry, Record, assessment_name, get};
use crate::{
    AppState,
    checks::claim::ClaimAssertion,
    contracts::{
        BBox, Citation, ComposedText, EvidenceCard, EvidenceKind, GroundedAnswer, GroundedClaim,
        SeriesKey, SourceKind, ThreadKind, ThreadSummary, canonical_period_ordinal,
    },
    models::store::json_error,
    runtime::grounding,
};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;
use tauri::State;
use uuid::Uuid;

pub(crate) fn assertion(db: &Connection, record: &Record) -> rusqlite::Result<ClaimAssertion> {
    let id = record
        .id
        .strip_prefix("assertion/")
        .ok_or(rusqlite::Error::InvalidQuery)?;
    let payload: String = db.query_row(
        "SELECT payload FROM document_claims WHERE id=?1",
        [id],
        |r| r.get(0),
    )?;
    let claim: ClaimAssertion = serde_json::from_str(&payload).map_err(json_error)?;
    if claim.citation.document_id != record.document_id
        || i64::from(claim.citation.page) != record.page
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(claim)
}

fn citation(db: &Connection, record: &Record, statement: bool) -> rusqlite::Result<Citation> {
    if statement && record.id.starts_with("assertion/") {
        return Ok(assertion(db, record)?.citation);
    }
    let id = if statement {
        record.id.strip_prefix("fact/").unwrap_or(&record.id)
    } else {
        &record.id
    };
    db.query_row(
        "SELECT backend_record_id,source_bbox,record_as_of FROM fact_claims
        WHERE id=?1 AND active=1 AND source_document_id=?2 AND source_page=?3",
        params![id, record.document_id, record.page],
        |r| {
            let raw: String = r.get(1)?;
            let bbox = if raw.trim() == "{}" {
                BBox {
                    x1: 0.,
                    y1: 0.,
                    x2: 0.,
                    y2: 0.,
                }
            } else {
                serde_json::from_str(&raw).map_err(json_error)?
            };
            Ok(Citation {
                document_id: record.document_id.clone(),
                page: record.page.try_into().map_err(json_error)?,
                backend_record_id: r.get(0)?,
                bbox,
                record_as_of: DateTime::from_timestamp(r.get(2)?, 0)
                    .ok_or(rusqlite::Error::InvalidQuery)?,
            })
        },
    )
}

#[derive(Clone, Copy)]
enum Role {
    Statement,
    Filing,
    ConflictingFiling,
}

fn source(
    db: &Connection,
    entry: &Entry,
    record: &Record,
    role: Role,
) -> rusqlite::Result<EvidenceCard> {
    let statement = matches!(role, Role::Statement);
    let (id, slot) = match role {
        Role::Statement if record.id.starts_with("assertion/") => (
            format!(
                "ledger:statement:{}:{}",
                assessment_name(entry.verdict),
                record.id
            ),
            "V1",
        ),
        Role::Statement => (
            format!("ledger:statement:{}", assessment_name(entry.verdict)),
            "V1",
        ),
        Role::Filing => ("ledger:filing".to_owned(), "V2"),
        Role::ConflictingFiling => ("ledger:conflict".to_owned(), "V4"),
    };
    let pointer = citation(db, record, statement)?;
    let mut value = record.value.clone();
    if let Some(scale) = record.scale.filter(|s| *s != 0) {
        value.push_str(&format!(" × 10^{scale}"));
    }
    if let Some(unit) = record.unit.as_ref().or(record.currency.as_ref()) {
        value.push(' ');
        value.push_str(unit);
    }
    let mut values = BTreeMap::from([(slot.to_owned(), value.clone())]);
    if !matches!(role, Role::ConflictingFiling) {
        values.insert("V3".to_owned(), entry.period.clone());
    }
    let label = record.source.rsplit(['/', '\\']).next().unwrap_or("Source");
    let label = match label {
        "local_pdf" => "Filing",
        "sec_edgar" => "SEC EDGAR company facts",
        "analyst" => "Analyst entry",
        "local_workbook" => "Workbook",
        name => name,
    };
    Ok(EvidenceCard {
        id,
        kind: if statement && record.id.starts_with("assertion/") {
            EvidenceKind::Chunk
        } else {
            EvidenceKind::Fact
        },
        label: format!("{} · {label}", entry.company),
        summary: if statement {
            entry.title.clone()
        } else {
            format!("{} · {} · {value}", entry.measure, entry.period)
        },
        values,
        // Describe comparable filed observations to the follow-up planner.
        // A quotation or forecast is never part of a reported series.
        series_key: if statement {
            None
        } else {
            canonical_period_ordinal(&entry.period).map(|period_ordinal| SeriesKey {
                entity_id: entry.entity_id.clone(),
                entity_name: entry.company.clone(),
                metric: entry.measure.clone(),
                period: entry.period.clone(),
                period_ordinal,
                unit: record.unit.clone().or_else(|| record.currency.clone()),
            })
        },
        source_kind: SourceKind::LocalDocument,
        as_of: pointer.record_as_of,
        citation: Some(pointer),
        confidence: 1.,
        used_by: vec![],
    })
}

fn answer(db: &Connection, entry: &Entry) -> rusqlite::Result<GroundedAnswer> {
    let mut cards = vec![source(db, entry, &entry.statement, Role::Statement)?];
    let mut unsupported = Vec::new();
    let mut text = "The statement gives {V1} for {V3}.";
    if let Some(filed) = &entry.filing {
        cards.push(source(db, entry, filed, Role::Filing)?);
        text = "For {V3}, the statement gives {V1} and the filing reports {V2}.";
    }
    let mut claims = vec![GroundedClaim {
        text: ComposedText::new(text).map_err(json_error)?,
        card_ids: cards.iter().map(|c| c.id.clone()).collect(),
        figures: BTreeMap::new(),
    }];
    if let Some(other) = &entry.conflicting_filing {
        let filing = cards.get(1).ok_or(rusqlite::Error::InvalidQuery)?;
        let competing = source(db, entry, other, Role::ConflictingFiling)?;
        claims.push(GroundedClaim {
            text: ComposedText::new(
                "A second record gives {V4} for the same period. The two records do not reconcile.",
            )
            .map_err(json_error)?,
            card_ids: vec![filing.id.clone(), competing.id.clone()],
            figures: BTreeMap::new(),
        });
        cards.push(competing);
    }
    let question = if entry.conflicting_filing.is_some() {
        Some("Which public disclosure reconciles the different figures")
    } else if entry.tracked {
        Some("Which published results can we use to check the forecast")
    } else if entry.verdict == Assessment::Unverified {
        Some(
            if entry.filing.is_some()
                || entry.gap.as_deref() == Some("Multiple bases or currencies")
            {
                "Where can we find a filing on the same reporting basis"
            } else {
                "Where can we find an independent filing"
            },
        )
    } else if entry.cause.is_some() {
        Some("Which public filing explains the causes of the change")
    } else {
        None
    };
    if let Some(question) = question {
        unsupported.push(format!(
            "{question} for {}’s {} in {}?",
            entry.company, entry.measure, entry.period
        ));
    }
    let draft = GroundedAnswer {
        claims,
        cards,
        charts: vec![],
        unsupported,
        coverage: Default::default(),
    };
    let result = grounding::verify(&draft, &draft.cards);
    if result.all_claims_rejected || result.answer.claims.len() != draft.claims.len() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(result.answer)
}

#[tauri::command]
pub fn review_claim_in_thread(
    state: State<'_, AppState>,
    id: String,
    fingerprint: String,
) -> Result<ThreadSummary, String> {
    state.require_portfolio()?;
    create_review(&state.database, &id, &fingerprint)
}

fn create_review(
    database: &crate::index::database::Database,
    id: &str,
    fingerprint: &str,
) -> Result<ThreadSummary, String> {
    // threads::messages plans follow-ups for the new answer on first read.
    database
        .with_connection(|db| {
            let tx = db.transaction()?;
            let entry = get(&tx, id)?;
            if entry.fingerprint != fingerprint {
                return Ok(None);
            }
            let result = answer(&tx, &entry)?;
            let thread = ThreadSummary {
                id: Uuid::new_v4(),
                kind: ThreadKind::Review,
                title: format!("{} · {}", entry.company, entry.measure)
                    .chars()
                    .take(120)
                    .collect(),
                period: Some(entry.period.clone()),
                pinned: false,
                scope: "Claims ledger".into(),
                updated_at: Utc::now(),
            };
            crate::runtime::threads::insert_review(
                &tx,
                &thread,
                &result,
                &format!("Check this claim against the filing. {}", entry.title),
                &format!("{} · ", assessment_name(entry.verdict)),
            )?;
            tx.commit()?;
            Ok(Some(thread))
        })
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "The evidence changed. Refresh the ledger and reopen the claim.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_review_reopens_with_evidence_and_suggestions() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        let id = "assertion/briefing-pricing";
        let fingerprint = database
            .with_connection(|db| {
                crate::index::sample::seed(db)?;
                Ok(get(db, id)?.fingerprint)
            })
            .unwrap();
        assert!(create_review(&database, id, "old").is_err());
        let review = create_review(&database, id, &fingerprint).unwrap();
        let messages = crate::runtime::threads::messages(&database, review.id).unwrap();
        assert_eq!(messages.len(), 2);
        let answer = messages[1].grounding.as_ref().unwrap();
        assert!(answer.cards[0].series_key.is_none());
        assert_eq!(
            answer.cards[1].series_key.as_ref().unwrap().period,
            "FY2024"
        );
        assert!(!messages[1].follow_ups.is_empty());
    }

    #[test]
    fn distinguishes_disputed_wording_from_a_second_filing() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        database.with_connection(|db| {
            crate::index::sample::seed(db)?;
            let wording = get(db, "assertion/briefing-pricing")?;
            let review = answer(db, &wording)?;
            assert_eq!(review.cards.len(), 2);
            assert_eq!(review.claims.len(), 1);
            assert!(review.unsupported[0].contains("causes"));

            db.execute(
                "UPDATE fact_claims SET authority='primary',provenance='sourced',
                 source_document_id='sample-report-sample-meridian-materials-FY2023',
                 source_id='local_pdf', record_as_of=record_as_of-60
                 WHERE id='sample-claim-revenue-analyst'", [],
            )?;
            let conflict = get(db, "assertion/briefing-reported")?;
            assert_eq!(conflict.verdict, Assessment::Disputed);
            let review = answer(db, &conflict)?;
            assert_eq!(review.cards.len(), 3);
            assert_eq!(review.claims.len(), 2);
            assert_eq!(review.claims[0].figures["V2"], "521000000 SAR");
            assert_eq!(review.claims[1].figures["V4"], "519000000 SAR");
            assert_eq!(review.claims[1].card_ids, ["ledger:filing", "ledger:conflict"]);
            assert_ne!(review.cards[1].citation.as_ref().unwrap().document_id,
                       review.cards[2].citation.as_ref().unwrap().document_id);
            assert!(review.unsupported[0].contains("reconciles"));

            db.execute("UPDATE fact_claims SET value='521000000' WHERE id='sample-claim-revenue-analyst'", [])?;
            let matching = get(db, "assertion/briefing-reported")?;
            assert!(matching.conflicting_filing.is_none());
            assert_ne!(matching.fingerprint, conflict.fingerprint);
            assert!(answer(db, &matching)?.unsupported.is_empty());
            Ok(())
        }).unwrap();
    }
}
