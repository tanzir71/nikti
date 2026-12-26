use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::index::database::{Database, DatabaseError};

use super::Entity;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AliasDecision {
    pub alias: String,
    pub entity_id: String,
    pub decided_by: String,
    pub decided_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AliasTableExport {
    pub version: u32,
    pub decisions: Vec<AliasDecision>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    Exact { entity_id: String, confidence: f32 },
    AnalystConfirmed { entity_id: String },
    Ambiguous { candidates: Vec<String> },
    Unresolved,
}

#[derive(Debug, Default)]
pub struct EntityResolver {
    entities: BTreeMap<String, Entity>,
    decisions: BTreeMap<String, AliasDecision>,
}

impl EntityResolver {
    pub fn new(entities: impl IntoIterator<Item = Entity>) -> Self {
        Self {
            entities: entities
                .into_iter()
                .map(|entity| (entity.id.clone(), entity))
                .collect(),
            decisions: BTreeMap::new(),
        }
    }

    pub fn resolve(&self, name: &str, external_ids: &BTreeMap<String, String>) -> Resolution {
        if let Some(decision) = self.decisions.get(&normalize_name(name)) {
            return Resolution::AnalystConfirmed {
                entity_id: decision.entity_id.clone(),
            };
        }

        let deterministic: Vec<&Entity> = self
            .entities
            .values()
            .filter(|entity| {
                external_ids.iter().any(|(kind, value)| {
                    !value.is_empty()
                        && entity
                            .external_ids
                            .get(kind)
                            .is_some_and(|candidate| candidate == value)
                })
            })
            .collect();
        if deterministic.len() == 1 {
            return Resolution::Exact {
                entity_id: deterministic[0].id.clone(),
                confidence: 1.0,
            };
        }
        if deterministic.len() > 1 {
            return Resolution::Ambiguous {
                candidates: deterministic
                    .into_iter()
                    .map(|entity| entity.id.clone())
                    .collect(),
            };
        }

        let normalized = normalize_name(name);
        let mut name_matches = BTreeSet::new();
        for entity in self.entities.values() {
            if normalize_name(&entity.canonical_name) == normalized
                || entity
                    .aliases
                    .iter()
                    .any(|alias| normalize_name(alias) == normalized)
            {
                name_matches.insert(entity.id.clone());
            }
        }
        match name_matches.len() {
            0 => Resolution::Unresolved,
            1 => Resolution::Exact {
                entity_id: name_matches.into_iter().next().unwrap(),
                confidence: 0.9,
            },
            _ => Resolution::Ambiguous {
                candidates: name_matches.into_iter().collect(),
            },
        }
    }

    pub fn merge_alias(&mut self, decision: AliasDecision) -> Result<(), ResolutionError> {
        if !self.entities.contains_key(&decision.entity_id) {
            return Err(ResolutionError::UnknownEntity(decision.entity_id));
        }
        self.decisions
            .insert(normalize_name(&decision.alias), decision);
        Ok(())
    }

    pub fn export_aliases(&self) -> AliasTableExport {
        AliasTableExport {
            version: 1,
            decisions: self.decisions.values().cloned().collect(),
        }
    }

    pub fn import_aliases(&mut self, export: AliasTableExport) -> Result<(), ResolutionError> {
        if export.version != 1 {
            return Err(ResolutionError::UnsupportedVersion(export.version));
        }
        for decision in export.decisions {
            self.merge_alias(decision)?;
        }
        Ok(())
    }
}

pub fn persist_alias(
    database: &Database,
    decision: AliasDecision,
) -> Result<AliasDecision, ResolutionStoreError> {
    let normalized = normalize_name(&decision.alias);
    if normalized.is_empty()
        || decision.alias.trim().is_empty()
        || decision.alias.chars().count() > 240
        || decision.decided_by.trim().is_empty()
    {
        return Err(ResolutionStoreError::InvalidAlias);
    }
    database.with_connection(|connection| {
        let entity_exists: i64 = connection.query_row(
            "SELECT COUNT(*) FROM entities WHERE id = ?1",
            rusqlite::params![decision.entity_id],
            |row| row.get(0),
        )?;
        if entity_exists != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        connection.execute(
            "INSERT INTO alias_decisions (
                alias, entity_id, normalized_alias, decided_by, decided_at, version
             ) VALUES (?1, ?2, ?3, ?4, ?5, 1)
             ON CONFLICT(alias) DO UPDATE SET
                entity_id = excluded.entity_id,
                normalized_alias = excluded.normalized_alias,
                decided_by = excluded.decided_by,
                decided_at = excluded.decided_at,
                version = excluded.version",
            rusqlite::params![
                decision.alias,
                decision.entity_id,
                normalized,
                decision.decided_by,
                decision.decided_at,
            ],
        )?;
        connection.execute(
            "DELETE FROM resolution_gaps WHERE normalized_alias = ?1",
            rusqlite::params![normalized],
        )?;
        Ok(())
    })?;
    Ok(decision)
}

