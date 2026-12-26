//! Coverage and freshness are local queries; opening these surfaces never fetches.
use crate::{
    contracts::{Coverage, FreshnessState, SourceRef},
    index::database::Database,
    models::store,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckCoverageState {
    NeverChecked,
    CheckedClean,
    Issues,
    Incomplete,
    Outdated,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CheckCoverageReport {
    pub state: CheckCoverageState,
    pub coverage: Coverage,
    #[ts(type = "string | null")]
    pub checked_at: Option<DateTime<Utc>>,
    pub snapshot_fingerprint: Option<String>,
    pub check_run_id: Option<String>,
    pub reason: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceMatrixRow {
    pub source: SourceRef,
    pub model_id: String,
    pub entity_id: Option<String>,
    pub claim_count: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceFreshness {
    pub source: SourceRef,
    pub state: FreshnessState,
    pub max_age_days: u32,
    pub age_days: Option<i64>,
    pub reason: Option<String>,
    pub missing_credentials: Vec<String>,
}

pub fn check_coverage(database: &Database, scope: &str) -> Result<CheckCoverageReport, String> {
    let latest = crate::checks::engine::latest(database, scope)?;
    let coverage = crate::checks::engine::coverage(
        latest
            .as_ref()
            .map(|r| r.outcome.results.as_slice())
            .unwrap_or(&[]),
    );
    let mut reason = None;
    if let Some(checked) = &latest {
        let (manifest, saved): (String, String) = database
            .with_connection(|c| {
                c.query_row(
                    "SELECT suite_payload,snapshot FROM check_runs WHERE id=?1",
                    [&checked.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .map_err(|e| e.to_string())?;
        let manifest: crate::checks::suite::CheckSuite =
            serde_json::from_str(&manifest).map_err(|e| e.to_string())?;
        let saved: crate::checks::snapshot::CheckSnapshot =
            serde_json::from_str(&saved).map_err(|e| e.to_string())?;
        let current = crate::checks::snapshot::load(database, &manifest.scope, saved.as_of)?;
        if current != saved {
            reason = Some("Evidence or source availability changed after these checks. Run the suite again; counts below describe the saved snapshot.".into());
        } else if Utc::now().signed_duration_since(checked.as_of).num_hours() >= 24 {
            reason = Some("These checks are more than a day old. Run again to reassess freshness; counts below describe the saved snapshot.".into());
        }
    }
    let state = if latest.is_none() || coverage.total == 0 {
        CheckCoverageState::NeverChecked
    } else if reason.is_some() {
        CheckCoverageState::Outdated
    } else if coverage.contradicted > 0 {
        CheckCoverageState::Issues
    } else if coverage.not_checked > 0 || coverage.unsupported > 0 {
        CheckCoverageState::Incomplete
    } else {
        CheckCoverageState::CheckedClean
    };
    Ok(CheckCoverageReport {
        state,
        coverage,
        checked_at: latest.as_ref().map(|r| r.as_of),
        check_run_id: latest.as_ref().map(|r| r.id.clone()),
        snapshot_fingerprint: latest.map(|r| r.snapshot_fingerprint),
        reason,
    })
}
pub fn source_matrix(
    database: &Database,
    entity: Option<&str>,
) -> Result<Vec<SourceMatrixRow>, String> {
    database
        .with_connection(|connection| {
            let mut rows = Vec::new();
            let claims = store::claims(connection)?;
            for source in super::registry::SOURCES {
                for model in source.models {
                    let claims: Vec<_> = claims
                        .iter()
                        .filter(|c| {
                            c.source_id == source.id
                                && c.model_id == *model
                                && entity.is_none_or(|e| c.entity_id == e)
                        })
                        .collect();
                    rows.push(SourceMatrixRow {
                        source: SourceRef {
                            id: source.id.into(),
                            display_name: source.display_name.into(),
                            authority: source.authority,
                            record_as_of: claims.iter().map(|c| c.record_as_of).max(),
                        },
                        model_id: (*model).into(),
                        entity_id: entity.map(str::to_owned),
                        claim_count: claims.len() as u32,
                    });
                }
            }
            Ok(rows)
        })
        .map_err(|e| e.to_string())
}
pub fn available_credentials() -> std::collections::BTreeSet<String> {
    let mut available = std::collections::BTreeSet::new();
    for (name, key) in [
        ("etimad_endpoint", crate::setting_name!("ETIMAD_CSV_URL")),
        ("etimad_columns", crate::setting_name!("ETIMAD_COLUMNS")),
        ("opensanctions_api_key", crate::setting_name!("OPENSANCTIONS_API_KEY")),
    ] {
        if std::env::var(key).is_ok_and(|v| !v.trim().is_empty()) {
            available.insert(name.into());
        }
    }
    if std::env::var(crate::setting_name!("OPENSANCTIONS_LICENSE")).as_deref() == Ok("commercial") {
        available.insert("opensanctions_license".into());
    }
    available
}
pub fn freshness_map(
    database: &Database,
    as_of: DateTime<Utc>,
) -> Result<Vec<SourceFreshness>, String> {
    let snapshot = crate::checks::snapshot::load(
        database,
        &crate::checks::Scope {
            portfolio: "core".into(),
            periods: 40,
        },
        as_of,
    )?;
    let available = available_credentials();
    Ok(super::registry::SOURCES
        .iter()
        .map(|source| {
            let status = snapshot.sources.iter().find(|s| s.id == source.id);
            let record_as_of = status.and_then(|s| s.as_of);
            let missing: Vec<String> = source
                .credentials
                .iter()
                .filter(|key| !available.contains(**key))
                .map(|s| (*s).into())
                .collect();
            let reason = status.and_then(|s| s.error.clone()).or_else(|| {
                (!missing.is_empty())
                    .then(|| format!("Missing configuration: {}", missing.join(", ")))
            });
            let age_days = record_as_of.map(|time| (as_of - time).num_days());
            let state = if reason
                .as_ref()
                .is_some_and(|r| r.to_lowercase().contains("shape"))
            {
                FreshnessState::ShapeDrift
            } else if reason.is_some() {
                FreshnessState::Unavailable
            } else if record_as_of.is_none() {
                FreshnessState::NeverFetched
            } else if age_days.is_some_and(|age| age < 0 || age > source.max_age_days as i64) {
                FreshnessState::Stale
            } else {
                FreshnessState::Fresh
            };
            SourceFreshness {
                source: SourceRef {
                    id: source.id.into(),
                    display_name: source.display_name.into(),
                    authority: source.authority,
                    record_as_of,
                },
                state,
                max_age_days: source.max_age_days,
                age_days,
                reason,
                missing_credentials: missing,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_data_and_clean_checks_are_different_states() {
        let database = Database::open_in_memory().unwrap();
        let coverage = check_coverage(&database, "core").unwrap();
        assert!(matches!(coverage.state, CheckCoverageState::NeverChecked));
        let suite = crate::checks::suite::builtin(
            "onboarding",
            crate::checks::Scope {
                portfolio: "core".into(),
                periods: 4,
            },
        )
        .unwrap();
        crate::checks::engine::execute(&database, &suite, Utc::now(), None).unwrap();
        let coverage = check_coverage(&database, "core").unwrap();
        assert!(matches!(coverage.state, CheckCoverageState::Incomplete));
        assert!(coverage.coverage.not_checked > 0);
        assert_eq!(coverage.coverage.confirmed, 0);
        database.with_connection(|c| c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('later','company','Later',1)", []).map(|_| ())).unwrap();
        let changed = check_coverage(&database, "core").unwrap();
        assert!(matches!(changed.state, CheckCoverageState::Outdated));
        assert!(changed.reason.unwrap().contains("changed"));
    }
}
