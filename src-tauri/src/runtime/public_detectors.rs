use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
};

use chrono::{TimeZone, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    contracts::{BBox, Citation, EvidenceCard, EvidenceKind, SourceKind},
    index::database::Database,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterCandidate {
    pub entry_key: String,
    pub name: String,
    pub score: f32,
    pub category: Option<String>,
    pub licence_no: Option<String>,
    pub snapshot_sha256: String,
    pub retrieved_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegisterCheckState {
    Found,
    NotFound,
    BlindSpot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterCheck {
    pub state: RegisterCheckState,
    pub registry_id: String,
    pub queried_name: String,
    pub candidate: Option<RegisterCandidate>,
    pub review_text: String,
    pub blind_spot: String,
    pub evidence: Option<EvidenceCard>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketComparison {
    pub left_percent: String,
    pub right_percent: String,
    pub gap_percentage_points: String,
    pub flagged: bool,
    pub formula: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EnforcementMatch {
    pub queried_name: String,
    pub matched_name: String,
    pub score: f32,
    pub review_text: String,
    pub evidence: EvidenceCard,
}

/// Finds names in indexed CRSD/ACRSD material. A result is deliberately a
/// review lead, never an identity or wrongdoing assertion (public-data rule 30).
pub fn enforcement_history(
    database: &Database,
    names: &[String],
) -> Result<Vec<EnforcementMatch>, String> {
    let passages = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT passage.id,passage.document_id,meta.doc_type,meta.issuer,meta.language,meta.version_date,
                        passage.text,passage.page,passage.bbox,passage.anchor_label,passage.snapshot_sha256
                 FROM library_passages passage
                 JOIN library_meta meta ON meta.document_id=passage.document_id
                 WHERE lower(meta.doc_type) IN ('enforcement_decision','crsd_decision','crsd_announcement')
                    OR lower(meta.issuer) LIKE '%securities disputes%'
                    OR lower(meta.issuer) LIKE '%crsd%'
                    OR meta.issuer LIKE '%منازعات الأوراق المالية%'
                 ORDER BY passage.document_id,passage.ordinal",
            )?;
            statement
                .query_map([], |row| {
                    let bbox = row
                        .get::<_, Option<String>>(8)?
                        .and_then(|value| serde_json::from_str(&value).ok());
                    let document_id: String = row.get(1)?;
                    Ok(crate::library::LibraryPassage {
                        id: row.get(0)?,
                        title: document_id.clone(),
                        document_id,
                        doc_type: row.get(2)?,
                        issuer: row.get(3)?,
                        language: row.get(4)?,
                        version_date: row.get(5)?,
                        text: row.get(6)?,
                        page: row.get::<_, i64>(7)? as u32,
                        bbox,
                        anchor: row.get(9)?,
                        snapshot_sha256: row.get(10)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())?;
    let mut matches = Vec::new();
    for name in names
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
    {
        let normalized = normalize_entity_name(name);
        let tokens = normalized.split_whitespace().collect::<BTreeSet<_>>();
        if normalized.chars().count() < 3 || tokens.is_empty() {
            continue;
        }
        for passage in &passages {
            let normalized_text = normalize_entity_name(&passage.text);
            let text_tokens = normalized_text.split_whitespace().collect::<BTreeSet<_>>();
            let matched = tokens.intersection(&text_tokens).count();
            let score = matched as f32 / tokens.len() as f32;
            if !normalized_text.contains(&normalized)
                && !(score >= 0.85 && (matched >= 2 || tokens.len() == 1))
            {
                continue;
            }
            matches.push(EnforcementMatch {
                queried_name: name.into(),
                matched_name: name.into(),
                score,
                review_text: format!(
                    "Name text similar to {name:?} appears in an indexed CRSD/ACRSD publication. Review the cited page; this is not identification and does not establish misconduct."
                ),
                evidence: crate::library::search::evidence_card(passage),
            });
        }
    }
    matches.sort_by(|left, right| {
        left.queried_name
            .cmp(&right.queried_name)
            .then_with(|| right.score.total_cmp(&left.score))
            .then_with(|| left.evidence.id.cmp(&right.evidence.id))
    });
    matches.dedup_by(|left, right| {
        left.queried_name == right.queried_name && left.evidence.id == right.evidence.id
    });
    Ok(matches)
}

pub fn normalize_entity_name(value: &str) -> String {
    let normalized = crate::concepts::lexicon::normalize(value);
    let suffixes = [
        "company",
        "co",
        "ltd",
        "llc",
        "plc",
        "inc",
        "corp",
        "corporation",
        "limited",
        "certified",
        "public",
        "accountants",
        "accountant",
        "cpa",
        "cpas",
        "professional",
        "services",
        "شركة",
        "شركه",
        "مساهمة",
        "مساهمه",
        "محاسبون",
        "محاسب",
        "مراجعون",
        "قانونيون",
        "المحاسبة",
        "المحاسبه",
        "للمحاسبة",
        "للمحاسبه",
        "المراجعة",
        "المراجعه",
        "للمراجعة",
        "للمراجعه",
        "المحدودة",
        "المحدوده",
    ];
    normalized
        .split_whitespace()
        .map(|token| token.trim_matches(|character: char| !character.is_alphanumeric()))
        .map(|token| {
            token
                .strip_prefix('و')
                .filter(|without_conjunction| suffixes.contains(without_conjunction))
                .unwrap_or(token)
        })
        .filter(|token| !token.is_empty() && !suffixes.contains(token))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn name_similarity(left: &str, right: &str) -> f32 {
    let left = normalize_entity_name(left);
    let right = normalize_entity_name(right);
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    if left == right {
        return 1.0;
    }
    let left_tokens = left.split_whitespace().collect::<BTreeSet<_>>();
    let right_tokens = right.split_whitespace().collect::<BTreeSet<_>>();
    let intersection = left_tokens.intersection(&right_tokens).count() as f32;
    let union = left_tokens.union(&right_tokens).count() as f32;
    if union == 0.0 {
        0.0
    } else {
        intersection / union
    }
}

pub fn register_lookup(
    database: &Database,
    registry_id: &str,
    name: &str,
    threshold: f32,
) -> Result<RegisterCheck, String> {
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT entry_key,COALESCE(name_en,name_ar),category,licence_no,snapshot_sha256,retrieved_at
             FROM registry_entries
             WHERE registry_id=?1 AND retrieved_at=(SELECT MAX(retrieved_at) FROM registry_entries WHERE registry_id=?1)
             ORDER BY entry_key"
        )?;
        statement.query_map([registry_id], |row| Ok(RegisterCandidate { entry_key: row.get(0)?, name: row.get(1)?, score: 0.0, category: row.get(2)?, licence_no: row.get(3)?, snapshot_sha256: row.get(4)?, retrieved_at: row.get(5)? }))?.collect::<Result<Vec<_>,_>>()
    }).map_err(|error| error.to_string())?;
    if rows.is_empty() {
        return Ok(RegisterCheck {
            state: RegisterCheckState::BlindSpot,
            registry_id: registry_id.into(),
            queried_name: name.into(),
            candidate: None,
            review_text: format!(
                "{registry_id} is not available. Refresh or import the register before reviewing {name}."
            ),
            blind_spot: "No register snapshot is available; no conclusion was drawn.".into(),
            evidence: None,
        });
    }
    let mut candidates = rows
        .into_iter()
        .map(|mut candidate| {
            candidate.score = name_similarity(name, &candidate.name);
            candidate
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| left.entry_key.cmp(&right.entry_key))
    });
    let best = candidates.into_iter().next();
    let retrieved_at = best
        .as_ref()
        .map(|candidate| candidate.retrieved_at)
        .unwrap_or_default();
    let date = Utc
        .timestamp_opt(retrieved_at, 0)
        .single()
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "an unknown date".into());
    let blind_spot =
        "The register shows current entries, not status on the date of interest.".to_owned();
    if best
        .as_ref()
        .is_some_and(|candidate| candidate.score >= threshold)
    {
        let candidate = best.expect("checked above");
        let evidence = register_evidence(registry_id, &candidate);
        Ok(RegisterCheck {
            state: RegisterCheckState::Found,
            registry_id: registry_id.into(),
            queried_name: name.into(),
            review_text: format!(
                "{} is listed on {registry_id} as retrieved on {date}. Review the cited snapshot; this is not a legal-status verdict.",
                candidate.name
            ),
            candidate: Some(candidate),
            blind_spot,
            evidence: Some(evidence),
        })
    } else {
        Ok(RegisterCheck {
            state: RegisterCheckState::NotFound,
            registry_id: registry_id.into(),
            queried_name: name.into(),
            review_text: format!(
                "{name} was not found on {registry_id} as retrieved on {date}. Review needed."
            ),
            candidate: best,
            blind_spot,
            evidence: None,
        })
    }
}

pub fn auditor_registration_check(
    database: &Database,
    auditor: &str,
) -> Result<RegisterCheck, String> {
    register_lookup(database, "cma_registered_accounting_firms", auditor, 0.85)
}

pub fn counterparty_licence_check(
    database: &Database,
    category: &str,
    counterparty: &str,
) -> Result<RegisterCheck, String> {
    let registry = match category {
        "bank" => "sama_licensed_banks",
        "payment" => "sama_licensed_payment_providers",
        _ => "sama_licensed_finance_companies",
    };
    register_lookup(database, registry, counterparty, 0.85)
}

pub fn implied_rate_vs_market(
    finance_cost: &str,
    borrowing_previous: &str,
    borrowing_current: &str,
    saibor: &str,
    threshold_pp: &str,
) -> Result<MarketComparison, String> {
    let finance_cost = decimal(finance_cost)?.abs();
    let average_borrowing =
        (decimal(borrowing_previous)? + decimal(borrowing_current)?) / Decimal::from(2);
    if average_borrowing.is_zero() {
        return Err("average borrowings are zero".into());
    }
    let implied = finance_cost / average_borrowing * Decimal::ONE_HUNDRED;
    comparison(
        implied,
        decimal(saibor)?,
        decimal(threshold_pp)?,
        "finance costs / average borrowings × 100",
    )
}

pub fn growth_vs_sector(
    company_growth: &str,
    sector_growth: &str,
    threshold_pp: &str,
) -> Result<MarketComparison, String> {
    comparison(
        decimal(company_growth)?,
        decimal(sector_growth)?,
        decimal(threshold_pp)?,
        "company revenue growth − sector proxy growth",
    )
}

fn comparison(
    left: Decimal,
    right: Decimal,
    threshold: Decimal,
    formula: &str,
) -> Result<MarketComparison, String> {
    let gap = left - right;
    let display = |value: Decimal| {
        value
            .round_dp_with_strategy(2, RoundingStrategy::MidpointNearestEven)
            .to_string()
    };
    Ok(MarketComparison {
        left_percent: display(left),
        right_percent: display(right),
        gap_percentage_points: display(gap),
        flagged: gap.abs() >= threshold.abs(),
        formula: formula.into(),
    })
}

fn decimal(value: &str) -> Result<Decimal, String> {
    Decimal::from_str(value).map_err(|error| error.to_string())
}

fn register_evidence(registry_id: &str, candidate: &RegisterCandidate) -> EvidenceCard {
    let as_of = Utc
        .timestamp_opt(candidate.retrieved_at, 0)
        .single()
        .unwrap_or_else(Utc::now);
    let mut values = BTreeMap::new();
    values.insert("matchScore".into(), format!("{:.2}", candidate.score));
    if let Some(licence) = &candidate.licence_no {
        values.insert("licenceNo".into(), licence.clone());
    }
    EvidenceCard {
        id: format!("register:{registry_id}:{}", candidate.entry_key),
        kind: EvidenceKind::RegisterEntry,
        label: candidate.name.clone(),
        summary: format!(
            "Listed on {registry_id} as retrieved {}",
            as_of.format("%Y-%m-%d")
        ),
        values,
        series_key: None,
        citation: Some(Citation {
            document_id: registry_id.into(),
            backend_record_id: candidate.snapshot_sha256.clone(),
            page: 0,
            bbox: BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 0.0,
                y2: 0.0,
            },
            record_as_of: as_of,
        }),
        source_kind: SourceKind::PublicDataset,
        as_of,
        confidence: candidate.score,
        used_by: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legal_and_professional_suffixes_do_not_break_matches() {
        assert_eq!(
            normalize_entity_name("Example & Co. Certified Public Accountants"),
            "example"
        );
        assert_eq!(
            name_similarity("شركة المثال للمحاسبة", "المثال محاسبون ومراجعون قانونيون"),
            1.0
        );
    }
    #[test]
    fn screens_use_decimal_thresholds() {
        let rate = implied_rate_vs_market("5", "100", "100", "7", "1.00").unwrap();
        assert_eq!(rate.gap_percentage_points, "-2.00");
        assert!(rate.flagged);
        let growth = growth_vs_sector("30", "4", "25").unwrap();
        assert!(growth.flagged);
    }
    #[test]
    fn register_checks_return_evidence_or_review_without_a_verdict() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection|connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('r','saudi_registers','user-import://cma',NULL,'text/html',2,x'7B7D',1,'user_import')",[])).unwrap();
        let entries=crate::opendata::connectors::saudi::register_html::parse_table(br#"<table><tr><td>Example &amp; Co. Certified Public Accountants</td><td>CPA-1234</td></tr></table>"#).unwrap();
        crate::opendata::connectors::saudi::register_html::persist(
            &database,
            "cma_registered_accounting_firms",
            "r",
            &entries,
        )
        .unwrap();
        let found = auditor_registration_check(&database, "Example CPAs").unwrap();
        assert_eq!(found.state, RegisterCheckState::Found);
        assert!(found.evidence.and_then(|card| card.citation).is_some());
        let absent = auditor_registration_check(&database, "Different Audit Firm").unwrap();
        assert_eq!(absent.state, RegisterCheckState::NotFound);
        assert!(absent.review_text.contains("Review needed"));
        assert!(database.with_connection(|connection|connection.execute("DELETE FROM registry_entries",[])).is_err());
    }

    #[test]
    fn enforcement_name_matches_are_review_leads_with_page_citations() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| {
            connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('crsd-h','saudi_documents','https://crsd.gov.sa/decision.pdf',200,'application/pdf',1,x'25',1,'network')", [])?;
            connection.execute("INSERT INTO library_meta(document_id,pack_id,doc_type,issuer,period,language,url,sha256,version_date) VALUES('crsd-2273','crsd','enforcement_decision','Committee for Resolution of Securities Disputes','1447','en','https://crsd.gov.sa/decision.pdf','crsd-h','2026-01-01')", [])?;
            connection.execute("INSERT INTO library_passages(document_id,ordinal,text,page,anchor_kind,anchor_label,snapshot_sha256) VALUES('crsd-2273',0,'The final decision names Faisal Al Noor in the published proceedings.',7,'page','Decision 2273','crsd-h')", [])?;
            Ok(())
        }).unwrap();
        let matches = enforcement_history(&database, &["Faisal Al Noor".into()]).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].evidence.citation.as_ref().unwrap().page, 7);
        assert!(matches[0].review_text.contains("not identification"));
    }
}
