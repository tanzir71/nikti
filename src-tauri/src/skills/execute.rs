use std::path::Path;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{
        Artifact, ArtifactKind, DocumentChange, DocumentTemplateId, SkillDataset, SkillManifest,
        SkillPlan,
    },
    documents::{ComposedDocument, CompositionInput, compose, template_for_skill},
    index::database::Database,
    llm::preflight::InferenceManager,
};

use super::{registry, render, resolve, store};

#[derive(Debug, thiserror::Error)]
pub enum ExecuteError {
    #[error("the plan belongs to another thread")]
    ThreadMismatch,
    #[error("skill {0} is not registered")]
    UnknownSkill(String),
    #[error("skill {0} is catalogued as experimental and has no executable local resolver yet")]
    ExperimentalSkill(String),
    #[error("the submitted plan requests an output not declared by the skill")]
    InvalidOutput,
    #[error(transparent)]
    Resolve(#[from] resolve::ResolveError),
    #[error(transparent)]
    Store(#[from] store::StoreError),
    #[error(transparent)]
    Automation(#[from] crate::runtime::automation::AutomationError),
    #[error(transparent)]
    Ocr(#[from] crate::runtime::ocr::OcrError),
    #[error("artifact rendering failed: {0}")]
    Render(String),
    #[error("thread history could not be read: {0}")]
    Thread(String),
    #[error("document revision is unavailable: {0}")]
    Revision(String),
}

pub fn execute(
    database: &Database,
    app_data_dir: &Path,
    thread_id: Uuid,
    plan: &SkillPlan,
    message_id: Option<Uuid>,
) -> Result<Vec<Artifact>, ExecuteError> {
    let manifest = validate_plan(thread_id, plan)?;
    crate::runtime::automation::prepare_execution(database, plan)?;
    let mut artifacts = Vec::new();
    for child_plan in recipe_child_plans(plan)? {
        let child_manifest = validate_plan(thread_id, &child_plan)?;
        crate::runtime::automation::prepare_execution(database, &child_plan)?;
        let child_dataset = resolve::resolve(database, &child_plan)?;
        artifacts.extend(render_and_store(
            database,
            app_data_dir,
            &child_plan,
            message_id,
            &child_manifest,
            &child_dataset,
        )?);
    }
    let dataset = resolve::resolve(database, plan)?;
    artifacts.extend(render_and_store(
        database,
        app_data_dir,
        plan,
        message_id,
        &manifest,
        &dataset,
    )?);
    Ok(artifacts)
}

pub async fn execute_with_inference(
    database: &Database,
    app_data_dir: &Path,
    _inference: &InferenceManager,
    thread_id: Uuid,
    plan: &SkillPlan,
    message_id: Option<Uuid>,
    cancellation: &CancellationToken,
) -> Result<Vec<Artifact>, ExecuteError> {
    let manifest = validate_plan(thread_id, plan)?;
    crate::runtime::automation::prepare_execution(database, plan)?;
    let mut artifacts = Vec::new();
    for child_plan in recipe_child_plans(plan)? {
        let child_manifest = validate_plan(thread_id, &child_plan)?;
        crate::runtime::automation::prepare_execution(database, &child_plan)?;
        prepare_local_execution(database, app_data_dir, &child_plan, cancellation).await?;
        let child_dataset = resolve::resolve(database, &child_plan)?;
        artifacts.extend(render_and_store(
            database,
            app_data_dir,
            &child_plan,
            message_id,
            &child_manifest,
            &child_dataset,
        )?);
    }
    prepare_local_execution(database, app_data_dir, plan, cancellation).await?;
    let mut dataset = resolve::resolve(database, plan)?;
    let prior_charts = crate::runtime::threads::messages(database, thread_id)
        .map_err(|error| ExecuteError::Thread(error.to_string()))?
        .into_iter()
        .filter_map(|message| message.grounding)
        .flat_map(|grounding| grounding.charts)
        .collect::<Vec<_>>();
    crate::runtime::grounding::link_superseded_charts(&mut dataset.charts, &prior_charts);
    // Narration belongs in a composed document summary, never in methodology.
    // Until that typed layer is available, exports remain deterministic rather
    // than leaking model prose or inference errors into the rendered document.
    artifacts.extend(render_and_store(
        database,
        app_data_dir,
        plan,
        message_id,
        &manifest,
        &dataset,
    )?);
    Ok(artifacts)
}

async fn prepare_local_execution(
    database: &Database,
    app_data_dir: &Path,
    plan: &SkillPlan,
    cancellation: &CancellationToken,
) -> Result<(), ExecuteError> {
    if plan.skill_id == "ocr_backfill" {
        crate::runtime::ocr::backfill(database, app_data_dir, plan.thread_id, cancellation).await?;
    }
    Ok(())
}

fn recipe_child_plans(plan: &SkillPlan) -> Result<Vec<SkillPlan>, ExecuteError> {
    if plan.skill_id != "skill_recipe" {
        return Ok(Vec::new());
    }
    let steps = crate::runtime::automation::recipe_steps(plan)?;
    let manifests = registry::list();
    steps
        .into_iter()
        .map(|step| {
            let manifest = manifests
                .iter()
                .find(|manifest| manifest.id == step.skill_id)
                .ok_or_else(|| ExecuteError::UnknownSkill(step.skill_id.clone()))?;
            let request = step
                .bound_params
                .get("request")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| manifest.example_prompt.clone());
            Ok(SkillPlan {
                id: Uuid::new_v4(),
                thread_id: plan.thread_id,
                skill_id: step.skill_id,
                request,
                summary: format!("Recipe step: {}", manifest.title),
                parameters: step.bound_params,
                outputs: manifest.outputs.clone(),
                created_at: chrono::Utc::now(),
            })
        })
        .collect()
}

fn validate_plan(thread_id: Uuid, plan: &SkillPlan) -> Result<SkillManifest, ExecuteError> {
    if plan.thread_id != thread_id {
        return Err(ExecuteError::ThreadMismatch);
    }
    let manifest = registry::list()
        .into_iter()
        .find(|manifest| manifest.id == plan.skill_id)
        .ok_or_else(|| ExecuteError::UnknownSkill(plan.skill_id.clone()))?;
    if !registry::is_executable(&manifest.id) {
        return Err(ExecuteError::ExperimentalSkill(manifest.id));
    }
    if plan.outputs.is_empty()
        || plan
            .outputs
            .iter()
            .any(|kind| !manifest.outputs.contains(kind))
    {
        return Err(ExecuteError::InvalidOutput);
    }
    Ok(manifest)
}

fn render_and_store(
    database: &Database,
    app_data_dir: &Path,
    plan: &SkillPlan,
    message_id: Option<Uuid>,
    manifest: &SkillManifest,
    dataset: &SkillDataset,
) -> Result<Vec<Artifact>, ExecuteError> {
    let mut artifacts = Vec::new();
    let title = document_title(database, plan, manifest)?;
    let template = template_for_skill(&plan.skill_id);
    let composed = compose(
        template,
        crate::documents::compose::default_options(template),
        CompositionInput {
            title: &title,
            title_ar: None,
            dataset,
            claims: &[],
            unsupported: &[],
            model: None,
            composition_notes: Vec::new(),
        },
    );
    let preview_pdf = render::render(crate::contracts::ArtifactKind::Pdf, &composed)
        .map_err(ExecuteError::Render)?;
    let thumbnail =
        render::png::render_pdf_thumbnail(&preview_pdf, 320).map_err(ExecuteError::Render)?;
    for kind in &plan.outputs {
        let bytes = if *kind == crate::contracts::ArtifactKind::Pdf {
            preview_pdf.clone()
        } else {
            render::render(*kind, &composed).map_err(ExecuteError::Render)?
        };
        let artifact = store::persist(
            database,
            app_data_dir,
            store::NewArtifact {
                thread_id: plan.thread_id,
                message_id,
                skill_id: &plan.skill_id,
                kind: *kind,
                title: &title,
                dataset,
                composed: Some(&composed),
                parent_artifact_id: None,
                plan,
                bytes: &bytes,
                thumbnail: Some(&thumbnail),
            },
        )?;
        artifacts.push(artifact);
    }
    Ok(artifacts)
}

fn document_title(
    database: &Database,
    plan: &SkillPlan,
    manifest: &SkillManifest,
) -> Result<String, ExecuteError> {
    let request = plan.request.to_lowercase();
    let entity_names = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT canonical_name FROM entities WHERE canonical_name <> '' ORDER BY canonical_name",
            )?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| ExecuteError::Thread(error.to_string()))?;
    let subject = entity_names
        .into_iter()
        .filter(|name| request.contains(&name.to_lowercase()))
        .max_by_key(String::len)
        .or_else(|| {
            crate::runtime::threads::get(database, plan.thread_id)
                .ok()
                .flatten()
                .map(|thread| thread.scope.trim().to_owned())
                .filter(|scope| {
                    !scope.is_empty()
                        && !matches!(
                            scope.to_ascii_lowercase().as_str(),
                            "workspace" | "new analysis" | "portfolio" | "current thread"
                        )
                })
        });
    Ok(subject.map_or_else(
        || manifest.title.clone(),
        |subject| format!("{subject} — {}", manifest.title),
    ))
}

/// Re-render the exact persisted dataset and plan without querying current
/// facts. This preserves the audit meaning of “Regenerate”.
pub fn regenerate(
    database: &Database,
    app_data_dir: &Path,
    previous: &Artifact,
) -> Result<Artifact, ExecuteError> {
    if let Some(composed) = store::composition(app_data_dir, previous)? {
        return revise_document(
            database,
            app_data_dir,
            previous,
            &composed,
            DocumentChange::Export {
                kind: previous.kind,
            },
        );
    }
    let manifest = validate_plan(previous.thread_id, &previous.plan)?;
    let mut plan = previous.plan.clone();
    plan.outputs = vec![previous.kind];
    render_and_store(
        database,
        app_data_dir,
        &plan,
        previous.message_id,
        &manifest,
        &previous.dataset,
    )?
    .into_iter()
    .next()
    .ok_or(ExecuteError::InvalidOutput)
}

/// Resolve the artifact's saved plan against current local data, then compose
/// with the same template and options. The previous artifact remains intact.
pub fn refresh_document(
    database: &Database,
    app_data_dir: &Path,
    previous: &Artifact,
    persisted: &ComposedDocument,
) -> Result<Artifact, ExecuteError> {
    let dataset = if previous.plan.skill_id == "guided_report" {
        // Document sources created from a conversation use an internal plan so
        // refresh can re-snapshot the thread without exposing a fake public
        // skill in the catalogue.
        crate::commands::thread_document_dataset_scoped(
            database,
            previous.thread_id,
            Some(&persisted.options),
        )
        .map_err(ExecuteError::Thread)?
    } else {
        validate_plan(previous.thread_id, &previous.plan)?;
        crate::runtime::automation::prepare_execution(database, &previous.plan)?;
        resolve::resolve(database, &previous.plan)?
    };
    let composed = compose(
        persisted.template,
        persisted.options.clone(),
        CompositionInput {
            title: &persisted.masthead.title,
            title_ar: persisted.masthead.title_ar.as_deref(),
            dataset: &dataset,
            claims: &[],
            unsupported: &[],
            model: None,
            composition_notes: persisted.composition_notes.clone(),
        },
    );
    persist_document_revision(
        database,
        app_data_dir,
        previous,
        &composed,
        previous.kind,
        &dataset,
    )
}

pub fn revise_document(
    database: &Database,
    app_data_dir: &Path,
    previous: &Artifact,
    persisted: &ComposedDocument,
    change: DocumentChange,
) -> Result<Artifact, ExecuteError> {
    let mut options = persisted.options.clone();
    let mut template = persisted.template;
    let mut kind = previous.kind;
    let reuse_document = matches!(change, DocumentChange::Export { .. });
    match change {
        DocumentChange::SwitchTemplate { template: next } => {
            template = next;
            kind = if next == DocumentTemplateId::BoardDeck {
                ArtifactKind::Pptx
            } else if previous.kind == ArtifactKind::Pptx {
                ArtifactKind::Pdf
            } else {
                previous.kind
            };
        }
        DocumentChange::SetOptions { options: next } => options = next,
        DocumentChange::Shorten => {
            template = if persisted.template == DocumentTemplateId::PortfolioOnePager {
                DocumentTemplateId::PortfolioOnePager
            } else {
                DocumentTemplateId::CompanyBrief
            };
            options.depth = crate::contracts::DocumentDepth::Brief;
            kind = ArtifactKind::Pdf;
        }
        DocumentChange::SetDepth { depth } => options.depth = depth,
        DocumentChange::Export { kind: next } => kind = next,
        DocumentChange::AddSection { section } => {
            return Err(ExecuteError::Revision(format!(
                "adding {section:?} requires resolving that section's inputs"
            )));
        }
        DocumentChange::AddSummary => {
            return Err(ExecuteError::Revision(
                "adding a model-written summary requires an available model".into(),
            ));
        }
        DocumentChange::RefreshSection { node_id } => {
            // Section-scoped dependency resolution is not available yet. A full
            // deterministic refresh is still an honest, useful implementation:
            // it re-resolves the saved plan, creates a new immutable version,
            // and never mutates the previous artifact.
            let _ = node_id;
            return refresh_document(database, app_data_dir, previous, persisted);
        }
        DocumentChange::EnrichWording { .. } => {
            return Err(ExecuteError::Revision(
                "wording enrichment requires an available model".into(),
            ));
        }
    }
    let composed = if reuse_document {
        persisted.clone()
    } else {
        compose(
            template,
            options,
            CompositionInput {
                title: &persisted.masthead.title,
                title_ar: persisted.masthead.title_ar.as_deref(),
                dataset: &previous.dataset,
                claims: &[],
                unsupported: &[],
                model: None,
                composition_notes: persisted.composition_notes.clone(),
            },
        )
    };
    persist_document_revision(
        database,
        app_data_dir,
        previous,
        &composed,
        kind,
        &previous.dataset,
    )
}

pub(crate) fn persist_document_revision(
    database: &Database,
    app_data_dir: &Path,
    previous: &Artifact,
    composed: &ComposedDocument,
    kind: ArtifactKind,
    dataset: &SkillDataset,
) -> Result<Artifact, ExecuteError> {
    let bytes = render::render(kind, composed).map_err(ExecuteError::Render)?;
    let preview_pdf = if kind == ArtifactKind::Pdf {
        bytes.clone()
    } else {
        render::render(ArtifactKind::Pdf, composed).map_err(ExecuteError::Render)?
    };
    let thumbnail =
        render::png::render_pdf_thumbnail(&preview_pdf, 320).map_err(ExecuteError::Render)?;
    let mut plan = previous.plan.clone();
    plan.outputs = vec![kind];
    store::persist(
        database,
        app_data_dir,
        store::NewArtifact {
            thread_id: previous.thread_id,
            message_id: previous.message_id,
            skill_id: &previous.skill_id,
            kind,
            title: &composed.masthead.title,
            dataset,
            composed: Some(composed),
            parent_artifact_id: Some(previous.id),
            plan: &plan,
            bytes: &bytes,
            thumbnail: Some(&thumbnail),
        },
    )
    .map_err(ExecuteError::Store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{ArtifactKind, NewThreadInput, ThreadKind},
        runtime::threads,
        skills::{plan, store},
    };

    #[test]
    fn document_titles_use_the_canonical_subject_instead_of_the_prompt() {
        let database = Database::open_in_memory().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Memo fixture".into(),
                kind: ThreadKind::Review,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio)
                     VALUES('alpha','company','Alpha Cement','[]',1)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let plan = plan::plan(
            &database,
            thread.id,
            "investment_memo",
            "Run Investment Memo for Alpha Cement using the current thread",
        )
        .unwrap();
        let manifest = registry::list()
            .into_iter()
            .find(|manifest| manifest.id == "investment_memo")
            .unwrap();

        assert_eq!(
            document_title(&database, &plan, &manifest).unwrap(),
            "Alpha Cement — Investment Memo"
        );
    }

