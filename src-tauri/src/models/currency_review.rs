//! Analyst currency decisions bind exact original claims and ECB observations.
//! They never rewrite a source claim or collapse its original currency group.
use super::{
    currency::{self, CurrencyProjection},
    decisions::ResolutionDecision,
    store,
};
use crate::{
    contracts::{Disagreement, DisagreementStatus, FactClaim, Verdict},
    index::database::Database,
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, ts_rs::TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CurrencyComparison {
    pub left: FactClaim,
    pub right: FactClaim,
    pub projection: Option<CurrencyProjection>,
    pub not_checked_reason: Option<String>,
}
fn hash(value: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(value.as_ref()))
}
fn sql_error(message: impl Into<String>) -> rusqlite::Error {
    rusqlite::Error::InvalidParameterName(message.into())
}
fn financial(claim: &FactClaim) -> bool {
    ["balance_sheet.", "income_statement.", "cash_flow."]
        .iter()
        .any(|p| claim.model_id.starts_with(p))
}
fn origin(claim: &FactClaim) -> &str {
    claim
        .extra
        .get("origin_source_id")
        .map(String::as_str)
        .unwrap_or(&claim.source_id)
}
fn interval(claim: &FactClaim) -> String {
    currency::rate_window(claim)
        .map(|w| format!("{}/{}", w.reporting.start, w.reporting.end))
        .unwrap_or_else(|_| claim.period.clone())
}

