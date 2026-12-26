//! Explicit opt-in live check; only public currency codes and dates are sent.
use nikti_lib::{
    index::database::Database,
    sources::{connector::SourceQuery, http::HttpClient, sync},
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Arc::new(Database::open_reference_in_memory()?);
    nikti_lib::opendata::set_offline(&db, false)?;
    let http = HttpClient::new(db.clone())?;
    let mut query = SourceQuery {
        entity: Some("USD,GBP".into()),
        start_date: Some("2026-04-01".into()),
        end_date: Some("2026-04-08".into()),
        force_refresh: true,
        offline: false,
    };
    let result = sync::run_source(&db, &http, "ecb_fx", &query, &CancellationToken::new()).await?;
    if result.claim_count != 8 || result.check.not_checked_reason.is_some() {
        return Err(std::io::Error::other(format!(
            "Live history unavailable: {:?}",
            result.check.not_checked_reason
        ))
        .into());
    }
    println!(
        "Live ECB historical API: eight cited daily observations; all requested publication days verified"
    );
    query.offline = true;
    query.force_refresh = false;
    let replay = sync::run_source(&db, &http, "ecb_fx", &query, &CancellationToken::new()).await?;
    if replay.claim_count != 8
        || !replay.cache_hit
        || replay.check.verdict != nikti_lib::contracts::Verdict::NotChecked
    {
        return Err(std::io::Error::other("Offline history replay failed").into());
    }
    println!("Offline replay: all eight observations retained with explicit NotChecked freshness");
    Ok(())
}