    #[test]
    fn persisted_document_switches_to_board_deck_without_requery_and_keeps_v1() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Revision fixture".into(),
                kind: ThreadKind::Review,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        let plan = plan::plan(
            &database,
            thread.id,
            "coverage_report",
            "Create a coverage report",
        )
        .unwrap();
        let original = execute(&database, directory.path(), thread.id, &plan, None)
            .unwrap()
            .into_iter()
            .find(|artifact| artifact.kind == ArtifactKind::Pdf)
            .expect("coverage report includes PDF");
        let composed = store::composition(directory.path(), &original)
            .unwrap()
            .expect("composition sidecar");

        let revised = revise_document(
            &database,
            directory.path(),
            &original,
            &composed,
            DocumentChange::SwitchTemplate {
                template: DocumentTemplateId::BoardDeck,
            },
        )
        .unwrap();

        assert_eq!(revised.kind, ArtifactKind::Pptx);
        assert!(
            store::absolute_path(directory.path(), &original)
                .unwrap()
                .is_file()
        );
        assert!(
            store::absolute_path(directory.path(), &revised)
                .unwrap()
                .is_file()
        );
        let versions = store::document_versions(&database, revised.id).unwrap();
        assert_eq!(
            versions
                .iter()
                .map(|version| version.version)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(
            store::composition(directory.path(), &revised)
                .unwrap()
                .unwrap()
                .template,
            DocumentTemplateId::BoardDeck
        );
    }

