//! A sweep knows portfolio IDs. A connector receives only its public identifier.
//! Names and aliases are never fallback requests for invalid workbook cells.
use super::run_integrity::SyncOutput;
use crate::{Database, contracts::BlindSpot, models::reference_links::ReferenceLink};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Targets = BTreeMap<(&'static str, String), BTreeSet<String>>;

pub(crate) fn identifier(source: &str, input: &str) -> Option<String> {
    let text = input.trim().to_ascii_uppercase();
    match source {
        "sec_edgar" => {
            let digits = text.strip_prefix("SEC:").unwrap_or(&text);
            let digits = digits.strip_prefix("CIK").unwrap_or(digits);
            if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|c| c.is_ascii_digit())
            {
                return None;
            }
            let n: u64 = digits.parse().ok()?;
            (n > 0).then(|| format!("{n:010}"))
        }
        "gleif" => {
            let lei = text.strip_prefix("LEI:").unwrap_or(&text);
            crate::sources::connectors::gleif::valid_lei(lei).then(|| lei.into())
        }
        _ => None,
    }
}

/// Snapshot the exact identity decisions in force when this identifier was
/// looked up. Later edits to a holding must not rewrite a saved sweep.
pub(super) fn describe_result(
    receipt: &mut serde_json::Value,
    source: &str,
    identifier_used: Option<&str>,
    companies: &BTreeSet<String>,
    links: &[ReferenceLink],
) -> Vec<String> {
    receipt["affectedEntities"] = serde_json::json!(companies);
    let Some(code) = identifier_used.and_then(|v| identifier(source, v)) else {
        return vec![];
    };
    if companies.is_empty() {
        return vec![];
    }
    let unlinked = companies
        .iter()
        .filter(|company| {
            !links.iter().any(|l| {
                &l.entity_id == *company
                    && l.source_id == source
                    && identifier(source, &l.public_id).as_ref() == Some(&code)
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    receipt["publicIdentifier"] = serde_json::json!(code);
    receipt["unlinkedEntities"] = serde_json::json!(unlinked);
    unlinked
}

pub(super) fn gap(
    output: &mut SyncOutput,
    source: &str,
    reason: impl Into<String>,
    companies: impl IntoIterator<Item = String>,
) {
    let detector = format!("sync/{source}");
    let reason = reason.into();
    if let Some(spot) = output
        .blind_spots
        .iter_mut()
        .find(|spot| spot.detector == detector && spot.reason == reason)
    {
        spot.affected_entities.extend(companies);
        spot.affected_entities.sort();
        spot.affected_entities.dedup();
    } else {
        output.blind_spots.push(BlindSpot {
            detector,
            reason,
            affected_entities: companies.into_iter().collect(),
        });
    }
}

pub(super) fn plan(
    db: &Database,
    only: Option<&str>,
    links: &[ReferenceLink],
    targets: &mut Targets,
    output: &mut SyncOutput,
) -> Result<(), String> {
    let holdings = db
        .with_connection(|db| {
            let mut stmt = db.prepare(
                "SELECT id,cast(json_extract(external_ids,'$.cik') AS TEXT),
              cast(json_extract(external_ids,'$.lei') AS TEXT)
             FROM entities WHERE kind='company' AND in_portfolio=1 AND (?1 IS NULL OR id=?1) ORDER BY id",
            )?;
            stmt.query_map([only], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| e.to_string())?;
    for (id, cik, lei) in holdings {
        for (source, cell) in [("sec_edgar", cik), ("gleif", lei)] {
            // A reviewed identity supersedes any less reliable imported hint.
            let reviewed = links
                .iter()
                .filter(|link| link.entity_id == id && link.source_id == source)
                .filter_map(|link| identifier(source, &link.public_id))
                .collect::<BTreeSet<_>>();
            if !reviewed.is_empty() {
                for value in reviewed {
                    targets
                        .entry((source, value))
                        .or_default()
                        .insert(id.clone());
                }
                continue;
            }
            let Some(cell) = cell.filter(|v| !v.trim().is_empty()) else {
                continue;
            };
            if let Some(value) = identifier(source, &cell) {
                targets
                    .entry((source, value))
                    .or_default()
                    .insert(id.clone());
            } else {
                let field = if source == "gleif" { "LEI" } else { "CIK" };
                gap(
                    output,
                    source,
                    format!("Check the {field} before refreshing this company."),
                    [id.clone()],
                );
            }
        }
    }
    targets.entry(("ofac", String::new())).or_default();
    targets.entry(("un_sanctions", String::new())).or_default();
    Ok(())
}

pub(super) fn gaps_after_refresh(
    database: &Database,
    only: Option<&str>,
    output: &mut SyncOutput,
) -> Result<(), String> {
    // Count active financial evidence after link refresh. Registry names and
    // ownership records do not provide machine-readable financial statements.
    let missing=database.with_connection(|db|{
        let mut q=db.prepare(
            "SELECT id FROM entities e WHERE kind='company' AND in_portfolio=1 AND (?1 IS NULL OR id=?1)
             AND NOT EXISTS(SELECT 1 FROM facts f JOIN documents d ON d.id=f.source_document_id
                 WHERE f.company_id=e.id AND d.stale=0)
             AND NOT EXISTS(SELECT 1 FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
                 WHERE f.entity_id=e.id AND f.active=1 AND d.stale=0
                 AND f.model_id NOT LIKE 'entity.%' AND f.model_id NOT LIKE 'sanctions.%'
                 AND f.model_id NOT LIKE 'fx.%') ORDER BY id"
        )?;
        q.query_map([only],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()
    }).map_err(|e|e.to_string())?;
    if !missing.is_empty() {
        gap(
            output,
            "filings",
            "No machine-readable filing. Link a public record or import a filing.",
            missing,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipt_marks_only_the_public_code_used_for_this_lookup() {
        let companies = BTreeSet::from(["private-local-id".to_string()]);
        let mut result = serde_json::json!({});
        let missing = describe_result(&mut result, "sec_edgar", Some("SEC:123"), &companies, &[]);
        assert_eq!(missing, vec!["private-local-id"]);
        assert_eq!(result["publicIdentifier"], "0000000123");
        assert_eq!(result["unlinkedEntities"], result["affectedEntities"]);
        let mut result = serde_json::json!({});
        describe_result(&mut result, "gleif", Some("invalid input"), &companies, &[]);
        assert!(result.get("publicIdentifier").is_none());
    }

    #[test]
    fn never_treat_workbook_text_as_a_ticker_or_a_company_name_query() {
        assert_eq!(
            identifier("sec_edgar", " CIK32 ").as_deref(),
            Some("0000000032")
        );
        assert_eq!(
            identifier("sec_edgar", "SEC:0000000032").as_deref(),
            Some("0000000032")
        );
        assert_eq!(
            identifier("gleif", "lei:hwupkr0mpou8fgxbt394").as_deref(),
            Some("HWUPKR0MPOU8FGXBT394")
        );
        for text in [
            "PrivateCompany",
            "SEC:12345678901",
            "ABC",
            "0000",
            "12/45",
            "",
        ] {
            assert!(identifier("gleif", text).is_none());
            assert!(identifier("sec_edgar", text).is_none());
        }
    }
}
