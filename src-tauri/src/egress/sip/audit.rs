//! A native transport needs an audit row before signalling. No page command
//! can open a session or supply a host, result, or measured duration.
use super::{OWNER, STALE, err, hostname, reference};
use crate::{contracts::WorkspaceId, egress::GATE};
use rusqlite::{Connection, OptionalExtension, params};
use std::time::Instant;
use uuid::Uuid;

pub(crate) struct Line {
    host: String,
    handle: String,
}
#[derive(Clone, Copy)]
enum Purpose {
    Registration,
    Call,
}
impl Purpose {
    fn reason(self) -> &'static str {
        match self {
            Self::Registration => "Line registration",
            Self::Call => "Phone call",
        }
    }
}
fn primary() -> bool {
    GATE.get()
        .is_some_and(|gate| gate.workspace.active_workspace() == WorkspaceId::Primary)
}

impl Line {
    pub(crate) fn selected() -> Result<Self, String> {
        if !primary() {
            return Err("Return to your workspace first.".into());
        }
        let line = reference()?
            .with_connection(|db| {
                db.query_row(
            "SELECT a.host,k.handle FROM egress_allowlist a JOIN source_keys k ON k.owner=a.owner
             WHERE a.kind='sip' AND a.owner=?1",
             [OWNER],|r|Ok(Self{host:r.get(0)?,handle:r.get(1)?})
        ).optional()
            })
            .map_err(err)?
            .ok_or("Set up your phone line in Settings.")?;
        if hostname(&line.host)? != line.host || Uuid::parse_str(&line.handle).is_err() {
            return Err(STALE.into());
        }
        Ok(line)
    }

    fn restriction(
        &self,
        db: &Connection,
        primary: bool,
    ) -> rusqlite::Result<Option<&'static str>> {
        if !primary {
            return Ok(Some("Sample workspace"));
        }
        let setting = |key: &str, value: &str| {
            db.prepare("SELECT 1 FROM open_data_settings WHERE key=?1 AND value=?2")?
                .exists([key, value])
        };
        if !setting("setup_complete", "true")? {
            return Ok(Some("Finish first run"));
        }
        if !setting("offline", "false")? {
            return Ok(Some("Offline mode"));
        }
        let permitted = db
            .prepare(
                "SELECT 1 FROM egress_allowlist a JOIN source_keys k ON k.owner=a.owner
             WHERE a.kind='sip' AND a.owner=?1 AND a.host=?2 AND a.enabled=1 AND k.handle=?3",
            )?
            .exists(params![OWNER, self.host, self.handle])?;
        Ok((!permitted).then_some("Line changed or disabled"))
    }

    fn record(
        &self,
        db: &mut Connection,
        primary: bool,
        purpose: Purpose,
        id: &str,
    ) -> rusqlite::Result<Option<&'static str>> {
        let tx = db.transaction()?;
        let blocked = self.restriction(&tx, primary)?;
        tx.execute(
            "INSERT INTO network_log(id,requested_at,host,kind,tier,reason,bytes_sent,blocked_reason)
            VALUES(?1,unixepoch(),?2,'sip','carrier',?3,0,?4)",
            params![id,self.host,purpose.reason(),blocked])?;
        tx.commit()?;
        Ok(blocked)
    }
    fn open(self, purpose: Purpose) -> Result<Attempt, String> {
        let id = Uuid::new_v4().to_string();
        let blocked = reference()?
            .with_connection(|db| self.record(db, primary(), purpose, &id))
            .map_err(err)?;
        if let Some(reason) = blocked {
            return Err(reason.into());
        }
        Ok(Attempt {
            line: self,
            id,
            began: None,
            closed: false,
        })
    }

    // Registration never grants permission for a call.
    pub(crate) fn registration(self) -> Result<Attempt, String> {
        self.open(Purpose::Registration)?.start()
    }
    // The one-use approval transaction runs only after network permission.
    // A failed approval leaves a blocked entry and no active carrier session.
    pub(crate) fn call<T>(
        self,
        approve: impl FnOnce() -> Result<T, String>,
    ) -> Result<(T, Attempt), String> {
        let mut pending = self.open(Purpose::Call)?;
        let approved = approve()?;
        pending.began = Some(Instant::now());
        Ok((approved, pending))
    }
}

