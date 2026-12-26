//! Canonical claims and deterministic resolution. No network access is permitted here.
use crate::contracts::{
    Basis, Citation, Disagreement, DisagreementStatus, FactClaim, ResolutionMethod, ResolvedFact,
    Verdict,
};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub fn json_error(error: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}
fn tag(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("closed enum serializes")
        .as_str()
        .expect("closed enum is a string")
        .into()
}
fn decode<T: serde::de::DeserializeOwned>(value: String) -> rusqlite::Result<T> {
    serde_json::from_value(serde_json::Value::String(value)).map_err(json_error)
}
fn timestamp(value: i64) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::from_timestamp(value, 0).ok_or_else(|| {
        rusqlite::Error::InvalidParameterName("claim timestamp is out of range".into())
    })
}

pub fn claims(connection: &Connection) -> rusqlite::Result<Vec<FactClaim>> {
    let mut statement = connection.prepare("SELECT id, entity_id, model_id, period, basis, currency, restatement_index, value, unit, scale, source_id, authority, provenance, backend_record_id, source_document_id, source_page, source_bbox, adapter_id, adapter_version, fetched_at, record_as_of, extra_json FROM fact_claims WHERE active = 1 ORDER BY id COLLATE BINARY")?;
    statement
        .query_map([], |row| {
            let extras: BTreeMap<String, serde_json::Value> =
                serde_json::from_str(&row.get::<_, String>(21)?).map_err(json_error)?;
            Ok(FactClaim {
                id: row.get(0)?,
                entity_id: row.get(1)?,
                model_id: row.get(2)?,
                period: row.get(3)?,
                basis: decode(row.get(4)?)?,
                currency: row.get(5)?,
                restatement_index: row.get(6)?,
                value: row.get(7)?,
                unit: row.get(8)?,
                scale: row.get(9)?,
                source_id: row.get(10)?,
                authority: decode(row.get(11)?)?,
                provenance: decode(row.get(12)?)?,
                citation: Citation {
                    backend_record_id: row.get(13)?,
                    document_id: row.get(14)?,
                    page: row.get(15)?,
                    bbox: serde_json::from_str(&row.get::<_, String>(16)?).map_err(json_error)?,
                    record_as_of: timestamp(row.get(20)?)?,
                },
                adapter_id: row.get(17)?,
                adapter_version: row.get(18)?,
                fetched_at: timestamp(row.get(19)?)?,
                record_as_of: timestamp(row.get(20)?)?,
                extra: extras
                    .into_iter()
                    .map(|(key, value)| {
                        (
                            key,
                            value
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| value.to_string()),
                        )
                    })
                    .collect(),
            })
        })?
        .collect()
}

pub fn persist_claim(connection: &Connection, claim: &FactClaim) -> rusqlite::Result<()> {
    let mut claim = claim.clone();
    // Migrated claims keep their identity when refreshed by their native adapter.
    let existing = connection.query_row(
        "SELECT id FROM fact_claims WHERE entity_id=?1 AND model_id=?2 AND period=?3 AND basis=?4 AND currency=?5 AND restatement_index=?6 AND source_id=?7 AND backend_record_id=?8",
        params![claim.entity_id, claim.model_id, claim.period, tag(&claim.basis), claim.currency, claim.restatement_index, claim.source_id, claim.citation.backend_record_id],
        |row| row.get::<_, String>(0),
    ).optional()?;
    if let Some(id) = existing {
        claim.id = id;
    }
    if super::registry::lookup(&claim.model_id).is_none()
        || claim.citation.document_id.trim().is_empty()
        || claim.citation.backend_record_id.trim().is_empty()
    {
        return Err(rusqlite::Error::InvalidParameterName(
            "claim requires a known model and a source citation".into(),
        ));
    }
    let payload = serde_json::to_string(&claim).map_err(json_error)?;
    let revision = hex::encode(Sha256::digest(payload.as_bytes()));
    connection.execute(
        "INSERT INTO fact_claims(id, entity_id, model_id, period, basis, currency, restatement_index, value, unit, scale, source_id, authority, provenance, backend_record_id, source_document_id, source_page, source_bbox, adapter_id, adapter_version, fetched_at, record_as_of, extra_json)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)
         ON CONFLICT(id) DO UPDATE SET value=excluded.value, unit=excluded.unit, scale=excluded.scale,
         source_document_id=excluded.source_document_id, source_page=excluded.source_page, source_bbox=excluded.source_bbox,
         fetched_at=excluded.fetched_at, record_as_of=excluded.record_as_of, adapter_version=excluded.adapter_version, extra_json=excluded.extra_json, active=1",
        params![claim.id, claim.entity_id, claim.model_id, claim.period, tag(&claim.basis), claim.currency,
            claim.restatement_index, claim.value, claim.unit, claim.scale, claim.source_id, tag(&claim.authority), tag(&claim.provenance),
            claim.citation.backend_record_id, claim.citation.document_id, claim.citation.page, serde_json::to_string(&claim.citation.bbox).map_err(json_error)?,
            claim.adapter_id, claim.adapter_version, claim.fetched_at.timestamp(), claim.record_as_of.timestamp(), serde_json::to_string(&claim.extra).map_err(json_error)?],
    )?;
    connection.execute("INSERT OR IGNORE INTO fact_claim_versions(claim_id, content_hash, payload, fetched_at) VALUES (?1,?2,?3,?4)", params![claim.id, revision, payload, claim.fetched_at.timestamp()])?;
    Ok(())
}

