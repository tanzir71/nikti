//! The report editor reads the same composed document as the format renderers.
mod audit;
mod bundle;

use crate::{
    AppState, Database,
    contracts::Artifact,
    documents::{ComposedDocument, DocBlock, DocSection, SectionState},
    skills::{execute, store},
};
use bundle::Bundle;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

fn digest(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn load(db: &Database, root: &Path, id: Uuid) -> Result<(Artifact, ComposedDocument), String> {
    let artifact = store::get(db, id).map_err(err)?;
    let doc = store::composition(root, &artifact)
        .map_err(err)?
        .ok_or("This file has no saved report.")?;
    Ok((artifact, doc))
}

pub(crate) fn authorize(artifact: &Artifact, document: &ComposedDocument) -> Result<(), String> {
    let trace = audit::inspect(artifact, document);
    if !trace.issues.is_empty() {
        return Err(trace.issues.join(" "));
    }
    Ok(())
}

#[tauri::command]
pub fn report_list(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    state.database.with_connection(|conn|{
        let mut stmt=conn.prepare("WITH reports AS (
            SELECT *,row_number() OVER (PARTITION BY coalesce(document_family_id,id)
            ORDER BY document_version DESC,created_at DESC,id) AS position FROM artifacts
            WHERE archived_at IS NULL AND document_template IS NOT NULL)
            SELECT id,title,created_at,document_version FROM reports WHERE position=1 ORDER BY created_at DESC,id")?;
        let rows=stmt.query_map([],|r| Ok(json!({"id":r.get::<_,String>(0)?, "title":r.get::<_,String>(1)?,
            "createdAt":r.get::<_,i64>(2)?,"version":r.get::<_,i64>(3)?})))?;
        rows.collect()
    }).map_err(err)
}

#[tauri::command]
pub async fn report_detail(state: State<'_, AppState>, artifact_id: Uuid) -> Result<Value, String> {
    let db = state.database.clone();
    let root = crate::workspace::root().map_err(err)?;
    tauri::async_runtime::spawn_blocking(move||{
        let (artifact,doc)=load(&db,&root,artifact_id)?;
        let trace=audit::inspect(&artifact,&doc);
        let bundle=Bundle::build(&root,&db,&artifact,&doc,&trace)?;
        let cards:Vec<_>=artifact.dataset.provenance.iter().filter(|card|
            doc.sources.iter().any(|source|source.card_id==card.id)).collect();
        Ok(json!({"id":artifact.id,"threadId":artifact.thread_id,"kind":artifact.kind,"title":artifact.title,"createdAt":artifact.created_at,
            "document":doc,"cards":cards,"trace":trace,"receipt":bundle.hash(),"hashes":bundle.hashes}))
    }).await.map_err(err)?
}

fn exclude(
    sections: &mut Vec<DocSection>,
    id: &str,
    ids: &mut BTreeSet<String>,
    slots: &mut BTreeSet<String>,
) {
    fn collect(section: &DocSection, ids: &mut BTreeSet<String>, slots: &mut BTreeSet<String>) {
        ids.insert(section.id.clone());
        for block in &section.blocks {
            if let DocBlock::NarrativeSlot { slot_id, .. } = block {
                slots.insert(slot_id.clone());
            }
        }
        for child in &section.children {
            collect(child, ids, slots);
        }
    }
    sections.retain_mut(|section| {
        if section.id == id && section.state != SectionState::Filled {
            collect(section, ids, slots);
            false
        } else {
            exclude(&mut section.children, id, ids, slots);
            true
        }
    });
}

#[tauri::command]
pub async fn report_leave_out(
    state: State<'_, AppState>,
    artifact_id: Uuid,
    node_id: String,
) -> Result<Uuid, String> {
    let db = state.database.clone();
    let workspace = db.active_workspace();
    let root = crate::workspace::root().map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (previous, mut doc) = load(&db, &root, artifact_id)?;
        let (mut ids, mut slots) = (BTreeSet::new(), BTreeSet::new());
        exclude(&mut doc.sections, &node_id, &mut ids, &mut slots);
        if ids.is_empty() || doc.sections.is_empty() {
            return Err("Keep at least one section and omit only incomplete sections.".into());
        }
        doc.slots
            .retain(|slot| !slots.contains(&slot.id) && !ids.contains(&slot.section));
        doc.findings
            .retain(|item| item.section_ref.as_ref().is_none_or(|id| !ids.contains(id)));
        doc.figures.retain(|item| !ids.contains(&item.anchor));
        doc.tables.retain(|item| !ids.contains(&item.anchor));
        doc.composition_notes
            .push(format!("Analyst left out section {node_id}."));
        doc.fingerprint = digest(&serde_json::to_vec(&doc).map_err(err)?);
        let qa = crate::documents::qa::validate_document(&doc, None);
        if !qa.passed {
            return Err(qa.errors.join(" "));
        }
        if db.active_workspace() != workspace {
            return Err("Workspace changed.".into());
        }
        execute::persist_document_revision(
            &db,
            &root,
            &previous,
            &doc,
            previous.kind,
            &previous.dataset,
        )
        .map(|artifact| artifact.id)
        .map_err(err)
    })
    .await
    .map_err(err)?
}

fn select_folder(app: &AppHandle, title: &str) -> Result<Option<PathBuf>, String> {
    app.dialog()
        .file()
        .set_title(title)
        .blocking_pick_folder()
        .map(|p| p.into_path().map_err(err))
        .transpose()
}

#[tauri::command]
pub async fn export_evidence_bundle(
    app: AppHandle,
    state: State<'_, AppState>,
    artifact_id: Uuid,
    receipt: String,
) -> Result<Option<String>, String> {
    let db = state.database.clone();
    let root = crate::workspace::root().map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (artifact, doc) = load(&db, &root, artifact_id)?;
        let trace = audit::inspect(&artifact, &doc);
        if !trace.issues.is_empty() {
            return Err(trace.issues.join(" "));
        }
        let bundle = Bundle::build(&root, &db, &artifact, &doc, &trace)?;
        if bundle.hash() != receipt {
            return Err(
                "The report or its evidence changed. Reopen the report before exporting.".into(),
            );
        }
        let Some(folder) = select_folder(
            &app,
            "Save report and cited evidence records in a new folder",
        )?
        else {
            return Ok(None);
        };
        bundle.save(&folder).map(Some)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn verify_evidence_bundle(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        select_folder(&app, "Verify an unpacked evidence bundle")?
            .map(|dir| bundle::verify(&dir))
            .transpose()
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn export_thread_bundle(
    app: AppHandle,
    state: State<'_, AppState>,
    thread_id: Uuid,
) -> Result<Option<String>, String> {
    let db = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bundle = Bundle::thread(&db, thread_id)?;
        let Some(folder) = select_folder(
            &app,
            "Save verified claims and cited sources in a new folder",
        )?
        else {
            return Ok(None);
        };
        bundle.save(&folder).map(Some)
    })
    .await
    .map_err(err)?
}
