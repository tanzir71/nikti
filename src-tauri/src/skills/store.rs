use std::{
    borrow::Cow,
    path::{Path, PathBuf},
};

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::{
    contracts::{Artifact, ArtifactKind, ArtifactSummary, SkillDataset, SkillPlan},
    documents::ComposedDocument,
    index::database::{Database, DatabaseError},
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("artifact was not found")]
    NotFound,
    #[error("artifact metadata contains an invalid timestamp")]
    InvalidTimestamp,
    #[error("artifact path is outside the application data directory")]
    InvalidPath,
}

pub struct NewArtifact<'a> {
    pub thread_id: Uuid,
    pub message_id: Option<Uuid>,
    pub skill_id: &'a str,
    pub kind: ArtifactKind,
    pub title: &'a str,
    pub dataset: &'a SkillDataset,
    pub composed: Option<&'a ComposedDocument>,
    pub parent_artifact_id: Option<Uuid>,
    pub plan: &'a SkillPlan,
    pub bytes: &'a [u8],
    pub thumbnail: Option<&'a [u8]>,
}

pub fn persist(
    database: &Database,
    app_data_dir: &Path,
    input: NewArtifact<'_>,
) -> Result<Artifact, StoreError> {
    let id = Uuid::new_v4();
    let created_at = Utc::now();
    let title = if database.active_workspace() == crate::contracts::WorkspaceId::Sample
        && !input.title.starts_with("SAMPLE · ")
    {
        Cow::Owned(format!("SAMPLE · {}", input.title))
    } else {
        Cow::Borrowed(input.title)
    };
    let composition_bytes = input.composed.map(serde_json::to_vec_pretty).transpose()?;
    let document_metadata = input
        .composed
        .map(|composed| document_metadata(database, id, input.parent_artifact_id, composed))
        .transpose()?;
    let relative_path = database.workspace_relative_path(&artifact_relative_path(
        input.thread_id,
        id,
        &title,
        input.kind,
    ))?;
    Database::ensure_relative_path(&relative_path).map_err(|_| StoreError::InvalidPath)?;
    let absolute_path = app_data_dir.join(&relative_path);
    let directory = absolute_path.parent().ok_or(StoreError::InvalidPath)?;
    std::fs::create_dir_all(directory)?;
    let temporary_path = directory.join(format!(".{}.tmp", id.simple()));
    std::fs::write(&temporary_path, input.bytes)?;
    if let Err(error) = std::fs::rename(&temporary_path, &absolute_path) {
        let _ = std::fs::remove_file(&temporary_path);
        return Err(StoreError::Io(error));
    }
    let composition_path = directory.join("document.json");
    if let Some(composition_bytes) = composition_bytes {
        let temporary_composition = directory.join(format!(".{}.document.tmp", id.simple()));
        if let Err(error) = std::fs::write(&temporary_composition, composition_bytes)
            .and_then(|()| std::fs::rename(&temporary_composition, &composition_path))
        {
            let _ = std::fs::remove_file(&temporary_composition);
            let _ = std::fs::remove_file(&absolute_path);
            let _ = std::fs::remove_dir(directory);
            return Err(StoreError::Io(error));
        }
    }

    let dataset = serde_json::to_string(input.dataset)?;
    let plan = serde_json::to_string(input.plan)?;
    let kind = kind_name(input.kind);
    let relative = portable_path(&relative_path);
    let inserted = database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO artifacts (
                id, thread_id, message_id, skill_id, kind, title, relative_path,
                byte_len, thumbnail, dataset, plan, created_at, parent_artifact_id,
                document_family_id, document_fingerprint, document_template, document_version
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                       ?13, ?14, ?15, ?16, COALESCE(?17, 1))",
            params![
                id.to_string(),
                input.thread_id.to_string(),
                input.message_id.map(|value| value.to_string()),
                input.skill_id,
                kind,
                title.as_ref(),
                relative,
                i64::try_from(input.bytes.len()).unwrap_or(i64::MAX),
                input.thumbnail,
                dataset,
                plan,
                created_at.timestamp(),
                input.parent_artifact_id.map(|value| value.to_string()),
                document_metadata
                    .as_ref()
                    .map(|metadata| metadata.family_id.as_str()),
                document_metadata
                    .as_ref()
                    .map(|metadata| metadata.fingerprint.as_str()),
                document_metadata
                    .as_ref()
                    .map(|metadata| metadata.template.as_str()),
                document_metadata.as_ref().map(|metadata| metadata.version),
            ],
        )?;
        Ok(())
    });
    if let Err(error) = inserted {
        let _ = std::fs::remove_file(&absolute_path);
        let _ = std::fs::remove_file(&composition_path);
        let _ = std::fs::remove_dir(directory);
        return Err(StoreError::Database(error));
    }
    Ok(Artifact {
        id,
        thread_id: input.thread_id,
        message_id: input.message_id,
        skill_id: input.skill_id.into(),
        kind: input.kind,
        title: title.into_owned(),
        path: relative_path,
        byte_len: input.bytes.len() as u64,
        thumbnail: input.thumbnail.map(ToOwned::to_owned),
        dataset: input.dataset.clone(),
        plan: input.plan.clone(),
        created_at,
    })
}

