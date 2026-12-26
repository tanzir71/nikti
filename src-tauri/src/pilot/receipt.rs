//! Publish the retrieval, approval consumption and source history with the
//! Library entry. A hint from an observed page never participates in this check.
use super::{Database, Url, Value, digest, err};
use rusqlite::{Transaction, params};
use std::{fs, io::Write, path::Path};

pub(crate) struct Receipt {
    pub(super) session: String,
    pub(super) approval: String,
    pub(super) address: Url,
    pub(super) action: String,
    pub(super) hash: String,
    pub(super) result: Value,
}

impl Receipt {
    fn source(&self) -> rusqlite::Result<&str> {
        let source = self.result["source"]
            .as_str()
            .ok_or(rusqlite::Error::InvalidQuery)?;
        if self.address.scheme() != "spreadsheet" && source != self.address.as_str() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        Ok(source)
    }

    fn complete(&self, tx: &Transaction<'_>, doc: Option<&str>) -> rusqlite::Result<()> {
        let target = self.address.as_str();
        let source = self.source()?;
        let (expected, phase, summary) = if doc.is_some() {
            ("importing", "done", "Saved in your Library.")
        } else if self.result["search"].is_object() {
            (
                "working",
                "choose",
                "Read the register. Review a search or choose an available link.",
            )
        } else {
            (
                "working",
                "choose",
                "Read the public page. Select a link to continue.",
            )
        };
        if tx.execute(
            "UPDATE pilot_approvals SET consumed=1
            WHERE id=?1 AND session_id=?2 AND action=?3 AND url=?4 AND consumed=0
              AND (decision='once' OR (action='read' AND decision='always'))",
            params![self.approval, self.session, self.action, target],
        )? != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        if tx.execute("UPDATE pilot_sessions
            SET phase=?2,failures=0,result=CASE WHEN ?3 IS NULL THEN ?4 ELSE json_set(?4,'$.documentId',?3) END
            WHERE id=?1 AND phase=?5 AND ?6=CASE WHEN ?7='download' THEN selected ELSE url END",
            params![self.session,phase,doc,self.result.to_string(),expected,target,self.action])?!=1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        if let Some(document) = doc {
            if tx.execute("INSERT INTO pilot_documents(document_id,session_id,source_url,content_hash)
                SELECT d.id,?2,?3,?4 FROM documents d JOIN library_files f ON d.id=f.document_id
                WHERE d.id=?1 AND d.stale=0 AND f.hidden=0
                  AND (CASE WHEN ?5='download' THEN
                        lower(d.relative_path) LIKE '%.pdf' AND replace(lower(d.content_hash),'sha256:','')=?4
                       ELSE d.id='pilot/'||?2 END)",
                params![document,self.session,source,self.hash,self.action])?!=1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
        }
        if self.action == "read" {
            if let Some(hash) = self.result["tableEvidence"]["excel"]["preview"]["hash"].as_str() {
                tx.execute(
                    "INSERT INTO pilot_steps(session_id,action,target,observation_hash,result)
                    VALUES(?1,'range image',?2,?3,?4)",
                    params![
                        self.session,
                        target,
                        hash,
                        format!("Saved the Excel range image · SHA-256 {hash}")
                    ],
                )?;
            }
            if let Some(hash) = self.result["browserPreview"]["hash"].as_str() {
                let subject = match self.result["browserPreview"]["mode"].as_str() {
                    Some("search") => "search results",
                    Some("page") => "public page",
                    Some("link") => "selected page",
                    _ => "extracted text",
                };
                tx.execute(
                    "INSERT INTO pilot_steps(session_id,action,target,observation_hash,result)
                    VALUES(?1,'browser preview',?2,?3,?4)",
                    params![
                        self.session,
                        target,
                        hash,
                        format!("Saved a screenshot of the {subject} · SHA-256 {hash}")
                    ],
                )?;
            }
        }
        tx.execute(
            "INSERT INTO pilot_steps(session_id,action,target,observation_hash,result)
            VALUES(?1,?2,?3,?4,?5)",
            params![self.session, self.action, target, self.hash, summary],
        )?;
        Ok(())
    }

    pub(super) fn page(&self, db: &Database) -> Result<(), String> {
        db.with_connection(|conn| {
            let tx = conn.transaction()?;
            self.complete(&tx, None)?;
            tx.commit()
        })
        .map_err(err)
    }

