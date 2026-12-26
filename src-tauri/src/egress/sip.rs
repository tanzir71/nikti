//! Local configuration for an existing phone line. No registration on save,
//! startup, permission changes, or opening Settings. The native transport is
//! the only intended consumer of the keychain record.
use super::{err, settings::reference};
use crate::{AppState, brand};
use keyring::Entry;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use uuid::Uuid;

pub(crate) mod audit;
const OWNER: &str = "calls.sip";
const STORE_ERROR: &str =
    "The operating system could not save the line. Check the system keychain.";
const STALE: &str = "The saved phone line changed. Reopen Calls in Settings.";
static CHANGE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// No Debug or command return type for the secret fields. Only the host must
// also appear in the network allowlist. A port is stored with the credentials.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    server: String,
    port: u16,
    user: String,
    password: String,
}

fn hostname(input: &str) -> Result<String, String> {
    const INVALID: &str = "Enter the SIP server hostname only. Put the port in its own field.";
    let name = input.trim().to_ascii_lowercase();
    if let Ok(ip) = name.parse::<std::net::IpAddr>() {
        if ip.is_unspecified() || ip.is_multicast() {
            return Err(INVALID.into());
        }
        return Ok(ip.to_string());
    }
    // Do not interpret URI schemes, inline credentials, paths, escape
    // sequences or shorthand numeric addresses as carrier hosts.
    if name.len() > 253
        || !name.contains('.')
        || name.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        || !matches!(url::Host::parse(&name),Ok(url::Host::Domain(ref canonical)) if canonical==&name)
    {
        return Err(INVALID.into());
    }
    Ok(name)
}