    #[test]
    fn every_tier_one_skill_resolves_renders_and_persists_offline() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Tier one fixture".into(),
                kind: ThreadKind::Review,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        let mut produced = Vec::new();
        let mut expected_outputs = 0;
        for skill_id in [
            "coverage_report",
            "source_coverage_map",
            "data_room_index",
            "citation_audit",
            "export_workbook",
        ] {
            let plan =
                plan::plan(&database, thread.id, skill_id, "Run the offline fixture").unwrap();
            expected_outputs += plan.outputs.len();
            expected_outputs += recipe_child_plans(&plan)
                .unwrap()
                .iter()
                .map(|child| child.outputs.len())
                .sum::<usize>();
            produced.extend(execute(&database, directory.path(), thread.id, &plan, None).unwrap());
        }
        assert_eq!(produced.len(), expected_outputs);
        for artifact in &produced {
            let path = store::absolute_path(directory.path(), artifact).unwrap();
            let bytes = std::fs::read(path).unwrap();
            match artifact.kind {
                ArtifactKind::Docx | ArtifactKind::Xlsx => assert!(bytes.starts_with(b"PK")),
                ArtifactKind::Pdf => assert!(bytes.starts_with(b"%PDF-")),
                ArtifactKind::Svg => assert!(bytes.starts_with(b"<svg")),
                other => panic!("unexpected Tier 1 output {other:?}"),
            }
        }
        assert_eq!(
            store::list(&database, thread.id).unwrap().len(),
            expected_outputs
        );
    }

    #[test]
    fn tier_two_analysis_uses_exact_facts_and_renders_chart_files() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Tier two fixture".into(),
                kind: ThreadKind::Review,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute_batch(
                    "INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                 VALUES ('alpha', 'company', 'Alpha', '[]', 1),
                        ('beta', 'company', 'Beta', '[]', 1);
                 INSERT INTO documents (id, source, backend_record_id, content_hash)
                 VALUES ('doc', 'local', 'doc-record', 'hash');",
                )?;
                for (record, entity, metric, period, value) in [
                    ("a-rev-23", "alpha", "revenue", "FY2023", "100"),
                    ("a-rev-24", "alpha", "revenue", "FY2024", "125"),
                    ("a-ni-24", "alpha", "net_income", "FY2024", "25"),
                    ("b-rev-23", "beta", "revenue", "FY2023", "80"),
                    ("b-rev-24", "beta", "revenue", "FY2024", "120"),
                    ("b-ni-24", "beta", "net_income", "FY2024", "18"),
                ] {
                    connection.execute(
                        "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version
                     ) VALUES (?1, ?2, ?3, ?4, ?5, 'SAR', 'doc', 1, '{}', 1, 'fixture', 'v1')",
                        rusqlite::params![record, entity, metric, period, value],
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let requests = [
            (
                "peer_comparison",
                "Compare Alpha and Beta revenue for FY2023 and FY2024",
            ),
            (
                "ratio_analysis",
                "Calculate Alpha and Beta net margin from net income and revenue for FY2024",
            ),
            (
                "period_delta",
                "Calculate Alpha revenue delta from FY2023 to FY2024",
            ),
            (
                "generate_chart",
                "Chart Alpha revenue for FY2023 and FY2024",
            ),
            (
                "common_size",
                "Common size Alpha net income against revenue for FY2024",
            ),
        ];
        let mut produced = Vec::new();
        let mut expected_outputs = 0;
        for (skill_id, request) in requests {
            let plan = plan::plan(&database, thread.id, skill_id, request).unwrap();
            expected_outputs += plan.outputs.len();
            expected_outputs += recipe_child_plans(&plan)
                .unwrap()
                .iter()
                .map(|child| child.outputs.len())
                .sum::<usize>();
            produced.extend(execute(&database, directory.path(), thread.id, &plan, None).unwrap());
        }
        assert_eq!(produced.len(), expected_outputs);
        let png = produced
            .iter()
            .find(|artifact| artifact.kind == ArtifactKind::Png)
            .unwrap();
        assert!(
            std::fs::read(store::absolute_path(directory.path(), png).unwrap())
                .unwrap()
                .starts_with(b"\x89PNG\r\n\x1a\n")
        );
        let ratio = produced
            .iter()
            .find(|artifact| artifact.skill_id == "ratio_analysis")
            .unwrap();
        assert!(ratio.dataset.rows.iter().any(|row| row.iter().any(|cell| matches!(cell, crate::contracts::CellValue::Derived { value, .. } if value == "0.2"))));
        assert!(produced.iter().all(|artifact| {
            artifact
                .dataset
                .gaps
                .iter()
                .all(|gap| !gap.reason.is_empty())
        }));
    }

    #[test]
    fn tier_three_outputs_are_resolved_before_optional_narration() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Tier three fixture".into(),
                kind: ThreadKind::Review,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        let run_id = Uuid::new_v4();
        let message_id = Uuid::new_v4();
        database
            .with_connection(|connection| {
                connection.execute_batch(
                    "INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', '[]', 1),
                            ('beta', 'company', 'Beta', '[]', 1),
                            ('gamma', 'company', 'Gamma', '[]', 1);
                     INSERT INTO documents (
                       id, source, backend_record_id, content_hash, indexed_at, fetched_at
                     ) VALUES
                       ('filing-old', 'local', 'old-record', 'old-hash', 1, 1),
                       ('filing-new', 'local', 'new-record', 'new-hash', 2, 2);
                     INSERT INTO chunks (
                       id, document_id, ordinal, text, page, bbox, content_hash
                     ) VALUES
                       (1, 'filing-old', 0, 'Revenue increased in the period.', 1, '{}', 'c1'),
                       (2, 'filing-old', 1, 'Liquidity remained stable.', 2, '{}', 'c2'),
                       (3, 'filing-new', 0, 'Revenue increased materially in the period.', 1, '{}', 'c3'),
                       (4, 'filing-new', 1, 'Liquidity remained stable.', 2, '{}', 'c4');
                     INSERT INTO edges (
                       src, dst, kind, period, value, unit, confidence, extraction_method,
                       backend_record_id, source_document_id, source_page, source_bbox, fetched_at
                     ) VALUES
                       ('alpha', 'beta', 'revenue_from', 'FY2024', '60', 'SAR', 1.0,
                        'deterministic', 'edge-beta', 'filing-new', 1, '{}', 2),
                       ('alpha', 'gamma', 'revenue_from', 'FY2024', '40', 'SAR', 1.0,
                        'deterministic', 'edge-gamma', 'filing-new', 1, '{}', 2),
                       ('alpha', 'beta', 'holding', 'FY2024', '0.6', 'share', 1.0,
                        'deterministic', 'holding-beta', 'filing-new', 1, '{}', 2),
                       ('alpha', 'gamma', 'holding', 'FY2024', '0.4', 'share', 1.0,
                        'deterministic', 'holding-gamma', 'filing-new', 1, '{}', 2);",
                )?;
                for (record, period, value) in [
                    ("rev-22", "FY2022", "80"),
                    ("rev-23", "FY2023", "100"),
                    ("rev-24", "FY2024", "125"),
                ] {
                    connection.execute(
                        "INSERT INTO facts (
                          backend_record_id, company_id, metric, period, value, unit,
                          source_document_id, source_page, source_bbox, fetched_at,
                          adapter_id, adapter_version
                         ) VALUES (?1, 'alpha', 'revenue', ?2, ?3, 'SAR',
                                   'filing-new', 1, '{}', 2, 'fixture', 'v1')",
                        rusqlite::params![record, period, value],
                    )?;
                }
                for (record, metric, value) in [
                    ("driver-price", "driver_price", "15"),
                    ("driver-volume", "driver_volume", "10"),
                ] {
                    connection.execute(
                        "INSERT INTO facts (
                          backend_record_id, company_id, metric, period, value, unit,
                          source_document_id, source_page, source_bbox, fetched_at,
                          adapter_id, adapter_version
                         ) VALUES (?1, 'alpha', ?2, 'FY2024', ?3, 'SAR',
                                   'filing-new', 1, '{}', 2, 'fixture', 'v1')",
                        rusqlite::params![record, metric, value],
                    )?;
                }
                connection.execute(
                    "INSERT INTO thread_documents (thread_id, document_id, attached_at)
                     VALUES (?1, 'filing-old', 1), (?1, 'filing-new', 2)",
                    [thread.id.to_string()],
                )?;
                connection.execute(
                    "INSERT INTO runs (
                       id, thread_id, status, scope, fingerprint, coverage, created_at, partial
                     ) VALUES (?1, ?2, 'completed', 'portfolio', 'fp', '{}', 3, 0)",
                    rusqlite::params![run_id.to_string(), thread.id.to_string()],
                )?;
                let finding = serde_json::json!({
                    "id": Uuid::new_v4(),
                    "fingerprint": "fixture-flag",
                    "detector": "fixture_detector",
                    "severity": "high",
                    "lifecycle": "new",
                    "verdict": "confirmed",
                    "headline": "A deterministic fixture flag was raised",
                    "rule": "The fixture threshold was crossed.",
                    "entities": ["alpha"],
                    "evidence": {
                        "columns": ["metric"],
                        "first": {
                            "id": "row-1",
                            "cells": {},
                            "citation": {
                                "document_id": "filing-new",
                                "backend_record_id": "new-record",
                                "page": 1,
                                "bbox": {"x1":0.0,"y1":0.0,"x2":0.0,"y2":0.0},
                                "record_as_of": "1970-01-01T00:00:02Z"
                            }
                        },
                        "rest": [],
                        "methodology": "fixture",
                        "as_of": "1970-01-01T00:00:02Z"
                    },
                    "metrics": {"threshold_gap": "0.25"},
                    "interpretation": null,
                    "why_benign": [],
                    "weakest_link_confidence": 1.0
                });
                connection.execute(
                    "INSERT INTO findings (
                       id, run_id, fingerprint, detector, severity, lifecycle, payload, input_fingerprint
                     ) VALUES (?1, ?2, 'fixture-flag', 'fixture_detector', 'high', 'new', ?3, 'input')",
                    rusqlite::params![Uuid::new_v4().to_string(), run_id.to_string(), finding.to_string()],
                )?;
                Ok(())
            })
            .unwrap();
        let cards = crate::runtime::grounding::collect_cards(
            &database,
            thread.id,
            "Alpha revenue FY2022 FY2023 FY2024",
            false,
            10,
        )
        .unwrap();
        let answer = crate::contracts::GroundedAnswer {
            claims: Vec::new(),
            cards,
            charts: Vec::new(),
            unsupported: Vec::new(),
            coverage: crate::contracts::GroundingCoverage::default(),
        };
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO thread_messages (id, thread_id, ordinal, role, content, created_at)
                     VALUES (?1, ?2, 0, 'assistant', 'fixture', 3)",
                    rusqlite::params![message_id.to_string(), thread.id.to_string()],
                )?;
                connection.execute(
                    "INSERT INTO thread_message_grounding (message_id, grounding, created_at)
                     VALUES (?1, ?2, 3)",
                    rusqlite::params![
                        message_id.to_string(),
                        serde_json::to_string(&answer).unwrap()
                    ],
                )?;
                Ok(())
            })
            .unwrap();

        let requests = [
            (
                "trend_analysis",
                "Analyze Alpha revenue trend through FY2024",
            ),
            (
                "red_flag_checklist",
                "Review the latest deterministic red flags",
            ),
            ("filing_diff", "Compare the two attached filings"),
            ("export_memo", "Export the verified thread memo"),
            (
                "variance_bridge",
                "Build an Alpha revenue variance bridge with driver price and driver volume",
            ),
            ("dcf_scaffold", "Create an Alpha DCF scaffold"),
            ("extract_matrix", "What changed about revenue?"),
            ("related_party_map", "Map Alpha related parties"),
            (
                "concentration_analysis",
                "Analyze Alpha revenue counterparty concentration",
            ),
            (
                "investment_memo",
                "Create an Alpha investment memo scaffold",
            ),
            ("comps_table", "Build Alpha comparable historicals"),
            ("scenario_model", "Create an Alpha scenario model scaffold"),
            ("blind_spot_report", "Export the latest blind spots"),
            (
                "audit_receipt",
                "Create a receipt for verified thread evidence",
            ),
            ("thematic_search", "What changed about liquidity?"),
            ("export_report_pdf", "Export the verified thread report"),
            ("draft_summary_email", "Draft a verified summary"),
            ("credit_memo", "Create an Alpha credit memo scaffold"),
            ("ic_paper", "Create an Alpha IC paper scaffold"),
            ("company_profile", "Create an Alpha company profile"),
            ("pitch_pack", "Assemble a verified Alpha pitch pack"),
            (
                "artifact_compare",
                "Compare the latest compatible artifacts",
            ),
            (
                "beneficial_ownership_trace",
                "Trace reviewed ownership for Alpha",
            ),
            (
                "circular_transaction_trace",
                "Trace reviewed transaction cycles",
            ),
            ("extract_financials", "Extract Alpha financials"),
            (
                "dupont_decomposition",
                "Run Alpha three-step DuPont for FY2024",
            ),
            (
                "working_capital_analysis",
                "Analyze Alpha working capital through FY2024",
            ),
            (
                "cash_flow_quality",
                "Screen Alpha cash flow quality through FY2024",
            ),
            (
                "earnings_quality_screen",
                "Screen Alpha earnings quality through FY2024",
            ),
            (
                "anomaly_timeline",
                "Rank Alpha revenue anomalies through FY2024",
            ),
            (
                "going_concern_screen",
                "Run Alpha going concern screen for FY2024",
            ),
            (
                "growth_decomposition",
                "Decompose Alpha revenue growth using driver price and driver volume",
            ),
            ("table_extraction", "Extract attached table geometry"),
            ("normalize_statements", "Normalize reported statement rows"),
            (
                "reconcile_sources",
                "Reconcile persisted source observations",
            ),
            (
                "segment_analysis",
                "Analyze all explicitly reported segments",
            ),
            (
                "sensitivity_table",
                "base=100; rows=-10%,0%,10%; columns=-5%,0%,5%; operation=multiplicative",
            ),
            ("covenant_monitor", "revenue >= 100"),
            ("summarize_filing", "Summarize attached filing sections"),
            ("transcript_analysis", "Analyze attached speaker turns"),
            ("portfolio_one_pager", "Create a portfolio one-pager"),
            ("entity_resolution_review", "Review entity aliases"),
            ("ocr_backfill", "Backfill OCR for attached filings"),
            ("document_qa", "What changed about revenue in the filings?"),
            ("board_deck", "Create an Alpha board deck"),
            ("scheduled_surveillance", "Run daily scheduled surveillance"),
            ("watchlist_monitor", "revenue >= 100"),
            ("saved_view", "Show saved terminal views"),
            ("batch_apply", "Batch apply coverage report to all entities"),
            (
                "skill_recipe",
                "Run coverage report then red flag checklist then export memo",
            ),
        ];
        let mut produced = Vec::new();
        let mut expected_outputs = 0;
        for (skill_id, request) in requests {
            let plan = plan::plan(&database, thread.id, skill_id, request).unwrap();
            expected_outputs += plan.outputs.len();
            expected_outputs += recipe_child_plans(&plan)
                .unwrap()
                .iter()
                .map(|child| child.outputs.len())
                .sum::<usize>();
            produced.extend(execute(&database, directory.path(), thread.id, &plan, None).unwrap());
        }
        assert_eq!(produced.len(), expected_outputs);
        assert!(
            produced
                .iter()
                .all(|artifact| !artifact.dataset.methodology.is_empty())
        );
        let concentration = produced
            .iter()
            .find(|artifact| artifact.skill_id == "concentration_analysis")
            .unwrap();
        assert!(concentration.dataset.rows.iter().all(|row| {
            matches!(row.get(6), Some(crate::contracts::CellValue::Derived { value, .. }) if value == "0.52")
        }));
        let investment_memo = produced
            .iter()
            .find(|artifact| artifact.skill_id == "investment_memo")
            .unwrap();
        assert!(investment_memo.dataset.rows.iter().any(|row| {
            matches!(row.first(), Some(crate::contracts::CellValue::Text { value }) if value == "Open questions")
        }));
        let comparison = produced
            .iter()
            .find(|artifact| artifact.skill_id == "artifact_compare")
            .unwrap();
        assert!(
            !comparison.dataset.rows.is_empty(),
            "artifact comparison was empty: {:?}",
            comparison.dataset
        );
        assert!(
            produced
                .iter()
                .filter(|artifact| artifact.skill_id == "red_flag_checklist")
                .all(|artifact| artifact.dataset.rows.len() == 1)
        );
        assert!(produced
            .iter()
            .filter(|artifact| artifact.skill_id == "filing_diff")
            .all(|artifact| artifact.dataset.rows.iter().any(|row| {
                matches!(row.first(), Some(crate::contracts::CellValue::Text { value }) if value == "changed")
            })));
        let dcf = produced
            .iter()
            .find(|artifact| artifact.skill_id == "dcf_scaffold")
            .unwrap();
        assert!(
            dcf.dataset
                .rows
                .iter()
                .filter(|row| {
                    matches!(row.last(), Some(crate::contracts::CellValue::Text { value }) if value == "assumption")
                })
                .all(|row| {
                    matches!(row.get(3), Some(crate::contracts::CellValue::Text { value }) if value.is_empty())
                })
        );
        let board_deck = produced
            .iter()
            .find(|artifact| {
                artifact.skill_id == "board_deck" && artifact.kind == ArtifactKind::Pptx
            })
            .unwrap();
        assert!(
            std::fs::read(store::absolute_path(directory.path(), board_deck).unwrap())
                .unwrap()
                .starts_with(b"PK")
        );

        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE facts SET value = '9'
                     WHERE company_id = 'alpha' AND metric = 'driver_volume'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let non_closing = plan::plan(
            &database,
            thread.id,
            "variance_bridge",
            "Build an Alpha revenue variance bridge with driver price and driver volume",
        )
        .unwrap();
        assert!(matches!(
            execute(&database, directory.path(), thread.id, &non_closing, None),
            Err(ExecuteError::Resolve(
                crate::skills::resolve::ResolveError::BridgeDoesNotClose { .. }
            ))
        ));
    }
}