    pub(crate) fn pdf(&self, tx: &Transaction<'_>, document: &str) -> rusqlite::Result<()> {
        if self.action != "download" {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.complete(tx, Some(document))
    }

    pub(super) fn table(&self, db: &Database, root: &Path) -> Result<(), String> {
        let id = uuid::Uuid::parse_str(&self.session).map_err(err)?;
        let document = format!("pilot/{id}");
        let text = self.result["rows"]
            .as_array()
            .ok_or("No table")?
            .iter()
            .map(|value| value.as_str().ok_or("Invalid table row."))
            .collect::<Result<Vec<_>, _>>()?
            .join("\n");
        if self.action != "read" || text.is_empty() || !self.result["tableEvidence"].is_object() {
            return Err("No table was available to save.".into());
        }
        let source = self.source().map_err(err)?;
        let hash = digest(text.as_bytes());
        let relative = Path::new("imports").join(format!("{id}.txt"));
        let path = root.join(&relative);
        fs::create_dir_all(root.join("imports")).map_err(err)?;
        // Never truncate or clean up a file that predated this attempt.
        let mut file = fs::File::create_new(&path).map_err(err)?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        let saved=written.map_err(err).and_then(|_|db.with_connection(|conn|{
            let tx=conn.transaction()?;
            tx.execute("INSERT INTO documents(id,source,relative_path,content_hash,indexed_at,page_count)
                VALUES(?1,'local',?2,?3,unixepoch(),0)",params![document,relative.display().to_string(),hash])?;
            tx.execute("INSERT INTO library_files(document_id,title,origin,collection) VALUES(?1,?2,'Pilot','upload')",
                params![document,format!("Table · {source}")])?;
            tx.execute("INSERT INTO chunks(document_id,ordinal,text,page,bbox,section,token_count,content_hash)
                VALUES(?1,0,?2,1,?3,'Table',?4,?5)",params![document,text,
                r#"{"x1":0,"y1":0,"x2":1,"y2":1}"#,text.split_whitespace().count(),hash])?;
            self.complete(&tx,Some(&document))?;
            tx.execute("UPDATE data_epoch SET value=value+1 WHERE id=1",[])?;
            tx.commit()
        }).map_err(err));
        if saved.is_err() {
            let _ = fs::remove_file(path);
        }
        saved
    }
}

// Only the desktop instance calls this at startup. Do not resume a browser,
// app, transfer or approval from a previous process.
pub(crate) fn recover(db: &Database) -> Result<(), String> {
    db.with_connection(|conn|{
        let tx=conn.transaction()?;
        tx.execute("UPDATE pilot_approvals SET consumed=1 WHERE consumed=0",[])?;
        tx.execute("INSERT INTO pilot_steps(session_id,action,target,result)
            SELECT id,'stopped','Panel','The app closed before this step finished. No approval carried over.'
            FROM pilot_sessions WHERE phase IN ('working','importing','read','choose','download','paused')",[])?;
        tx.execute("UPDATE pilot_sessions SET phase='stopped'
            WHERE phase IN ('working','importing','read','choose','download','paused')",[])?;
        tx.commit()
    }).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::insights::{ImportSource, insert_file};
    use serde_json::json;
    use uuid::Uuid;

    fn pending(db: &Database, download: bool) -> Receipt {
        let id = Uuid::new_v4().to_string();
        let approval = Uuid::new_v4().to_string();
        let target = if download {
            "https://example.org/file.pdf"
        } else {
            "https://example.org/table"
        };
        let action = if download { "download" } else { "read" };
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO pilot_sessions(id,goal,url,phase,plan,selected)
                VALUES(?1,'Read',?2,'importing','[]',?3)",
                params![id, target, download.then_some(target)],
            )?;
            conn.execute(
                "INSERT INTO pilot_approvals(id,session_id,action,url,decision)
                VALUES(?1,?2,?3,?4,'once')",
                params![approval, id, action, target],
            )?;
            Ok(())
        })
        .unwrap();
        Receipt {
            session: id,
            approval,
            address: Url::parse(target).unwrap(),
            action: action.into(),
            hash: digest(b"%PDF-example"),
            result: if download {
                json!({"source":target})
            } else {
                json!({"source":target,"rows":["10.00"],
                "tableEvidence":{"tables":[{"rows":[[{"value":"10.00"}]]}]},"browserPreview":{"hash":"screen"}})
            },
        }
    }

    #[test]
    fn failed_step_log_rolls_back_the_reading_and_the_receipt() {
        let db = Database::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let job = pending(&db, false);
        db.with_connection(|db| {
            db.execute_batch(
                "CREATE TEMP TRIGGER refuse_log BEFORE INSERT ON pilot_steps
             BEGIN SELECT RAISE(ABORT,'history unavailable'); END;",
            )
        })
        .unwrap();
        assert!(job.table(&db, tmp.path()).is_err());
        let file = tmp
            .path()
            .join("imports")
            .join(format!("{}.txt", job.session));
        assert!(!file.exists());
        db.with_connection(|db| {
            for table in [
                "documents",
                "library_files",
                "chunks",
                "pilot_documents",
                "pilot_steps",
            ] {
                assert!(!db.prepare(&format!("SELECT 1 FROM {table}"))?.exists([])?);
            }
            assert!(
                db.prepare("SELECT 1 FROM pilot_approvals WHERE consumed=0")?
                    .exists([])?
            );
            db.execute_batch("DROP TRIGGER refuse_log")
        })
        .unwrap();
        job.table(&db, tmp.path()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "10.00");
        assert!(job.table(&db, tmp.path()).is_err());
        assert!(file.exists());
        db.with_connection(|db| {
            assert!(
                db.prepare(
                    "SELECT 1 FROM pilot_sessions s JOIN pilot_documents p ON p.session_id=s.id
                JOIN pilot_approvals a ON a.session_id=s.id AND a.consumed=1
                WHERE s.phase='done' AND p.document_id=json_extract(s.result,'$.documentId')
                AND (SELECT count(*) FROM pilot_steps WHERE session_id=s.id)=2"
                )?
                .exists([])?
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn failed_download_log_does_not_publish_an_unattributed_search_result() {
        let db = Database::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let job = pending(&db, true);
        db.with_connection(|db| {
            db.execute_batch(
                "CREATE TEMP TRIGGER refuse_receipt BEFORE INSERT ON pilot_documents
             BEGIN SELECT RAISE(ABORT,'receipt unavailable'); END;",
            )
        })
        .unwrap();
        let save = || {
            let page = crate::runtime::pdf::PdfTextChunk {
                page: 1,
                text: "Filing review".into(),
                bbox: crate::contracts::BBox {
                    x1: 0.,
                    y1: 0.,
                    x2: 1.,
                    y2: 1.,
                },
            };
            insert_file(
                &db,
                tmp.path(),
                "new.pdf",
                b"%PDF-example",
                None,
                ImportSource::Pilot(&job),
                Some((1, vec![page])),
            )
        };
        assert!(save().is_err());
        db.with_connection(|db| {
            for table in [
                "documents",
                "chunks",
                "library_files",
                "pilot_documents",
                "pilot_steps",
            ] {
                assert!(!db.prepare(&format!("SELECT 1 FROM {table}"))?.exists([])?);
            }
            assert!(
                db.prepare("SELECT 1 FROM pilot_sessions WHERE phase='importing'")?
                    .exists([])?
            );
            db.execute_batch("DROP TRIGGER refuse_receipt")
        })
        .unwrap();
        let saved = save().unwrap();
        assert!(!saved.existing);
        db.with_connection(|db| {
            assert!(
                db.prepare(
                    "SELECT 1 FROM pilot_documents p JOIN pilot_sessions s ON p.session_id=s.id
                JOIN library_files f ON f.document_id=p.document_id
                JOIN chunks c ON c.document_id=p.document_id
                WHERE p.document_id=?1 AND f.origin='Pilot' AND s.phase='done'
                AND c.text='Filing review'"
                )?
                .exists([&saved.id])?
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn duplicate_pdf_must_still_be_readable_and_keeps_its_original_title() {
        let db = Database::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let job = pending(&db, true);
        let path = tmp.path().join("my.pdf");
        db.with_connection(|db|{
            db.execute("INSERT INTO documents(id,source,relative_path,content_hash) VALUES('existing','local','my.pdf','sha256:'||?1)",[&job.hash])?;
            db.execute_batch("INSERT INTO library_files(document_id,title,origin,collection) VALUES('existing','My title','Upload','upload')")
        }).unwrap();
        let save = || {
            insert_file(
                &db,
                tmp.path(),
                "new.pdf",
                b"%PDF-example",
                None,
                ImportSource::Pilot(&job),
                None,
            )
        };
        assert!(save().is_err());
        fs::write(&path, b"%PDF-changed").unwrap();
        assert!(save().is_err());
        fs::write(&path, b"%PDF-example").unwrap();
        assert!(save().unwrap().existing);
        assert!(save().is_err());
        db.with_connection(|db|{
            assert!(db.prepare("SELECT 1 FROM library_files f JOIN pilot_documents p ON f.document_id=p.document_id
                WHERE title='My title' AND f.origin='Upload' AND p.session_id=?1")?.exists([&job.session])?);
            Ok(())
        }).unwrap();
    }

    #[test]
    fn restart_consumes_abandoned_approvals_without_restarting_queued_jobs() {
        let db = Database::open_in_memory().unwrap();
        let job = pending(&db, true);
        db.with_connection(|db| {
            db.execute_batch(
                "INSERT INTO pilot_sessions(id,goal,url,phase,plan)
            VALUES('later','Read','','queued','[]')",
            )
        })
        .unwrap();
        recover(&db).unwrap();
        recover(&db).unwrap();
        db.with_connection(|db| {
            assert!(
                db.prepare(
                    "SELECT 1 FROM pilot_approvals a JOIN pilot_sessions s ON s.id=a.session_id
                WHERE s.id=?1 AND a.consumed=1 AND s.phase='stopped'
                AND (SELECT count(*) FROM pilot_steps WHERE session_id=s.id)=1"
                )?
                .exists([&job.session])?
            );
            assert!(
                db.prepare("SELECT 1 FROM pilot_sessions WHERE id='later' AND phase='queued'")?
                    .exists([])?
            );
            Ok(())
        })
        .unwrap();
    }
}