pub fn archive_claim(connection: &Connection, claim: &FactClaim) -> rusqlite::Result<()> {
    let payload = serde_json::to_string(claim).map_err(json_error)?;
    let revision = hex::encode(Sha256::digest(payload.as_bytes()));
    connection.execute("INSERT OR IGNORE INTO fact_claim_versions(claim_id, content_hash, payload, fetched_at) VALUES (?1,?2,?3,?4)", params![claim.id, revision, payload, claim.fetched_at.timestamp()])?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn persist_adapter_fact(
    connection: &Connection,
    fact: &crate::models::DerivedFact,
    source_id: &str,
    adapter_id: &str,
    adapter_version: &str,
    provenance: crate::contracts::ProvenanceClass,
    analyst_source: Option<&str>,
) -> rusqlite::Result<bool> {
    let payload = serde_json::to_string(fact).map_err(json_error)?;
    let Some(model) = super::registry::resolve_alias(&fact.metric) else {
        let id = format!(
            "unmapped:{}",
            hex::encode(Sha256::digest(payload.as_bytes()))
        );
        connection.execute("INSERT OR IGNORE INTO fact_claims_unmapped(id,legacy_metric,payload,reason,migrated_at) VALUES (?1,?2,?3,'unmapped_metric',?4)", params![id, fact.metric, payload, fact.citation.record_as_of.timestamp()])?;
        return Ok(false);
    };
    let source = crate::sources::SourceRegistry
        .get(source_id)
        .ok_or_else(|| {
            rusqlite::Error::InvalidParameterName(format!("unknown source {source_id}"))
        })?;
    let identity = serde_json::to_vec(&(
        source_id,
        &fact.company_id,
        model.id,
        &fact.period,
        &fact.backend_record_id,
    ))
    .map_err(json_error)?;
    let mut extra = BTreeMap::from([("legacy_metric".into(), fact.metric.clone())]);
    if let Some(cell) = analyst_source {
        extra.insert("analyst_source".into(), cell.into());
    }
    // Legacy adapters have no currency dimension separate from unit. Preserve
    // a declared currency only; non-currency units stay explicitly unspecified.
    let currency = fact
        .unit
        .as_deref()
        .filter(|unit| unit.len() == 3 && unit.bytes().all(|b| b.is_ascii_uppercase()))
        .unwrap_or("UNSPECIFIED")
        .to_string();
    let claim = FactClaim {
        id: format!("claim:{}", hex::encode(Sha256::digest(identity))),
        entity_id: fact.company_id.clone(),
        model_id: model.id.into(),
        period: fact.period.clone(),
        basis: Basis::Consolidated,
        currency,
        restatement_index: 0,
        value: fact.value.clone(),
        unit: fact.unit.clone(),
        scale: fact.scale,
        source_id: source_id.into(),
        authority: source.authority,
        provenance,
        citation: Citation {
            backend_record_id: fact.backend_record_id.clone(),
            ..fact.citation.clone()
        },
        adapter_id: adapter_id.into(),
        adapter_version: adapter_version.into(),
        fetched_at: fact.citation.record_as_of,
        record_as_of: fact.citation.record_as_of,
        extra,
    };
    persist_claim(connection, &claim)?;
    Ok(true)
}

/// Caller supplies one entity/model/period/basis/currency group; no source is preferred.
pub fn resolve_group(mut claims: Vec<FactClaim>) -> Result<ResolvedFact, String> {
    claims.sort_by(|left, right| left.id.cmp(&right.id));
    let first = claims
        .first()
        .ok_or("cannot resolve an empty claim group")?;
    if claims.iter().any(|claim| key(claim) != key(first)) {
        return Err("claim dimensions do not match".into());
    }
    let compare = |claim: &FactClaim| {
        if super::registry::lookup(&first.model_id).is_some_and(|m| {
            matches!(
                m.value_kind,
                super::ValueKind::Text | super::ValueKind::Date
            )
        }) {
            return crate::checks::compare::categorical(
                &first.value,
                &claim.value,
                &BTreeMap::new(),
            );
        }
        crate::checks::compare::exact_numeric(
            &first.value,
            &claim.value,
            first.unit.as_deref(),
            claim.unit.as_deref(),
            first.scale,
            claim.scale,
        )
    };
    let missing_identity = claims
        .iter()
        .find(|c| c.extra.contains_key("unmet_identity_link"));
    let conflict = missing_identity.or_else(|| {
        claims
            .iter()
            .skip(1)
            .find(|claim| compare(claim).verdict != Verdict::Confirmed)
    });
    let disagreement = conflict.map(|claim| {
        let compared = compare(claim);
        let values: Option<Vec<super::exact_value::Value>> = claims
            .iter()
            .map(|c| {
                if c.unit != first.unit || c.scale != first.scale {
                    return None;
                }
                super::exact_value::Value::parse(&c.value).ok()
            })
            .collect();
        let spread = values.and_then(|values| {
            let mut minimum = *values.first()?;
            let mut maximum = minimum;
            for value in values {
                if value.compare(minimum).ok()? == std::cmp::Ordering::Less {
                    minimum = value;
                }
                if value.compare(maximum).ok()? == std::cmp::Ordering::Greater {
                    maximum = value;
                }
            }
            maximum.subtract(minimum).ok().map(|delta| {
                let mut text = delta.text();
                // Preserve the source decimal places used by the previous
                // exact spread display. Padding zeros cannot change its value.
                let places = claims
                    .iter()
                    .filter_map(|c| c.value.split_once('.').map(|(_, fraction)| fraction.len()))
                    .max()
                    .unwrap_or(0);
                if places > 0 && !text.contains('/') {
                    let current = text
                        .split_once('.')
                        .map(|(_, fraction)| fraction.len())
                        .unwrap_or(0);
                    if current < places {
                        if current == 0 && !text.contains('.') {
                            text.push('.');
                        }
                        text.push_str(&"0".repeat(places - current));
                    }
                }
                text
            })
        });
        Disagreement {
            currency_comparison: None,
            id: format!("disagreement:{}", input_fingerprint(&claims)),
            entity_id: first.entity_id.clone(),
            model_id: first.model_id.clone(),
            period: first.period.clone(),
            basis: first.basis,
            currency: first.currency.clone(),
            claim_ids: claims.iter().map(|claim| claim.id.clone()).collect(),
            spread,
            reason: if missing_identity.is_some() {
                "identity_link"
            } else if first.unit != claim.unit {
                "unit"
            } else if first.scale != claim.scale {
                "scale"
            } else if compared.verdict == Verdict::NotChecked {
                "not_comparable"
            } else {
                "value"
            }
            .into(),
            status: DisagreementStatus::Open,
            resolved_claim_id: None,
            decision_reason: None,
            decided_by: None,
            decided_at: None,
            first_seen_at: claims
                .iter()
                .map(|claim| claim.fetched_at)
                .min()
                .expect("non-empty group"),
        }
    });
    Ok(ResolvedFact {
        entity_id: first.entity_id.clone(),
        model_id: first.model_id.clone(),
        period: first.period.clone(),
        basis: first.basis,
        currency: first.currency.clone(),
        value: disagreement.is_none().then(|| first.value.clone()),
        unit: first.unit.clone(),
        scale: first.scale,
        method: if disagreement.is_some() {
            ResolutionMethod::Unresolved
        } else if claims.len() == 1 {
            ResolutionMethod::SingleSource
        } else {
            ResolutionMethod::Agreement
        },
        claims,
        disagreement,
        decided_by: None,
        decided_at: None,
    })
}
type FactKey = (String, String, String, Basis, String);
pub fn input_fingerprint(claims: &[FactClaim]) -> String {
    let mut claims = claims.to_vec();
    claims.sort_by(|a, b| a.id.cmp(&b.id));
    let mut payload = serde_json::to_value(claims).expect("claims serialize");
    // A successful conditional refresh changes fetch time, not source evidence.
    for claim in payload.as_array_mut().expect("claims array") {
        claim
            .as_object_mut()
            .expect("claim object")
            .remove("fetchedAt");
    }
    hex::encode(Sha256::digest(
        serde_json::to_vec(&payload).expect("claims serialize"),
    ))
}

pub fn apply_decision(
    connection: &Connection,
    mut fact: ResolvedFact,
) -> rusqlite::Result<ResolvedFact> {
    let stored:Option<(String,Option<String>,Option<String>,Option<i64>,String)>=connection.query_row("SELECT method,selected_claim_id,decided_by,decided_at,input_fingerprint FROM resolved_facts WHERE entity_id=?1 AND model_id=?2 AND period=?3 AND basis=?4 AND currency=?5",params![fact.entity_id,fact.model_id,fact.period,tag(&fact.basis),fact.currency],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    if let Some((method, selected, actor, when, hash)) = stored {
        if method == "analyst_decision" && hash == input_fingerprint(&fact.claims) {
            if let Some(claim) = fact
                .claims
                .iter()
                .find(|c| Some(&c.id) == selected.as_ref())
            {
                fact.value = Some(claim.value.clone());
                fact.unit = claim.unit.clone();
                fact.scale = claim.scale;
                fact.method = ResolutionMethod::AnalystDecision;
                fact.decided_by = actor;
                fact.decided_at = when.map(timestamp).transpose()?;
                if let Some(disagreement) = &mut fact.disagreement {
                    disagreement.status = DisagreementStatus::Resolved;
                    disagreement.resolved_claim_id = selected;
                    disagreement.decided_by = fact.decided_by.clone();
                    disagreement.decided_at = fact.decided_at;
                    disagreement.decision_reason = connection
                        .query_row(
                            "SELECT decision_reason FROM disagreements WHERE id=?1",
                            [&disagreement.id],
                            |r| r.get(0),
                        )
                        .optional()?
                        .flatten();
                }
            }
        }
    }
    Ok(fact)
}
fn key(claim: &FactClaim) -> FactKey {
    (
        claim.entity_id.clone(),
        claim.model_id.clone(),
        claim.period.clone(),
        claim.basis,
        claim.currency.clone(),
    )
}

pub fn refresh_resolutions(connection: &Connection, as_of: i64) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM resolved_facts WHERE NOT EXISTS (SELECT 1 FROM fact_claims claim WHERE claim.active=1 AND claim.entity_id=resolved_facts.entity_id AND claim.model_id=resolved_facts.model_id AND claim.period=resolved_facts.period AND claim.basis=resolved_facts.basis AND claim.currency=resolved_facts.currency)", [])?;
    let mut groups: BTreeMap<FactKey, Vec<FactClaim>> = BTreeMap::new();
    for claim in claims(connection)? {
        groups.entry(key(&claim)).or_default().push(claim);
    }
    for group in groups.into_values() {
        let hash = input_fingerprint(&group);
        let fact = resolve_group(group).map_err(rusqlite::Error::InvalidParameterName)?;
        let basis = tag(&fact.basis);
        let has_disagreements: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='disagreements')",
            [],
            |r| r.get(0),
        )?;
        if has_disagreements {
            if let Some(disagreement) = &fact.disagreement {
                connection.execute("INSERT INTO disagreements(id,entity_id,model_id,period,basis,currency,claim_ids,spread,reason,status,first_seen_at,input_fingerprint,payload) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'open',?10,?11,?12) ON CONFLICT(id) DO NOTHING",params![disagreement.id,fact.entity_id,fact.model_id,fact.period,basis,fact.currency,serde_json::to_string(&disagreement.claim_ids).map_err(json_error)?,disagreement.spread,disagreement.reason,disagreement.first_seen_at.timestamp(),hash,serde_json::to_string(disagreement).map_err(json_error)?])?;
            }
        }
        let existing: Option<(String,String)> = connection.query_row("SELECT method, input_fingerprint FROM resolved_facts WHERE entity_id=?1 AND model_id=?2 AND period=?3 AND basis=?4 AND currency=?5", params![fact.entity_id, fact.model_id, fact.period, basis, fact.currency], |row| Ok((row.get(0)?,row.get(1)?))).optional()?;
        if existing.is_some_and(|(method, fingerprint)| {
            method == "analyst_decision" && fingerprint == hash
        }) {
            continue;
        }
        let selected = fact.value.as_ref().map(|_| fact.claims[0].id.as_str());
        connection.execute(
            "INSERT INTO resolved_facts(entity_id,model_id,period,basis,currency,value,unit,scale,method,selected_claim_id,decided_by,decided_at,resolved_at,input_fingerprint)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,NULL,NULL,?11,?12)
             ON CONFLICT(entity_id,model_id,period,basis,currency) DO UPDATE SET value=excluded.value,unit=excluded.unit,scale=excluded.scale,
             method=excluded.method,selected_claim_id=excluded.selected_claim_id,decided_by=NULL,decided_at=NULL,resolved_at=excluded.resolved_at,input_fingerprint=excluded.input_fingerprint",
            params![fact.entity_id, fact.model_id, fact.period, basis, fact.currency, fact.value, fact.unit, fact.scale, tag(&fact.method), selected, as_of, hash],
        )?;
    }
    Ok(())
}
