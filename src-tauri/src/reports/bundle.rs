use super::{audit::Trace, digest, err};
use crate::{
    Database, contracts::Artifact, documents::ComposedDocument, llm::prompts, skills::store,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    output: String,
    files: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    manifest: Manifest,
    sha256: String,
}

pub(super) struct Bundle {
    output: Option<std::path::PathBuf>,
    records: BTreeMap<String, Vec<u8>>,
    pub hashes: BTreeMap<u32, String>,
    receipt: Receipt,
}

fn hash_file(path: &Path) -> Result<String, String> {
    if !path.symlink_metadata().map_err(err)?.file_type().is_file() {
        return Err("A bundle entry is not a regular file.".into());
    }
    let mut hasher = Sha256::new();
    crate::file_hash::update(fs::File::open(path).map_err(err)?, &mut hasher).map_err(err)?;
    Ok(hex::encode(hasher.finalize()))
}

fn steps(db: &Database, doc: &ComposedDocument) -> Result<Vec<Value>, String> {
    let Some(job) = doc.job_id else {
        return Ok(vec![]);
    };
    db.with_connection(|conn|{
        let mut stmt=conn.prepare("SELECT node_id,kind,fingerprint,state,attempts FROM document_job_steps
            WHERE job_id=?1 ORDER BY started_at,node_id,kind")?;
        let rows=stmt.query_map([job.to_string()],|r| Ok(json!({
            "node":r.get::<_,String>(0)?, "kind":r.get::<_,String>(1)?,
            "fingerprint":r.get::<_,String>(2)?, "state":r.get::<_,String>(3)?, "attempts":r.get::<_,i64>(4)?
        })))?;
        rows.collect()
    }).map_err(err)
}

impl Bundle {
    pub(super) fn build(
        root: &Path,
        db: &Database,
        artifact: &Artifact,
        doc: &ComposedDocument,
        trace: &Trace,
    ) -> Result<Self, String> {
        let output = store::absolute_path(root, artifact).map_err(err)?;
        let name = format!("report.{}", store::extension(artifact.kind));
        let mut records = BTreeMap::new();
        let mut hashes = BTreeMap::new();
        // Export only the cited evidence snapshot. Never include an entire private
        // workbook or the path it came from just because one fact was used.
        for source in &doc.sources {
            let Some(card) = artifact
                .dataset
                .provenance
                .iter()
                .find(|c| c.id == source.card_id)
            else {
                continue;
            };
            let document_hash = if let Some(citation) = &card.citation {
                use rusqlite::OptionalExtension;
                db.with_connection(|conn| {
                    conn.query_row(
                        "SELECT content_hash FROM documents WHERE id=?1",
                        [&citation.document_id],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                })
                .map_err(err)?
            } else {
                None
            };
            let bytes = serde_json::to_vec_pretty(&json!({
                "number":source.number,"title":source.document_title,"locator":source.locator,
                "retrievedAt":source.retrieved_at,"documentSha256":document_hash,
                "cardId":card.id,"kind":card.kind,"sourceKind":card.source_kind,"asOf":card.as_of,
                "citation":card.citation,"summary":card.summary,"values":card.values,
            }))
            .map_err(err)?;
            hashes.insert(source.number, digest(&bytes));
            records.insert(format!("sources/{}.json", source.number), bytes);
        }
        let prompt = prompts::DOCUMENT_SLOT;
        let run = json!({"artifactId":artifact.id,"createdAt":artifact.created_at,"jobId":doc.job_id,
            "template":doc.template,"fingerprint":doc.fingerprint,"steps":steps(db,doc)?,
            "checks":trace,"verification":doc.verification,"method":doc.method,
            "model":doc.verification.model,
            "prompt":doc.verification.model.as_ref().map(|_|json!({"id":prompt.id,"version":prompt.version})),
            "sources":hashes,"slots":doc.slots.iter().map(|s|json!({"id":s.id,"section":s.section,
                "origin":s.origin,"insights":s.insight_ids})).collect::<Vec<_>>()});
        records.insert(
            "run.json".to_string(),
            serde_json::to_vec_pretty(&run).map_err(err)?,
        );
        Self::from_records(name, Some(output), records, hashes)
    }

    /// Rebuild from saved evidence only. Never accept claim text, prompts,
    /// private attachments or values from the export request.
    pub(super) fn thread(db: &Database, thread_id: Uuid) -> Result<Self, String> {
        use crate::runtime::{grounding, threads};
        use rusqlite::OptionalExtension;
        let mut turns = Vec::new();
        let mut checks = Vec::new();
        let mut records = BTreeMap::new();
        let mut hashes = BTreeMap::new();
        let mut numbers = BTreeMap::new();
        for message in threads::messages(db, thread_id).map_err(err)? {
            let Some(answer) = message.grounding else {
                continue;
            };
            if answer.claims.is_empty() {
                continue;
            }
            let verified = grounding::verify(&answer, &answer.cards).answer;
            if verified.claims != answer.claims {
                return Err("Some claims no longer match their evidence. Review the thread before exporting.".into());
            }
            let mut cited = BTreeMap::new();
            for card in &verified.cards {
                let document_hash = if let Some(citation) = &card.citation {
                    db.with_connection(|conn| {
                        conn.query_row(
                            "SELECT content_hash FROM documents WHERE id=?1 AND stale=0",
                            [&citation.document_id],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()
                    })
                    .map_err(err)?
                } else {
                    None
                };
                let source = json!({
                    "kind":card.kind,"title":card.label,"sourceKind":card.source_kind,
                    "documentSha256":document_hash,"citation":card.citation,"series":card.series_key,
                    "summary":card.summary,"asOf":card.as_of,"values":card.values
                });
                let bytes = serde_json::to_vec_pretty(&source).map_err(err)?;
                let hash = digest(&bytes);
                let next = u32::try_from(numbers.len() + 1).map_err(err)?;
                let number = *numbers.entry(hash.clone()).or_insert(next);
                if cited.insert(card.id.clone(), number).is_some() {
                    return Err("A turn uses one source identifier twice.".into());
                }
                hashes.insert(number, hash);
                records.insert(format!("sources/{number}.json"), bytes);
            }
            checks.push(json!({"message":message.id,"checks":verified.coverage}));
            turns.push(json!({"message":message.id,"createdAt":message.created_at,
                "claims":verified.claims,"sources":cited}));
        }
        if turns.is_empty() {
            return Err("There are no verified claims to export in this thread.".into());
        }
        let run = json!({"threadId":thread_id,"turns":checks,"sources":hashes});
        records.insert(
            "run.json".into(),
            serde_json::to_vec_pretty(&run).map_err(err)?,
        );
        let name = String::from("thread.json");
        records.insert(
            name.clone(),
            serde_json::to_vec_pretty(&turns).map_err(err)?,
        );
        Self::from_records(name, None, records, hashes)
    }

    fn from_records(
        name: String,
        output: Option<std::path::PathBuf>,
        records: BTreeMap<String, Vec<u8>>,
        hashes: BTreeMap<u32, String>,
    ) -> Result<Self, String> {
        let mut files: BTreeMap<_, _> = records
            .iter()
            .map(|(k, v)| (k.clone(), digest(v)))
            .collect();
        if let Some(path) = &output {
            files.insert(name.clone(), hash_file(path)?);
        }
        let manifest = Manifest {
            version: 1,
            output: name,
            files,
        };
        let sha256 = digest(&serde_json::to_vec(&manifest).map_err(err)?);
        Ok(Self {
            output,
            records,
            hashes,
            receipt: Receipt { manifest, sha256 },
        })
    }

    pub(super) fn hash(&self) -> &str {
        &self.receipt.sha256
    }

    pub(super) fn save(&self, parent: &Path) -> Result<String, String> {
        let dir = parent.join(format!("evidence-{}", Uuid::new_v4()));
        fs::create_dir(&dir).map_err(err)?;
        fs::create_dir(dir.join("sources")).map_err(err)?;
        if let Some(output) = &self.output {
            let target = dir.join(&self.receipt.manifest.output);
            std::io::copy(
                &mut fs::File::open(output).map_err(err)?,
                &mut fs::File::create_new(&target).map_err(err)?,
            )
            .map_err(err)?;
            if hash_file(&target)? != self.receipt.manifest.files[&self.receipt.manifest.output] {
                return Err("The report changed while exporting. The bundle is incomplete.".into());
            }
        }
        for (name, bytes) in &self.records {
            fs::File::create_new(dir.join(name))
                .and_then(|mut file| file.write_all(bytes))
                .map_err(err)?;
        }
        let receipt = serde_json::to_vec_pretty(&self.receipt).map_err(err)?;
        fs::File::create_new(dir.join("receipt.json"))
            .and_then(|mut file| file.write_all(&receipt))
            .map_err(err)?;
        Ok(dir.display().to_string())
    }
}

pub(super) fn verify(folder: &Path) -> Result<String, String> {
    let path = folder.join("receipt.json");
    let meta = path.symlink_metadata().map_err(err)?;
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return Err("Invalid receipt.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(err)?
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    let Receipt { manifest, sha256 } = serde_json::from_slice(&bytes).map_err(err)?;
    if manifest.version != 1
        || digest(&serde_json::to_vec(&manifest).map_err(err)?) != sha256
        || !matches!(
            manifest.output.as_str(),
            "report.pdf"
                | "report.docx"
                | "report.xlsx"
                | "report.pptx"
                | "report.md"
                | "report.png"
                | "report.svg"
                | "thread.json"
        )
        || !manifest.files.contains_key("run.json")
        || !manifest.files.contains_key(&manifest.output)
    {
        return Err("The receipt is invalid or has changed.".into());
    }
    // Walk exactly two directories. Never resolve paths supplied by a manifest.
    let mut actual = BTreeMap::new();
    for prefix in ["", "sources/"] {
        let root = folder.join(prefix);
        if !root.symlink_metadata().map_err(err)?.file_type().is_dir() {
            return Err("Invalid bundle directory.".into());
        }
        for item in fs::read_dir(root).map_err(err)? {
            let entry = item.map_err(err)?;
            let file = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if file == "receipt.json" || file == "sources" {
                continue;
            }
            if !manifest.files.contains_key(&file) {
                return Err(format!("Unexpected bundle entry {file}."));
            }
            let hash = hash_file(&entry.path())?;
            if hash != manifest.files[&file] {
                return Err(format!("{file} has changed."));
            }
            actual.insert(file, hash);
        }
    }
    if actual != manifest.files {
        return Err("A file listed on the receipt is missing.".into());
    }
    Ok(format!(
        "Verified {} files against receipt {sha256}.",
        actual.len()
    ))
}