pub(crate) struct Attempt {
    line: Line,
    id: String,
    began: Option<Instant>,
    closed: bool,
}
impl Attempt {
    fn start(mut self) -> Result<Self, String> {
        self.check()?;
        self.began = Some(Instant::now());
        Ok(self)
    }
    // Recheck before connecting and on the transport's independent timer.
    // Do not continue after switching workspaces or replacing a saved line.
    pub(crate) fn check(&self) -> Result<(), String> {
        let reason = reference()?
            .with_connection(|db| self.line.restriction(db, primary()))
            .map_err(err)?;
        if let Some(reason) = reason {
            return Err(reason.into());
        }
        Ok(())
    }
    fn store(&mut self, status: u16) -> Result<(), String> {
        let ms = self
            .began
            .map(|start| i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX));
        let code = if (100..=699).contains(&status) {
            status
        } else {
            0
        };
        let changed = reference()?
            .with_connection(|db| self.update(db, ms, code))
            .map_err(err)?;
        if changed != 1 {
            return Err("Could not update the carrier log.".into());
        }
        self.closed = true;
        Ok(())
    }
    fn update(&self, db: &Connection, ms: Option<i64>, code: u16) -> rusqlite::Result<usize> {
        db.execute(
            "UPDATE network_log SET duration_ms=?2, status=CASE WHEN ?2 IS NOT NULL THEN ?3 END,
             blocked_reason=CASE WHEN ?2 IS NULL THEN 'Call or line permission unavailable' END
             WHERE id=?1 AND kind='sip' AND duration_ms IS NULL AND blocked_reason IS NULL",
            params![self.id, ms, code],
        )
    }
    pub(crate) fn finish(mut self, sip_status: u16) -> Result<(), String> {
        self.store(sip_status)
    }
}
impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.store(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::sip::{install, permission};

    fn fixture() -> (Connection, Line) {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../../../migrations/0002_reference.sql"))
            .unwrap();
        db.execute_batch(include_str!("../../../migrations/0004_reference.sql"))
            .unwrap();
        db.execute_batch(
            "INSERT INTO network_log(id,requested_at,host,kind,tier,reason,bytes_sent)
            VALUES('legacy',0,'other.example','public_data','public','Fixture',0);
            CREATE TABLE open_data_settings(key TEXT PRIMARY KEY,value TEXT);",
        )
        .unwrap();
        db.execute_batch(include_str!("../../../migrations/0007_reference.sql"))
            .unwrap();
        let line = Line {
            host: "sip.example.org".to_owned(),
            handle: Uuid::new_v4().to_string(),
        };
        install(&mut db, &line.host, &line.handle).unwrap();
        (db, line)
    }

    #[test]
    fn host_permission_is_bound_to_the_saved_line_and_online_workspace() {
        let (mut db, line) = fixture();
        assert!(
            line.record(&mut db, true, Purpose::Registration, "first")
                .unwrap()
                .is_some()
        );
        db.execute_batch(
            "INSERT INTO open_data_settings VALUES('setup_complete','true'),('offline','false');",
        )
        .unwrap();
        assert!(
            line.record(&mut db, true, Purpose::Call, "disabled")
                .unwrap()
                .is_some()
        );
        permission(&db, &line.host, true).unwrap();
        assert!(line.restriction(&db, true).unwrap().is_none());
        assert!(line.restriction(&db, false).unwrap().is_some());
        db.execute(
            "UPDATE open_data_settings SET value='true' WHERE key='offline'",
            [],
        )
        .unwrap();
        assert!(line.restriction(&db, true).unwrap().is_some());
        db.execute(
            "UPDATE open_data_settings SET value='false' WHERE key='offline'",
            [],
        )
        .unwrap();
        db.execute(
            "UPDATE source_keys SET handle=?1",
            [Uuid::new_v4().to_string()],
        )
        .unwrap();
        assert!(line.restriction(&db, true).unwrap().is_some());
    }

    #[test]
    fn duration_is_written_once_and_is_absent_on_older_entries() {
        let (mut db, line) = fixture();
        db.execute_batch(
            "INSERT INTO open_data_settings VALUES('setup_complete','true'),('offline','false');",
        )
        .unwrap();
        permission(&db, &line.host, true).unwrap();
        assert_eq!(
            line.record(&mut db, true, Purpose::Call, "attempt")
                .unwrap(),
            None
        );
        let attempt = Attempt {
            line,
            id: "attempt".to_owned(),
            began: None,
            closed: true,
        };
        assert_eq!(attempt.update(&db, Some(2156), 200).unwrap(), 1);
        assert_eq!(attempt.update(&db, Some(5), 0).unwrap(), 0);
        let record: (String, String, i64) = db
            .query_row(
                "SELECT host,reason,duration_ms FROM network_log WHERE kind='sip' AND status=200",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            record,
            ("sip.example.org".into(), "Phone call".into(), 2156)
        );
        assert!(
            db.prepare("SELECT 1 FROM network_log WHERE id='legacy' AND duration_ms IS NULL")
                .unwrap()
                .exists([])
                .unwrap()
        );
    }
}