struct DocumentMetadata {
    family_id: String,
    fingerprint: String,
    template: String,
    version: i64,
}

fn document_metadata(
    database: &Database,
    artifact_id: Uuid,
    parent_artifact_id: Option<Uuid>,
    composed: &ComposedDocument,
) -> Result<DocumentMetadata, StoreError> {
    let (family_id, version) = if let Some(parent_id) = parent_artifact_id {
        database
            .with_connection(|connection| {
                connection
                    .query_row(
                        "SELECT COALESCE(document_family_id, id), document_version
                         FROM artifacts WHERE id = ?1",
                        [parent_id.to_string()],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
                    )
                    .optional()
            })?
            .map(|(family, version)| (family, version.saturating_add(1)))
            .ok_or(StoreError::NotFound)?
    } else {
        (artifact_id.to_string(), 1)
    };
    Ok(DocumentMetadata {
        family_id,
        fingerprint: composed.fingerprint.clone(),
        template: serde_json::to_value(composed.template)?
            .as_str()
            .unwrap_or("data_appendix")
            .to_owned(),
        version,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVersionRecord {
    pub artifact_id: Uuid,
    pub parent_artifact_id: Option<Uuid>,
    pub version: u32,
    pub template: String,
    pub kind: ArtifactKind,
    pub fingerprint: String,
    pub created_at: DateTime<Utc>,
}

pub fn document_versions(
    database: &Database,
    artifact_id: Uuid,
) -> Result<Vec<DocumentVersionRecord>, StoreError> {
    let family = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT document_family_id FROM artifacts WHERE id = ?1",
                [artifact_id.to_string()],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
    })?;
    let Some(Some(family)) = family else {
        return Ok(Vec::new());
    };
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, parent_artifact_id, document_version, document_template, kind,
                    document_fingerprint, created_at
             FROM artifacts WHERE document_family_id = ?1
             ORDER BY document_version DESC, created_at DESC, id COLLATE BINARY",
        )?;
        statement
            .query_map([family], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    records
        .into_iter()
        .map(|record| {
            Ok(DocumentVersionRecord {
                artifact_id: parse_uuid(&record.0)?,
                parent_artifact_id: record.1.as_deref().map(parse_uuid).transpose()?,
                version: record.2.max(1) as u32,
                template: record.3,
                kind: parse_kind(&record.4)?,
                fingerprint: record.5,
                created_at: parse_timestamp(record.6)?,
            })
        })
        .collect()
}

pub fn list(database: &Database, thread_id: Uuid) -> Result<Vec<ArtifactSummary>, StoreError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, message_id, skill_id, kind, title, byte_len, dataset, created_at
             FROM artifacts
             WHERE thread_id = ?1
               AND archived_at IS NULL
               AND NOT (
                 skill_id = 'guided_report'
                 AND kind = 'markdown'
                 AND title LIKE '%Verified report source'
               )
             ORDER BY created_at DESC, id COLLATE BINARY",
        )?;
        statement
            .query_map([thread_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    records
        .into_iter()
        .map(|record| {
            Ok(ArtifactSummary {
                id: parse_uuid(&record.0)?,
                message_id: record.1.as_deref().map(parse_uuid).transpose()?,
                skill_id: record.2,
                kind: parse_kind(&record.3)?,
                title: record.4,
                byte_len: record.5.max(0) as u64,
                gaps: serde_json::from_str::<SkillDataset>(&record.6)?.gaps,
                created_at: parse_timestamp(record.7)?,
            })
        })
        .collect()
}

pub fn get(database: &Database, artifact_id: Uuid) -> Result<Artifact, StoreError> {
    let record = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT thread_id, message_id, skill_id, kind, title, relative_path,
                        byte_len, thumbnail, dataset, plan, created_at
                 FROM artifacts WHERE id = ?1",
                [artifact_id.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, i64>(6)?,
                        row.get::<_, Option<Vec<u8>>>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, String>(9)?,
                        row.get::<_, i64>(10)?,
                    ))
                },
            )
            .optional()
    })?;
    let record = record.ok_or(StoreError::NotFound)?;
    let path = PathBuf::from(record.5);
    Database::ensure_relative_path(&path).map_err(|_| StoreError::InvalidPath)?;
    Ok(Artifact {
        id: artifact_id,
        thread_id: parse_uuid(&record.0)?,
        message_id: record.1.as_deref().map(parse_uuid).transpose()?,
        skill_id: record.2,
        kind: parse_kind(&record.3)?,
        title: record.4,
        path,
        byte_len: record.6.max(0) as u64,
        thumbnail: record.7,
        dataset: serde_json::from_str(&record.8)?,
        plan: serde_json::from_str(&record.9)?,
        created_at: parse_timestamp(record.10)?,
    })
}

