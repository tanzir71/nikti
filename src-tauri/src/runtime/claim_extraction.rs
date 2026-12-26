//! Models locate verbatim fields; Rust validates identity, dimensions and exact
//! numeric tokens. Assertions are stored separately and never become source facts.
use crate::{
    checks::claim::ClaimAssertion,
    contracts::Citation,
    index::{database::Database, ingest::Embedder},
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::{InferenceManager, InferenceState},
        prompts,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct LocatedClaim {
    label: String,
    period: String,
    value: String,
    unit: String,
    scale: String,
    quote: String,
}

/// Numeric strings here are copied evidence, not authored prose. A substring of
/// another numeric literal (e.g. 12 in 120) is never accepted as an observation.
fn token_in(text: &str, token: &str) -> bool {
    !token.is_empty()
        && text.match_indices(token).any(|(start, _)| {
            let end = start + token.len();
            let part = |c: char| c.is_alphanumeric() || c == '.' || c == ',' || c == '_';
            (start == 0 || text[..start].chars().next_back().is_none_or(|c| !part(c)))
                && (end == text.len() || text[end..].chars().next().is_none_or(|c| !part(c)))
        })
}

fn validate(
    located: LocatedClaim,
    supplied: &str,
    entity: &str,
    citation: Citation,
) -> Result<ClaimAssertion, String> {
    if located.quote.trim().is_empty() || !supplied.contains(&located.quote) {
        return Err("Claim quote is not verbatim in the supplied excerpt".into());
    }
    let model = crate::models::registry::resolve_alias(&located.label)
        .ok_or("Claim label is not a canonical model alias")?;
    for field in [
        &located.label,
        &located.period,
        &located.value,
        &located.unit,
        &located.scale,
    ] {
        if !token_in(&located.quote, field) {
            return Err("Claim fields must be complete verbatim tokens in the cited quote".into());
        }
    }
    let integer = located
        .value
        .trim_start_matches(['-', '+'])
        .split('.')
        .next()
        .unwrap_or("");
    let groups: Vec<_> = integer.split(',').collect();
    if groups.len() > 1
        && (groups[0].is_empty() || groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3))
    {
        return Err("Ambiguous numeric separators in the source amount".into());
    }
    let normalized = located.value.replace(',', "");
    normalized
        .parse::<rust_decimal::Decimal>()
        .map_err(|_| "Claim amount is not an exact Decimal literal")?;
    if !located.quote.trim_start().starts_with(&located.label) {
        return Err("Claim span must start with its metric label".into());
    }
    let mut remainder = located.quote.clone();
    for field in [
        &located.label,
        &located.period,
        &located.value,
        &located.unit,
        &located.scale,
    ] {
        remainder = remainder.replace(field, " ");
    }
    if remainder.contains(['<', '>', '~'])
        || remainder
            .split(|c: char| !c.is_alphabetic())
            .filter(|s| !s.is_empty())
            .any(|word| {
                !matches!(
                    word.to_ascii_lowercase().as_str(),
                    "was"
                        | "is"
                        | "were"
                        | "at"
                        | "for"
                        | "in"
                        | "of"
                        | "amounted"
                        | "to"
                        | "totaled"
                        | "totalled"
                        | "fiscal"
                        | "year"
                )
            })
    {
        return Err("Only explicit equality claims are supported; qualified, comparative, negative or ambiguous wording is not checked".into());
    }
    let scale = match located.scale.to_ascii_lowercase().as_str() {
        "units" => 0,
        "thousand" | "thousands" => 3,
        "million" | "millions" => 6,
        "billion" | "billions" => 9,
        _ => {
            return Err(
                "Claim scale must be explicit: units, thousands, millions or billions".into(),
            );
        }
    };
    if model.unit_required
        && !matches!(
            located.unit.as_str(),
            "SAR" | "USD" | "EUR" | "GBP" | "JPY" | "AED" | "CHF" | "CNY" | "INR"
        )
    {
        return Err("Claim currency must be an explicit supported currency code".into());
    }
    // Multiple amounts or dimensional assertions in one span are ambiguous.
    let without_period = located.quote.replace(&located.period, "");
    let numeric = without_period
        .split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '-' | '+'))
        .filter(|s| s.chars().any(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>();
    if numeric != [located.value.as_str()] {
        return Err("Claim quote must contain one unambiguous amount apart from its period".into());
    }
    Ok(ClaimAssertion {
        entity_id: entity.into(),
        model_id: model.id.into(),
        period: located.period,
        value: located.value,
        unit: Some(located.unit),
        scale: Some(scale),
        source_span: located.quote,
        citation,
    })
}

fn record_gap(database: &Database, document: &str, reason: &str) -> Result<(), String> {
    database.with_connection(|c| c.execute("INSERT INTO app_metadata(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![format!("claim_extraction:{document}"), reason]).map(|_| ())).map_err(|e| e.to_string())
}

pub async fn extract_document(
    database: &Database,
    inference: &InferenceManager,
    document: &str,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let status = inference.status();
    if status.state != InferenceState::Ready {
        let reason = format!("Claim extraction not checked: {}", status.message);
        record_gap(database, document, &reason)?;
        return Ok(reason);
    }
    let metadata: (Option<String>, Option<String>, i64) = database
        .with_connection(|c| {
            c.query_row(
                "SELECT company_id,backend_record_id,fetched_at FROM documents WHERE id=?1",
                [document],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .map_err(|e| e.to_string())?;
    let Some(entity) = metadata.0 else {
        let reason =
            "Claim extraction not checked: the document has no confirmed entity association";
        record_gap(database, document, reason)?;
        return Ok(reason.into());
    };
    let Some(record_id) = metadata.1 else {
        let reason = "Claim extraction not checked: the document has no source record identifier";
        record_gap(database, document, reason)?;
        return Ok(reason.into());
    };
    let query = "revenue assets income cash flow financial statement";
    let vector = crate::index::embedding::DeterministicLocalEmbedder.embed(query)?;
    let hits = crate::index::search::hybrid_search_document(database, query, &vector, 8, document)
        .map_err(|e| e.to_string())?;
    let mut claims = Vec::new();
    let mut rejected = Vec::new();
    for hit in &hits {
        if cancel.is_cancelled() {
            record_gap(
                database,
                document,
                "Claim extraction cancelled; prior assertions retained",
            )?;
            return Ok("Claim extraction cancelled".into());
        }
        let (Some(page), Some(bbox)) = (hit.page, hit.bbox.as_deref()) else {
            rejected.push("Retrieved excerpt has no page or bounding box".to_string());
            continue;
        };
        let text = crate::llm::harness::excerpt(&hit.text, 700);
        let completion = inference
            .execute_required_tool::<LocatedClaim>(
                database,
                None,
                CallSite::ClaimExtraction,
                DataClass::Confidential,
                vec![
                    ChatMessage {
                        role: "system".into(),
                        content: prompts::CLAIM_EXTRACTION.system.into(),
                    },
                    ChatMessage {
                        role: "user".into(),
                        content: format!("Evidence excerpt: {text}"),
                    },
                ],
                "locate_claim",
                "Copy one explicit assertion with its source dimensions.",
                cancel,
            )
            .await;
        let completion = match completion {
            Ok(c) => c,
            Err(error) => {
                rejected.push(error.to_string());
                break;
            }
        };
        let citation = Citation {
            document_id: document.into(),
            backend_record_id: record_id.clone(),
            page,
            bbox: serde_json::from_str(bbox).map_err(|e| e.to_string())?,
            record_as_of: chrono::DateTime::from_timestamp(metadata.2, 0)
                .ok_or("Invalid source timestamp")?,
        };
        match validate(completion.output, text, &entity, citation) {
            Ok(claim) => claims.push((claim, completion.served_model)),
            Err(reason) => rejected.push(reason),
        }
    }
    // Replacing assertions is atomic. Empty or failed extraction retains prior
    // evidence and adds a current gap so it cannot imply a fresh clean check.
    if !claims.is_empty() {
        database.with_connection(|c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM document_claims WHERE document_id=?1", [document])?;
            for (claim, model) in &claims {
                let payload = serde_json::to_string(claim).map_err(crate::models::store::json_error)?;
                let hash = hex::encode(Sha256::digest(payload.as_bytes()));
                tx.execute("INSERT OR IGNORE INTO document_claims(id,document_id,payload,input_fingerprint,extractor_model,extracted_at) VALUES(?1,?2,?3,?1,?4,?5)", rusqlite::params![hash, document, payload, model, chrono::Utc::now().timestamp()])?;
            }
            tx.commit()
        }).map_err(|e| e.to_string())?;
    }
    rejected.sort();
    rejected.dedup();
    let message = format!(
        "{} validated claim spans from {} retrieved excerpts. Remaining document content is not checked. {}",
        claims.len(),
        hits.len(),
        rejected.join("; ")
    );
    record_gap(database, document, &message)?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn located() -> LocatedClaim {
        LocatedClaim {
            label: "Revenue".into(),
            period: "FY2025".into(),
            value: "1,200.001".into(),
            unit: "SAR".into(),
            scale: "millions".into(),
            quote: "Revenue FY2025 SAR 1,200.001 millions".into(),
        }
    }
    fn citation() -> Citation {
        Citation {
            document_id: "memo".into(),
            backend_record_id: "memo-record".into(),
            page: 2,
            bbox: crate::contracts::BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
            },
            record_as_of: chrono::Utc::now(),
        }
    }
    #[test]
    fn extraction_preserves_exact_values_and_rejects_invented_dimensions() {
        let input = located().quote;
        let claim = validate(located(), &input, "entity", citation()).unwrap();
        assert_eq!(claim.value, "1,200.001");
        assert_eq!(claim.scale, Some(6));
        let mut wrong = located();
        wrong.label = "Assets".into();
        assert!(validate(wrong, &input, "entity", citation()).is_err());
        let mut wrong = located();
        wrong.value = "200.001".into();
        assert!(validate(wrong, &input, "entity", citation()).is_err());
        let mut wrong = located();
        wrong.scale = "thousands".into();
        assert!(validate(wrong, &input, "entity", citation()).is_err());
    }
}