pub fn export_alias_table(database: &Database) -> Result<AliasTableExport, ResolutionStoreError> {
    let decisions = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT alias, entity_id, decided_by, decided_at
             FROM alias_decisions
             WHERE version = 1
             ORDER BY normalized_alias COLLATE BINARY, alias COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok(AliasDecision {
                    alias: row.get(0)?,
                    entity_id: row.get(1)?,
                    decided_by: row.get(2)?,
                    decided_at: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    Ok(AliasTableExport {
        version: 1,
        decisions,
    })
}

pub fn import_alias_table(
    database: &Database,
    export: AliasTableExport,
) -> Result<usize, ResolutionStoreError> {
    if export.version != 1 {
        return Err(ResolutionStoreError::UnsupportedVersion(export.version));
    }
    let count = export.decisions.len();
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        for decision in &export.decisions {
            let normalized = normalize_name(&decision.alias);
            if normalized.is_empty()
                || decision.alias.trim().is_empty()
                || decision.alias.chars().count() > 240
                || decision.decided_by.trim().is_empty()
            {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let entity_exists: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM entities WHERE id = ?1",
                rusqlite::params![decision.entity_id],
                |row| row.get(0),
            )?;
            if entity_exists != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            transaction.execute(
                "INSERT INTO alias_decisions (
                    alias, entity_id, normalized_alias, decided_by, decided_at, version
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 1)
                 ON CONFLICT(alias) DO UPDATE SET
                    entity_id = excluded.entity_id,
                    normalized_alias = excluded.normalized_alias,
                    decided_by = excluded.decided_by,
                    decided_at = excluded.decided_at,
                    version = excluded.version",
                rusqlite::params![
                    decision.alias,
                    decision.entity_id,
                    normalized,
                    decision.decided_by,
                    decision.decided_at,
                ],
            )?;
            transaction.execute(
                "DELETE FROM resolution_gaps WHERE normalized_alias = ?1",
                rusqlite::params![normalized],
            )?;
        }
        transaction.commit()
    })?;
    Ok(count)
}

pub fn record_resolution_gap(
    database: &Database,
    alias: &str,
    source: &str,
    candidates: &[String],
) -> Result<(), ResolutionStoreError> {
    let alias = alias.trim();
    let source = source.trim();
    let normalized = normalize_name(alias);
    if alias.is_empty()
        || alias.chars().count() > 240
        || source.is_empty()
        || source.chars().count() > 120
        || normalized.is_empty()
        || candidates.len() > 100
    {
        return Err(ResolutionStoreError::InvalidAlias);
    }
    let candidates =
        serde_json::to_string(candidates).map_err(|_| ResolutionStoreError::InvalidAlias)?;
    let now = chrono::Utc::now().timestamp();
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO resolution_gaps (
                normalized_alias, alias, source, candidates, first_seen_at, last_seen_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(normalized_alias) DO UPDATE SET
                alias = excluded.alias,
                source = excluded.source,
                candidates = excluded.candidates,
                last_seen_at = excluded.last_seen_at",
            rusqlite::params![normalized, alias, source, candidates, now],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub fn unresolved_aliases(database: &Database) -> Result<Vec<String>, ResolutionStoreError> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT alias FROM resolution_gaps
                 ORDER BY normalized_alias COLLATE BINARY, alias COLLATE BINARY",
            )?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(Into::into)
}

#[derive(Debug, thiserror::Error)]
pub enum ResolutionError {
    #[error("alias points to unknown entity {0}")]
    UnknownEntity(String),
    #[error("unsupported alias export version {0}")]
    UnsupportedVersion(u32),
}