pub fn absolute_path(app_data_dir: &Path, artifact: &Artifact) -> Result<PathBuf, StoreError> {
    Database::ensure_relative_path(&artifact.path).map_err(|_| StoreError::InvalidPath)?;
    let root = std::fs::canonicalize(app_data_dir)?;
    let path = std::fs::canonicalize(app_data_dir.join(&artifact.path))?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err(StoreError::InvalidPath);
    }
    Ok(path)
}

pub fn composition(
    app_data_dir: &Path,
    artifact: &Artifact,
) -> Result<Option<ComposedDocument>, StoreError> {
    let artifact_path = absolute_path(app_data_dir, artifact)?;
    let path = artifact_path
        .parent()
        .ok_or(StoreError::InvalidPath)?
        .join("document.json");
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&std::fs::read(path)?)?))
}

pub fn delete(
    database: &Database,
    _app_data_dir: &Path,
    artifact_id: Uuid,
) -> Result<(), StoreError> {
    let changed = database.with_connection(|connection| {
        connection.execute(
            "UPDATE artifacts SET archived_at=COALESCE(archived_at,?2) WHERE id=?1",
            params![artifact_id.to_string(), Utc::now().timestamp()],
        )
    })?;
    if changed == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

pub fn file_name(artifact: &Artifact) -> String {
    artifact
        .path
        .file_name()
        .and_then(|value| value.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("artifact.{}", extension(artifact.kind)))
}

fn artifact_relative_path(
    thread_id: Uuid,
    artifact_id: Uuid,
    title: &str,
    kind: ArtifactKind,
) -> PathBuf {
    PathBuf::from("artifacts")
        .join(thread_id.to_string())
        .join(artifact_id.to_string())
        .join(format!("{}.{}", slug(title), extension(kind)))
}

fn slug(title: &str) -> String {
    let mut slug = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    slug.truncate(60);
    if slug.is_empty() {
        "artifact".into()
    } else {
        slug
    }
}

fn portable_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn extension(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::Docx => "docx",
        ArtifactKind::Xlsx => "xlsx",
        ArtifactKind::Pdf => "pdf",
        ArtifactKind::Png => "png",
        ArtifactKind::Svg => "svg",
        ArtifactKind::Pptx => "pptx",
        ArtifactKind::Markdown => "md",
    }
}

fn kind_name(kind: ArtifactKind) -> &'static str {
    extension(kind)
}

fn parse_kind(value: &str) -> Result<ArtifactKind, StoreError> {
    match value {
        "docx" => Ok(ArtifactKind::Docx),
        "xlsx" => Ok(ArtifactKind::Xlsx),
        "pdf" => Ok(ArtifactKind::Pdf),
        "png" => Ok(ArtifactKind::Png),
        "svg" => Ok(ArtifactKind::Svg),
        "pptx" => Ok(ArtifactKind::Pptx),
        "md" | "markdown" => Ok(ArtifactKind::Markdown),
        other => Err(StoreError::Json(serde_json::Error::io(
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unknown artifact kind {other}"),
            ),
        ))),
    }
}

fn parse_uuid(value: &str) -> Result<Uuid, StoreError> {
    Uuid::parse_str(value).map_err(|error| {
        StoreError::Json(serde_json::Error::io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            error,
        )))
    })
}