pub(crate) fn refresh(
    connection: &Connection,
    as_of: chrono::DateTime<Utc>,
) -> rusqlite::Result<Vec<Disagreement>> {
    let claims = store::claims(connection)?;
    let rates = claims
        .iter()
        .filter(|c| c.model_id == "fx.reference_rate")
        .cloned()
        .collect::<Vec<_>>();
    let mut statement = connection
        .prepare("SELECT id,last_error FROM sources WHERE last_error IS NOT NULL ORDER BY id")?;
    let errors = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    drop(statement);
    let mut groups: BTreeMap<_, Vec<&FactClaim>> = BTreeMap::new();
    for claim in claims.iter().filter(|c| financial(c)) {
        groups
            .entry((
                &claim.entity_id,
                &claim.model_id,
                claim.basis,
                interval(claim),
            ))
            .or_default()
            .push(claim);
    }
    let mut output = Vec::new();
    connection.execute("UPDATE currency_reviews SET active=0 WHERE active=1", [])?;
    for group in groups.into_values() {
        for (i, left) in group.iter().enumerate() {
            for right in group
                .iter()
                .skip(i + 1)
                .filter(|r| r.currency != left.currency && origin(r) != origin(left))
            {
                if output.len() >= 4096 {
                    return Err(sql_error(
                        "Currency comparison limit exceeded; fewer than 4097 source pairs are supported per local store",
                    ));
                }
                let mut identity = [left.id.as_str(), right.id.as_str()];
                identity.sort();
                let pair = hash(serde_json::to_vec(&identity).map_err(store::json_error)?);
                let window = currency::rate_window(left);
                let days = window
                    .as_ref()
                    .ok()
                    .map(|w| {
                        w.observations
                            .publication_days()
                            .iter()
                            .map(ToString::to_string)
                            .collect::<BTreeSet<_>>()
                    })
                    .unwrap_or_default();
                let relevant = rates
                    .iter()
                    .filter(|r| {
                        [left.currency.as_str(), right.currency.as_str()]
                            .contains(&r.currency.as_str())
                            && days.contains(&r.period)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                let source_error = [left.source_id.as_str(), right.source_id.as_str(), "ecb_fx"]
                    .into_iter()
                    .find_map(|source| errors.get(source).map(|e| format!("{source}: {e}")));
                let identity_error = [*left, *right]
                    .into_iter()
                    .find_map(|c| c.extra.get("unmet_identity_link"));
                let comparison = match source_error.as_ref() {
                    Some(reason) => Err(format!("A participating source is unavailable: {reason}")),
                    None if identity_error.is_some() => Err(format!(
                        "Entity identity requires review: {}",
                        identity_error.unwrap()
                    )),
                    None if window
                        .as_ref()
                        .is_ok_and(|w| w.observations.end > as_of.date_naive()) =>
                    {
                        Err("The reporting interval ends after the current date".into())
                    }
                    None => currency::project(left, right, &relevant),
                };
                let mut inputs = vec![(*left).clone(), (*right).clone()];
                inputs.extend(relevant);
                let fingerprint = hash(
                    serde_json::to_vec(&(
                        "ecb-currency-review-v1",
                        store::input_fingerprint(&inputs),
                        &comparison,
                    ))
                    .map_err(store::json_error)?,
                );
                let id = format!("currency:{fingerprint}");
                let existing: Option<String> = connection
                    .query_row(
                        "SELECT payload FROM currency_reviews WHERE id=?1",
                        [&id],
                        |r| r.get(0),
                    )
                    .optional()?;
                let review = if let Some(payload) = existing {
                    serde_json::from_str::<Disagreement>(&payload).map_err(store::json_error)?
                } else {
                    let (projection, reason) = match comparison {
                        Ok(projection) => (Some(projection), None),
                        Err(reason) => (None, Some(reason)),
                    };
                    Disagreement {
                        id: id.clone(),
                        entity_id: left.entity_id.clone(),
                        model_id: left.model_id.clone(),
                        period: interval(left),
                        basis: left.basis,
                        currency: "EUR".into(),
                        claim_ids: vec![left.id.clone(), right.id.clone()],
                        spread: projection.as_ref().map(|p| p.delta.clone()),
                        reason: reason.clone().unwrap_or_else(|| {
                            "Source amounts compared in EUR using cited ECB reference rates".into()
                        }),
                        status: if projection
                            .as_ref()
                            .is_some_and(|p| p.verdict == Verdict::Confirmed)
                        {
                            DisagreementStatus::Resolved
                        } else {
                            DisagreementStatus::Open
                        },
                        resolved_claim_id: None,
                        decision_reason: None,
                        decided_by: None,
                        decided_at: None,
                        first_seen_at: Utc::now(),
                        currency_comparison: Some(CurrencyComparison {
                            left: (*left).clone(),
                            right: (*right).clone(),
                            projection,
                            not_checked_reason: reason,
                        }),
                    }
                };
                connection.execute("INSERT INTO currency_reviews(id,pair_key,input_fingerprint,entity_id,model_id,active,payload) VALUES(?1,?2,?3,?4,?5,1,?6) ON CONFLICT(id) DO UPDATE SET active=1",params![id,pair,fingerprint,review.entity_id,review.model_id,serde_json::to_string(&review).map_err(store::json_error)?])?;
                output.push(review);
            }
        }
    }
    Ok(output)
}

pub fn current(database: &Database) -> Result<Vec<Disagreement>, String> {
    database
        .with_connection(|connection| {
            let tx = connection.transaction()?;
            let reviews = refresh(&tx, Utc::now())?;
            tx.commit()?;
            Ok(reviews)
        })
        .map_err(|e| e.to_string())
}
pub fn is_disagreement(review: &Disagreement) -> bool {
    !review
        .currency_comparison
        .as_ref()
        .and_then(|c| c.projection.as_ref())
        .is_some_and(|p| p.verdict == Verdict::Confirmed)
}
pub fn is_blocking(review: &Disagreement) -> bool {
    is_disagreement(review) && review.status != DisagreementStatus::Resolved
}
pub fn list(database: &Database, entity: Option<&str>) -> Result<Vec<Disagreement>, String> {
    Ok(current(database)?
        .into_iter()
        .filter(|r| entity.is_none_or(|e| e == r.entity_id) && is_disagreement(r))
        .collect())
}

pub(super) fn decide(
    database: &Database,
    decision: &ResolutionDecision,
    actor: &str,
) -> Result<Disagreement, String> {
    database.with_connection(|connection|{
        let tx=connection.transaction()?;
        let mut review=refresh(&tx,Utc::now())?.into_iter().find(|r|r.id==decision.disagreement_id).ok_or_else(||sql_error("Source amounts or exchange-rate evidence changed; review the current currency comparison"))?;
        let comparison=review.currency_comparison.as_ref().ok_or_else(||sql_error("Currency evidence is missing"))?;
        if let Some(id)=&decision.selected_claim_id {
            if !review.claim_ids.contains(id) {return Err(sql_error("Selected claim does not belong to this currency comparison"));}
            if comparison.projection.is_none() {return Err(sql_error("Currency comparison is NotChecked; obtain complete, available rate evidence before selecting a source"));}
        }
        review.status=if decision.selected_claim_id.is_some(){DisagreementStatus::Resolved}else{DisagreementStatus::Accepted};
        review.resolved_claim_id=decision.selected_claim_id.clone();review.decision_reason=Some(decision.reason.trim().into());review.decided_by=Some(actor.into());review.decided_at=Some(Utc::now());
        tx.execute("INSERT INTO currency_review_decisions(id,comparison_id,input_fingerprint,selected_claim_id,reason,decided_by,decided_at) SELECT ?1,id,input_fingerprint,?3,?4,?5,?6 FROM currency_reviews WHERE id=?2",params![uuid::Uuid::new_v4().to_string(),review.id,decision.selected_claim_id,decision.reason.trim(),actor,review.decided_at.unwrap().timestamp()])?;
        tx.execute("UPDATE currency_reviews SET payload=?2 WHERE id=?1",params![review.id,serde_json::to_string(&review).map_err(store::json_error)?])?;
        tx.commit()?;Ok(review)
    }).map_err(|e|e.to_string())
}

#[cfg(test)]
#[path = "currency_review_tests.rs"]
mod tests;