impl Credentials {
    fn normalize(&mut self) -> Result<(), String> {
        self.server = hostname(&self.server)?;
        if self.port == 0
            || self.user.trim() != self.user
            || self.user.is_empty()
            || self.user.len() > 160
            || self.user.chars().any(char::is_control)
            || self.password.is_empty()
            || self.password.len() > 512
            || self.password.chars().any(char::is_control)
        {
            return Err("Enter a valid port, SIP user and password.".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct Status {
    host: String,
    enabled: bool,
}

pub(crate) fn configured() -> Result<Option<Status>, String> {
    reference()?.with_connection(|db| status(db)).map_err(err)
}

pub(super) fn status(db: &Connection) -> rusqlite::Result<Option<Status>> {
    db.query_row(
        "SELECT a.host,a.enabled FROM egress_allowlist a
        JOIN source_keys k ON k.owner=a.owner WHERE a.owner=?1 AND a.kind='sip'",
        [OWNER],
        |r| {
            Ok(Status {
                host: r.get(0)?,
                enabled: r.get(1)?,
            })
        },
    )
    .optional()
}

fn entry(handle: &str) -> Result<Entry, String> {
    let id = Uuid::parse_str(handle).map_err(|_| STALE)?;
    Entry::new(&format!("{}.sip", brand::BUNDLE_ID), &id.to_string())
        .map_err(|_| STORE_ERROR.into())
}

fn install(db: &mut Connection, host: &str, handle: &str) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO source_keys(owner,handle) VALUES(?1,?2)",
        [OWNER, handle],
    )?;
    tx.execute(
        "INSERT INTO egress_allowlist(host,kind,owner,enabled) VALUES(?1,'sip',?2,0)",
        [host, OWNER],
    )?;
    tx.commit()
}

fn save(line: Credentials) -> Result<(), String> {
    let id = Uuid::new_v4().to_string();
    let item = entry(&id)?;
    let data = serde_json::to_string(&line).map_err(|_| STORE_ERROR)?;
    if data.encode_utf16().count() > 1200 {
        return Err("These line details are too long for the system keychain.".into());
    }
    item.set_password(&data).map_err(|_| STORE_ERROR)?;
    if reference()?
        .with_connection(|db| install(db, &line.server, &id))
        .is_err()
    {
        if item.delete_credential().is_err() {
            return Err(format!(
                "The line was not linked. Remove unused entry {id} under {}.sip from the system keychain.",
                brand::BUNDLE_ID
            ));
        }
        return Err("Could not save the line reference. Open Calls again.".into());
    }
    Ok(())
}

fn permission(db: &Connection, host: &str, enable: bool) -> rusqlite::Result<()> {
    if db.execute("UPDATE egress_allowlist SET enabled=?1
           WHERE kind='sip' AND owner=?2 AND host=?3 AND EXISTS(SELECT 1 FROM source_keys WHERE owner=?2)",
        params![enable,OWNER,host])?!=1{
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

fn forget(host: &str) -> Result<(), String> {
    let db = reference()?;
    // Revoke before opening the keychain. A locked keychain leaves the
    // reference available for retry, with its network permission off.
    let handle = db
        .with_connection(|conn| {
            permission(conn, host, false)?;
            conn.query_row(
                "SELECT handle FROM source_keys WHERE owner=?1",
                [OWNER],
                |r| r.get::<_, String>(0),
            )
        })
        .map_err(|_| STALE)?;
    match entry(&handle)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => (),
        Err(_) => {
            return Err(
                "Permission removed. Unlock the keychain and retry removing the line.".into(),
            );
        }
    }
    db.with_connection(|conn| {
        let tx = conn.transaction()?;
        if tx.execute(
            "DELETE FROM source_keys WHERE owner=?1 AND handle=?2",
            [OWNER, &handle],
        )? != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.execute(
            "DELETE FROM egress_allowlist WHERE owner=?1 AND kind='sip'",
            [OWNER],
        )?;
        tx.commit()
    })
    .map_err(|_| "The credentials were removed. Retry to clear the local reference.".to_owned())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum Change {
    Save { line: Credentials },
    Enable { host: String },
    Disable { host: String },
    Remove { host: String },
}

#[tauri::command]
pub async fn sip_line(
    window: WebviewWindow,
    state: State<'_, AppState>,
    change: Change,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to Calls in Settings.".into());
    }
    let _guard = CHANGE
        .try_lock()
        .map_err(|_| "Wait for the current phone line change.")?;
    let mut change = change;
    let previous = reference()?.with_connection(|db| status(db)).map_err(err)?;
    let confirmation = match &mut change {
        Change::Save { line } if previous.is_none() => {
            line.normalize()?;
            Some((
                "Save line",
                format!(
                    "Save the SIP line for {} in the system keychain?\n\nThe host will appear in Network with permission off. This does not register the line or approve a call.",
                    line.server
                ),
            ))
        }
        Change::Enable { host }
            if previous
                .as_ref()
                .is_some_and(|v| v.host == *host && !v.enabled) =>
        {
            Some((
                "Allow host",
                format!(
                    "Allow {host} as the carrier for this line?\n\nThis changes the SIP allowlist only. It does not register the line or approve a call."
                ),
            ))
        }
        Change::Remove { host } if previous.as_ref().is_some_and(|v| v.host == *host) => Some((
            "Remove line",
            format!(
                "Remove the line for {host} from the keychain and revoke its network permission? Plans, recordings and blocked numbers stay on this device."
            ),
        )),
        Change::Disable { host } if previous.as_ref().is_some_and(|v| v.host == *host) => None,
        _ => return Err(STALE.into()),
    };
    if let Some((action, message)) = confirmation {
        let ok = tauri::async_runtime::spawn_blocking(move || {
            window
                .dialog()
                .message(message)
                .parent(&window)
                .title("SIP phone line")
                .buttons(MessageDialogButtons::OkCancelCustom(
                    action.into(),
                    "Cancel".into(),
                ))
                .blocking_show()
        })
        .await
        .map_err(err)?;
        if !ok {
            return Ok(());
        }
    }
    state.require_primary_workspace()?;
    tauri::async_runtime::spawn_blocking(move || match change {
        Change::Save { line } => save(line),
        Change::Remove { host } => forget(&host),
        Change::Enable { host } => reference()?
            .with_connection(|db| permission(db, &host, true))
            .map_err(|_| STALE.into()),
        Change::Disable { host } => reference()?
            .with_connection(|db| permission(db, &host, false))
            .map_err(|_| STALE.into()),
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_only_a_host_and_a_separate_port() {
        assert_eq!(hostname(" SIP.Example.org ").unwrap(), "sip.example.org");
        assert_eq!(hostname("192.0.2.25").unwrap(), "192.0.2.25");
        assert_eq!(hostname("2001:db8::15").unwrap(), "2001:db8::15");
        for bad in [
            "sip:agent@provider.example",
            "sip.example.org:5060",
            "a.example/x",
            "user@b.example",
            "sip://c.example",
            "a.example?secret=1",
            "a.example#t",
            "127.1",
            "x.example\nx.example",
            "a..b",
            "*",
            "a.example.",
            "::",
            "224.0.0.1",
            "-a.b",
        ] {
            assert!(hostname(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn saving_a_line_is_not_network_consent() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../../migrations/0002_reference.sql"))
            .unwrap();
        db.execute_batch(include_str!("../../migrations/0004_reference.sql"))
            .unwrap();
        let host = "sip.example.org";
        install(&mut db, host, &Uuid::new_v4().to_string()).unwrap();
        assert!(!status(&db).unwrap().unwrap().enabled);
        assert!(permission(&db, "old.example.org", true).is_err());
        permission(&db, host, true).unwrap();
        assert!(status(&db).unwrap().unwrap().enabled);
        permission(&db, host, false).unwrap();
        assert!(!status(&db).unwrap().unwrap().enabled);
        assert!(
            install(
                &mut db,
                "different.example.org",
                &Uuid::new_v4().to_string()
            )
            .is_err()
        );
        let serialized = serde_json::to_value(status(&db).unwrap()).unwrap();
        assert_eq!(serialized, serde_json::json!({"enabled":false,"host":host}));
    }
}