fn parse_timestamp(value: i64) -> Result<DateTime<Utc>, StoreError> {
    Utc.timestamp_opt(value, 0)
        .single()
        .ok_or(StoreError::InvalidTimestamp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{DatasetColumn, DocumentTemplateId, SkillDataset},
        documents::{CompositionInput, compose},
    };

    fn fixture_plan(thread_id: Uuid) -> SkillPlan {
        SkillPlan {
            id: Uuid::new_v4(),
            thread_id,
            skill_id: "export_workbook".into(),
            request: "Export exact values".into(),
            summary: "Export an XLSX".into(),
            parameters: serde_json::json!({}),
            outputs: vec![ArtifactKind::Xlsx],
            created_at: Utc::now(),
        }
    }

    #[test]
    fn artifact_bytes_and_metadata_round_trip() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread_id = Uuid::new_v4();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO threads (
                    id, title, kind, pinned, scope, created_by, created_at, updated_at
                 ) VALUES (?1, 'Thread', 'review', 0, 'portfolio', 'test', 1, 1)",
                    [thread_id.to_string()],
                )?;
                Ok(())
            })
            .unwrap();
        let dataset = SkillDataset {
            columns: vec![DatasetColumn {
                id: "value".into(),
                label: "Value".into(),
                unit: None,
            }],
            rows: Vec::new(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "fixture".into(),
        };
        let plan = fixture_plan(thread_id);
        let composed = compose(
            DocumentTemplateId::DataAppendix,
            crate::documents::compose::default_options(DocumentTemplateId::DataAppendix),
            CompositionInput {
                title: "Exact export",
                title_ar: None,
                dataset: &dataset,
                claims: &[],
                unsupported: &[],
                model: None,
                composition_notes: vec!["visible only in the outputs panel".into()],
            },
        );
        let artifact = persist(
            &database,
            directory.path(),
            NewArtifact {
                thread_id,
                message_id: None,
                skill_id: "export_workbook",
                kind: ArtifactKind::Xlsx,
                title: "Exact export",
                dataset: &dataset,
                composed: Some(&composed),
                parent_artifact_id: None,
                plan: &plan,
                bytes: b"PKfixture",
                thumbnail: None,
            },
        )
        .unwrap();
        assert_eq!(
            std::fs::read(absolute_path(directory.path(), &artifact).unwrap()).unwrap(),
            b"PKfixture"
        );
        assert_eq!(list(&database, thread_id).unwrap().len(), 1);
        assert_eq!(get(&database, artifact.id).unwrap().dataset, dataset);
        assert_eq!(
            composition(directory.path(), &artifact)
                .unwrap()
                .unwrap()
                .fingerprint,
            composed.fingerprint
        );
        let second = persist(
            &database,
            directory.path(),
            NewArtifact {
                thread_id,
                message_id: None,
                skill_id: "export_workbook",
                kind: ArtifactKind::Xlsx,
                title: "Exact export",
                dataset: &dataset,
                composed: Some(&composed),
                parent_artifact_id: Some(artifact.id),
                plan: &plan,
                bytes: b"PKfixture-v2",
                thumbnail: None,
            },
        )
        .unwrap();
        let versions = document_versions(&database, second.id).unwrap();
        assert_eq!(
            versions
                .iter()
                .map(|version| version.version)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        delete(&database, directory.path(), second.id).unwrap();
        delete(&database, directory.path(), artifact.id).unwrap();
        assert!(list(&database, thread_id).unwrap().is_empty());
        assert_eq!(get(&database, artifact.id).unwrap().dataset, dataset);
        assert!(
            absolute_path(directory.path(), &artifact)
                .unwrap()
                .is_file()
        );
        database
            .with_connection(|connection| {
                assert_eq!(
                    connection.query_row(
                        "SELECT COUNT(*) FROM artifacts WHERE archived_at IS NOT NULL",
                        [],
                        |row| row.get::<_, u32>(0),
                    )?,
                    2
                );
                let thread_foreign_keys = connection
                    .prepare(
                        "SELECT COUNT(*) FROM pragma_foreign_key_list('artifacts')
                         WHERE \"table\"='threads' AND \"from\"='thread_id'",
                    )?
                    .query_row([], |row| row.get::<_, u32>(0))?;
                assert_eq!(thread_foreign_keys, 0);
                assert!(
                    connection
                        .execute(
                            "DELETE FROM artifacts WHERE id=?1",
                            [artifact.id.to_string()]
                        )
                        .is_err()
                );
                Ok(())
            })
            .unwrap();
    }
}
