use chrono::{Datelike, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{concepts, index::database::Database};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReadinessState {
    Ready,
    Partial,
    Stale,
    Missing,
}

impl ReadinessState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Partial => "partial",
            Self::Stale => "stale",
            Self::Missing => "missing",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConceptReadiness {
    pub concept_id: String,
    pub facet_key: String,
    pub state: ReadinessState,
    pub best_series_id: Option<String>,
    pub last_period: Option<String>,
    pub n_periods: u32,
    pub epoch: i64,
}

pub fn recompute(database: &Database) -> Result<(), String> {
    let epoch = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            for concept in concepts::catalogue() {
                let mut best = None::<(String, String, i64, String)>;
                for series_id in &concept.series {
                    let candidate = if series_id.starts_with("derived:") {
                        transaction
                            .query_row(
                                "SELECT MAX(period),COUNT(DISTINCT period),'D' FROM pack_derived WHERE series_id=?1 GROUP BY series_id",
                                [series_id],
                                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)),
                            )
                            .optional()?
                    } else {
                        transaction
                            .query_row(
                                "SELECT MAX(current.period),COUNT(DISTINCT current.period),series.freq FROM pack_current current JOIN pack_series series ON series.series_id=current.series_id WHERE current.series_id=?1 GROUP BY series.freq",
                                [series_id],
                                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)),
                            )
                            .optional()?
                    };
                    if let Some((last_period, count, freq)) = candidate {
                        best = Some((series_id.clone(), last_period, count, freq));
                        break;
                    }
                }
                let (state, best_series_id, last_period, n_periods) = match best {
                    None => (ReadinessState::Missing, None, None, 0),
                    Some((series_id, last_period, count, freq)) => {
                        let state = if stale(&last_period, &freq) {
                            ReadinessState::Stale
                        } else if count < i64::from(concept.min_periods) {
                            ReadinessState::Partial
                        } else {
                            ReadinessState::Ready
                        };
                        (state, Some(series_id), Some(last_period), count)
                    }
                };
                transaction.execute(
                    "INSERT INTO pack_readiness(concept_id,facet_key,state,best_series_id,last_period,n_periods,epoch)
                     VALUES(?1,'default',?2,?3,?4,?5,?6)
                     ON CONFLICT(concept_id,facet_key) DO UPDATE SET state=excluded.state,best_series_id=excluded.best_series_id,
                       last_period=excluded.last_period,n_periods=excluded.n_periods,epoch=excluded.epoch",
                    params![concept.id, state.as_str(), best_series_id, last_period, n_periods, epoch],
                )?;
            }
            transaction.commit()
        })
        .map_err(|error| error.to_string())
}

pub fn get(database: &Database, concept_id: &str) -> Result<ConceptReadiness, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT facet_key,state,best_series_id,last_period,n_periods,epoch FROM pack_readiness WHERE concept_id=?1 AND facet_key='default'",
                    [concept_id],
                    |row| {
                        let state: String = row.get(1)?;
                        Ok(ConceptReadiness {
                            concept_id: concept_id.into(), facet_key: row.get(0)?,
                            state: match state.as_str() { "ready" => ReadinessState::Ready, "partial" => ReadinessState::Partial, "stale" => ReadinessState::Stale, _ => ReadinessState::Missing },
                            best_series_id: row.get(2)?, last_period: row.get(3)?, n_periods: row.get::<_, i64>(4)? as u32, epoch: row.get(5)?,
                        })
                    },
                )
                .optional()
                .map(|value| value.unwrap_or(ConceptReadiness {
                    concept_id: concept_id.into(), facet_key: "default".into(), state: ReadinessState::Missing,
                    best_series_id: None, last_period: None, n_periods: 0, epoch: 0,
                }))
        })
        .map_err(|error| error.to_string())
}

fn stale(period: &str, frequency: &str) -> bool {
    let now = Utc::now().date_naive();
    let current_month = i64::from(now.year()) * 12 + i64::from(now.month());
    let year = period
        .get(..4)
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0);
    match frequency {
        "M" => period
            .get(5..7)
            .and_then(|value| value.parse::<i64>().ok())
            .is_none_or(|month| current_month - (year * 12 + month) > 2),
        "Q" => period
            .get(6..7)
            .and_then(|value| value.parse::<i64>().ok())
            .is_none_or(|quarter| {
                (i64::from(now.year()) * 4 + i64::from((now.month0() / 3) + 1))
                    - (year * 4 + quarter)
                    > 2
            }),
        "A" => i64::from(now.year()) - year > 1,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_population_is_stale() {
        assert!(stale("2019", "A"));
    }
}
