use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Scope {
    pub portfolio: String,
    pub periods: u8,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SuiteCheck {
    pub id: String,
    pub params: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OnUnmetRequirement {
    BlindSpot,
    Fail,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CheckSuite {
    pub suite_version: u32,
    pub id: String,
    pub title: String,
    pub scope: Scope,
    pub checks: Vec<SuiteCheck>,
    pub on_unmet_requirement: OnUnmetRequirement,
}
#[derive(Debug, Clone)]
pub struct ValidatedSuite(CheckSuite);
impl ValidatedSuite {
    pub fn manifest(&self) -> &CheckSuite {
        &self.0
    }
}

/// Resolve a terminal suite once. A saved suite's period window is part of its
/// contract; only the explicitly requested portfolio replaces its stored scope.
pub fn requested(
    database: &crate::index::database::Database,
    portfolio: &str,
    id: Option<&str>,
) -> Result<ValidatedSuite, String> {
    let id = id.unwrap_or("quarterly_close");
    if ["quarterly_close", "onboarding", "pre_report"].contains(&id) {
        return builtin(
            id,
            Scope {
                portfolio: portfolio.into(),
                periods: 40,
            },
        );
    }
    let payload: String = database
        .with_connection(|c| {
            c.query_row("SELECT payload FROM check_suites WHERE id=?1", [id], |r| {
                r.get(0)
            })
        })
        .map_err(|e| e.to_string())?;
    let mut manifest: CheckSuite = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
    manifest.scope.portfolio = portfolio.into();
    validate(manifest)
}

pub fn validate(suite: CheckSuite) -> Result<ValidatedSuite, String> {
    if suite.suite_version != 1 {
        return Err("suiteVersion must be 1".into());
    }
    if suite.checks.len() > 64 {
        return Err("a suite may contain at most 64 checks".into());
    }
    if suite.id.is_empty()
        || suite.id.len() > 80
        || !suite
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("invalid suite id".into());
    }
    if suite.title.trim().is_empty()
        || suite.title.len() > 200
        || suite.scope.portfolio.trim().is_empty()
        || suite.scope.portfolio.len() > 160
        || (suite.scope.periods == 0 || suite.scope.periods > 40)
    {
        return Err("suite title, scope, or period bounds are invalid".into());
    }
    for entry in &suite.checks {
        let check =
            super::registry::get(&entry.id).ok_or_else(|| format!("unknown check {}", entry.id))?;
        for (key, value) in &entry.params {
            if !check.parameters.contains(&key.as_str()) {
                return Err(format!("unknown parameter {key} for {}", entry.id));
            }
            match key.as_str() {
                "tolerance" => {
                    if value
                        .parse::<Decimal>()
                        .ok()
                        .filter(|v| *v >= Decimal::ZERO)
                        .is_none()
                        || crate::models::exact_value::Value::parse(value).is_err()
                    {
                        return Err("tolerance must be a nonnegative Decimal literal".into());
                    }
                }
                "maxGapDays" | "maxAgeDays" => {
                    if value
                        .parse::<u32>()
                        .ok()
                        .filter(|v| *v > 0 && *v <= 36500)
                        .is_none()
                    {
                        return Err(format!("{key} must be an integer from 1 to 36500"));
                    }
                }
                "minimumSources" => {
                    if value
                        .parse::<u32>()
                        .ok()
                        .filter(|v| *v >= 2 && *v <= 32)
                        .is_none()
                    {
                        return Err("minimumSources must be an integer from 2 to 32".into());
                    }
                }
                "model_id" => {
                    if crate::models::registry::lookup(value).is_none() {
                        return Err(format!("unknown canonical model {value}"));
                    }
                }
                "documentScope" => {
                    if value != "thread" && value != "all" {
                        return Err("documentScope must be thread or all".into());
                    }
                }
                _ => return Err("unsupported parameter".into()),
            }
        }
        if entry.id == "model_cross_source" && !entry.params.contains_key("model_id") {
            return Err("model_cross_source requires model_id".into());
        }
    }
    Ok(ValidatedSuite(suite))
}

pub fn builtin(id: &str, scope: Scope) -> Result<ValidatedSuite, String> {
    let checks: &[(&str, &[(&str, &str)])] = match id {
        "quarterly_close" => &[
            ("statement_footing", &[("tolerance", "0")]),
            ("cross_foot", &[("tolerance", "0")]),
            ("period_continuity", &[("maxGapDays", "120")]),
            ("unit_scale_coherence", &[]),
            ("currency_normalization", &[]),
            (
                "model_cross_source",
                &[
                    ("model_id", "income_statement.revenue"),
                    ("minimumSources", "2"),
                ],
            ),
            ("filing_freshness", &[("maxAgeDays", "95")]),
            ("document_claims", &[("documentScope", "thread")]),
        ],
        "onboarding" => &[
            ("referential_integrity", &[]),
            ("adapter_shape_stable", &[]),
            ("coverage_completeness", &[]),
            ("source_staleness", &[]),
        ],
        "pre_report" => &[
            ("statement_footing", &[("tolerance", "0")]),
            ("cross_foot", &[("tolerance", "0")]),
            ("unit_scale_coherence", &[]),
            ("currency_normalization", &[]),
            (
                "model_cross_source",
                &[
                    ("model_id", "income_statement.revenue"),
                    ("minimumSources", "2"),
                ],
            ),
            ("adapter_shape_stable", &[]),
            ("source_staleness", &[]),
            ("coverage_completeness", &[]),
            ("document_claims", &[("documentScope", "thread")]),
        ],
        _ => return Err(format!("unknown built-in suite {id}")),
    };
    validate(CheckSuite {
        suite_version: 1,
        id: id.into(),
        title: id.replace('_', " "),
        scope,
        checks: checks
            .iter()
            .map(|(id, params)| SuiteCheck {
                id: (*id).into(),
                params: params
                    .iter()
                    .map(|(k, v)| ((*k).into(), (*v).into()))
                    .collect(),
            })
            .collect(),
        on_unmet_requirement: OnUnmetRequirement::BlindSpot,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tolerance_is_never_rounded_from_an_inexact_literal() {
        let base = builtin(
            "quarterly_close",
            Scope {
                portfolio: "core".into(),
                periods: 4,
            },
        )
        .unwrap()
        .0;
        for invalid in ["0.00000000000000000000000000001", "1_000", "1e3", "1,00"] {
            let mut suite = base.clone();
            suite.checks = vec![SuiteCheck {
                id: "cross_foot".into(),
                params: BTreeMap::from([("tolerance".into(), invalid.into())]),
            }];
            assert!(validate(suite).is_err(), "{invalid}");
        }
    }
    #[test]
    fn closed_manifest_rejects_expressions_unknowns_and_skip() {
        let base = builtin(
            "onboarding",
            Scope {
                portfolio: "core".into(),
                periods: 4,
            },
        )
        .unwrap()
        .0;
        let mut v = base.clone();
        v.suite_version = 2;
        assert!(validate(v).is_err());
        let mut v = base.clone();
        v.checks[0].id = "eval".into();
        assert!(validate(v).is_err());
        let mut v = base.clone();
        v.checks = vec![v.checks[0].clone(); 65];
        assert!(validate(v).is_err());
        let mut v = base.clone();
        v.checks[0].params.insert("sql".into(), "SELECT 1".into());
        assert!(validate(v).is_err());
        let mut v = serde_json::to_value(base).unwrap();
        v["onUnmetRequirement"] = "skip".into();
        assert!(serde_json::from_value::<CheckSuite>(v).is_err());
        let mut v = builtin(
            "quarterly_close",
            Scope {
                portfolio: "core".into(),
                periods: 4,
            },
        )
        .unwrap()
        .0;
        v.checks[0].params.insert("tolerance".into(), "1+1".into());
        assert!(validate(v).is_err());
    }
}
