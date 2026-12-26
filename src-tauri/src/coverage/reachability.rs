use rusqlite::{OptionalExtension, params};

use crate::index::database::Database;

use super::{HostReachability, HostState};

pub fn get(database: &Database, host: &str) -> Result<Option<HostReachability>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT host,state,evidence,first_seen_at,last_checked_at,network_hint,consecutive_timeouts
                     FROM host_reachability WHERE host=?1 COLLATE NOCASE",
                    [host],
                    |row| {
                        Ok(HostReachability {
                            host: row.get(0)?,
                            state: state_from_db(&row.get::<_, String>(1)?),
                            evidence: row.get(2)?,
                            first_seen_at: row.get(3)?,
                            last_checked_at: row.get(4)?,
                            network_hint: row.get(5)?,
                            consecutive_timeouts: row.get::<_, i64>(6)?.max(0) as u32,
                        })
                    },
                )
                .optional()
        })
        .map_err(|error| error.to_string())
}

pub fn list(database: &Database) -> Result<Vec<HostReachability>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT host,state,evidence,first_seen_at,last_checked_at,network_hint,consecutive_timeouts
                 FROM host_reachability ORDER BY state,host COLLATE NOCASE",
            )?;
            statement
                .query_map([], |row| {
                    Ok(HostReachability {
                        host: row.get(0)?,
                        state: state_from_db(&row.get::<_, String>(1)?),
                        evidence: row.get(2)?,
                        first_seen_at: row.get(3)?,
                        last_checked_at: row.get(4)?,
                        network_hint: row.get(5)?,
                        consecutive_timeouts: row.get::<_, i64>(6)?.max(0) as u32,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn record_state(
    database: &Database,
    host: &str,
    state: HostState,
    evidence: &str,
    checked_at: &str,
    network_hint: Option<&str>,
) -> Result<HostReachability, String> {
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO host_reachability(host,state,evidence,first_seen_at,last_checked_at,network_hint,consecutive_timeouts,last_timeout_launch)
                 VALUES(?1,?2,?3,?4,?4,?5,0,NULL)
                 ON CONFLICT(host) DO UPDATE SET state=excluded.state,evidence=excluded.evidence,
                   last_checked_at=excluded.last_checked_at,network_hint=excluded.network_hint,
                   consecutive_timeouts=0,last_timeout_launch=NULL",
                params![host, state_db(state), evidence, checked_at, network_hint],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    get(database, host)?.ok_or_else(|| "reachability update disappeared".into())
}

pub fn record_timeout(
    database: &Database,
    host: &str,
    dns_resolved: bool,
    evidence: &str,
    checked_at: &str,
    launch_id: &str,
) -> Result<HostReachability, String> {
    database
        .with_connection(|connection| {
            let prior = connection
                .query_row(
                    "SELECT consecutive_timeouts,last_timeout_launch FROM host_reachability WHERE host=?1 COLLATE NOCASE",
                    [host],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?)),
                )
                .optional()?;
            let (prior_count, last_launch) = prior.unwrap_or((0, None));
            let count = if last_launch.as_deref() == Some(launch_id) {
                prior_count
            } else {
                prior_count.saturating_add(1)
            };
            let state = if !dns_resolved {
                HostState::DnsFail
            } else if count >= 2 {
                HostState::GeoFenced
            } else {
                HostState::Unknown
            };
            connection.execute(
                "INSERT INTO host_reachability(host,state,evidence,first_seen_at,last_checked_at,network_hint,consecutive_timeouts,last_timeout_launch)
                 VALUES(?1,?2,?3,?4,?4,?5,?6,?7)
                 ON CONFLICT(host) DO UPDATE SET state=excluded.state,evidence=excluded.evidence,
                   last_checked_at=excluded.last_checked_at,network_hint=excluded.network_hint,
                   consecutive_timeouts=excluded.consecutive_timeouts,last_timeout_launch=excluded.last_timeout_launch",
                params![
                    host,
                    state_db(state),
                    evidence,
                    checked_at,
                    dns_resolved.then_some("outside KSA?"),
                    count,
                    launch_id,
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    get(database, host)?.ok_or_else(|| "timeout observation disappeared".into())
}

pub fn user_message(state: HostState, arabic: bool) -> (&'static str, &'static [&'static str]) {
    match (state, arabic) {
        (HostState::GeoFenced, false) => (
            "This site didn't respond from your network. It may only answer from inside Saudi Arabia.",
            &["Import a file", "Open the official page"],
        ),
        (HostState::GeoFenced, true) => (
            "لم يستجب هذا الموقع من شبكتك، وقد لا يتاح إلا من داخل المملكة.",
            &["استيراد ملف", "فتح الصفحة الرسمية"],
        ),
        (HostState::Challenge | HostState::Waf403, false) => (
            "This site blocks automated downloads. Download the file in your browser and drop it here.",
            &["Open in browser", "Import a file"],
        ),
        (HostState::Challenge | HostState::Waf403, true) => (
            "يمنع هذا الموقع التنزيل الآلي. نزّل الملف من المتصفح ثم أفلته هنا.",
            &["فتح في المتصفح", "استيراد ملف"],
        ),
        (HostState::RobotsBlocked, false) => (
            "This site asks automated tools not to read this section.",
            &["Import a file"],
        ),
        (HostState::RobotsBlocked, true) => (
            "يطلب هذا الموقع من الأدوات الآلية عدم قراءة هذا القسم.",
            &["استيراد ملف"],
        ),
        (HostState::RateLimited, false) => (concat!("Busy right now. ", crate::brand::product_name!(), " will try again later."), &[]),
        (HostState::RateLimited, true) => ("الموقع مشغول الآن. ستحاول لمحة لاحقاً.", &[]),
        _ => (
            "Source status is available in the Data Library.",
            &["Open the official page"],
        ),
    }
}

fn state_db(state: HostState) -> &'static str {
    match state {
        HostState::Reachable => "reachable",
        HostState::GeoFenced => "geo_fenced",
        HostState::Challenge => "challenge",
        HostState::Waf403 => "waf_403",
        HostState::RobotsBlocked => "robots_blocked",
        HostState::RateLimited => "rate_limited",
        HostState::DnsFail => "dns_fail",
        HostState::TlsFail => "tls_fail",
        HostState::Unknown => "unknown",
    }
}

pub fn state_from_db(value: &str) -> HostState {
    match value {
        "reachable" => HostState::Reachable,
        "geo_fenced" => HostState::GeoFenced,
        "challenge" => HostState::Challenge,
        "waf_403" => HostState::Waf403,
        "robots_blocked" => HostState::RobotsBlocked,
        "rate_limited" => HostState::RateLimited,
        "dns_fail" => HostState::DnsFail,
        "tls_fail" => HostState::TlsFail,
        _ => HostState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geo_fenced_requires_two_distinct_launches() {
        let database = Database::open_reference_in_memory().unwrap();
        let first = record_timeout(
            &database,
            "geo.example",
            true,
            "timeout",
            "2026-10-05",
            "launch-a",
        )
        .unwrap();
        assert_eq!(first.state, HostState::Unknown);
        let duplicate = record_timeout(
            &database,
            "geo.example",
            true,
            "timeout",
            "2026-10-05",
            "launch-a",
        )
        .unwrap();
        assert_eq!(duplicate.consecutive_timeouts, 1);
        let second = record_timeout(
            &database,
            "geo.example",
            true,
            "timeout twice",
            "2026-10-06",
            "launch-b",
        )
        .unwrap();
        assert_eq!(second.state, HostState::GeoFenced);
        assert_eq!(second.consecutive_timeouts, 2);
        assert!(
            user_message(second.state, false)
                .1
                .contains(&"Import a file")
        );
    }
}