#[derive(Debug, thiserror::Error)]
pub enum ResolutionStoreError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("alias input is invalid")]
    InvalidAlias,
    #[error("unsupported alias export version {0}")]
    UnsupportedVersion(u32),
}

pub fn normalize_name(value: &str) -> String {
    const LEGAL_FORMS: &[&str] = &[
        "limited liability company",
        "joint stock company",
        "company",
        "trading",
        "co",
        "llc",
        "ltd",
        "شركة",
        "الشركة",
        "ذ م م",
        "مساهمة",
    ];

    let mut normalized = value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || ('\u{0600}'..='\u{06ff}').contains(&character) {
                character
            } else {
                ' '
            }
        })
        .collect::<String>();
    for legal_form in LEGAL_FORMS {
        normalized = normalized.replace(legal_form, " ");
    }
    normalized.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::EntityKind;

    fn entity(id: &str, name: &str, cr_number: Option<&str>) -> Entity {
        Entity {
            id: id.into(),
            kind: EntityKind::Company,
            canonical_name: name.into(),
            aliases: vec![],
            external_ids: cr_number
                .map(|value| BTreeMap::from([("cr_number".into(), value.into())]))
                .unwrap_or_default(),
            in_portfolio: true,
        }
    }

    #[test]
    fn shared_cr_number_resolves_arabic_and_english_to_one_node() {
        let resolver = EntityResolver::new([entity("alpha", "Alpha Trading LLC", Some("1010"))]);
        let external_ids = BTreeMap::from([("cr_number".into(), "1010".into())]);
        assert_eq!(
            resolver.resolve("شركة ألفا التجارية", &external_ids),
            Resolution::Exact {
                entity_id: "alpha".into(),
                confidence: 1.0,
            }
        );
    }

    #[test]
    fn names_without_shared_identifier_do_not_silently_merge() {
        let resolver = EntityResolver::new([
            entity("one", "Alpha Trading LLC", Some("1010")),
            entity("two", "Alpha Trading Company", Some("2020")),
        ]);
        assert!(matches!(
            resolver.resolve("Alpha Trading", &BTreeMap::new()),
            Resolution::Ambiguous { .. }
        ));
    }

    #[test]
    fn alias_export_round_trips_losslessly() {
        let entities = [entity("alpha", "Alpha Trading LLC", Some("1010"))];
        let mut source = EntityResolver::new(entities.clone());
        source
            .merge_alias(AliasDecision {
                alias: "شركة ألفا".into(),
                entity_id: "alpha".into(),
                decided_by: "analyst-1".into(),
                decided_at: 42,
            })
            .unwrap();
        let export = source.export_aliases();
        let mut restored = EntityResolver::new(entities);
        restored.import_aliases(export.clone()).unwrap();
        assert_eq!(restored.export_aliases(), export);
    }

    #[test]
    fn persisted_alias_export_import_is_lossless_and_survives_reindex() {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name)
                     VALUES ('alpha', 'company', 'Alpha Trading LLC')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let decision = AliasDecision {
            alias: "شركة ألفا".into(),
            entity_id: "alpha".into(),
            decided_by: "analyst-1".into(),
            decided_at: 42,
        };
        record_resolution_gap(
            &database,
            &decision.alias,
            "related-party-adapter",
            &["alpha".into()],
        )
        .unwrap();
        assert_eq!(
            unresolved_aliases(&database).unwrap(),
            vec![decision.alias.clone()]
        );
        persist_alias(&database, decision.clone()).unwrap();
        assert!(unresolved_aliases(&database).unwrap().is_empty());
        let exported = export_alias_table(&database).unwrap();
        assert_eq!(exported.decisions, vec![decision]);

        std::fs::write(directory.path().join("reindex.request"), "reindex-v1\n").unwrap();
        database.apply_requested_reindex(directory.path()).unwrap();
        assert_eq!(export_alias_table(&database).unwrap(), exported);

        database
            .with_connection(|connection| {
                connection.execute("DELETE FROM alias_decisions", [])?;
                Ok(())
            })
            .unwrap();
        assert_eq!(import_alias_table(&database, exported.clone()).unwrap(), 1);
        assert_eq!(export_alias_table(&database).unwrap(), exported);
    }
}
