//! Explicit live SEC smoke check using independent in-memory stores only.
//! No user portfolio, inference or persisted settings are used.
use nikti_lib::{
    contracts::{NewThreadInput, ThreadKind, Verdict},
    index::database::Database,
    runtime::{terminal, threads},
    sources::{connector::SourceQuery, http::HttpClient, sync},
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let reference = Arc::new(Database::open_reference_in_memory()?);
    nikti_lib::opendata::set_offline(&reference, false)?;
    let http = HttpClient::new(reference.clone())?;
    let mut query = SourceQuery {
        entity: Some("SEC:AAPL".into()),
        start_date: None,
        end_date: None,
        force_refresh: true,
        offline: false,
    };
    let live = sync::run_source(
        &reference,
        &http,
        "sec_edgar",
        &query,
        &CancellationToken::new(),
    )
    .await?;
    if live.check.verdict != Verdict::Confirmed || live.claim_count == 0 {
        return Err(format!("Live SEC unavailable: {:?}", live.check.not_checked_reason).into());
    }
    let private = Database::open_in_memory()?;
    let thread = threads::create(
        &private,
        NewThreadInput {
            title: "SEC public smoke".into(),
            kind: ThreadKind::Terminal,
            scope: "PUBLIC".into(),
            period: None,
        },
    )?;
    let command = "SEC:AAPL FA";
    let block = terminal::execute_public_and_persist(
        &private,
        Some(&reference),
        None,
        thread.id,
        command,
        command,
    )?;
    if block.output.rows.is_empty() || block.output.row_citations.iter().any(Vec::is_empty) {
        return Err("SEC terminal query lacks cited financial rows".into());
    }
    println!(
        "Live SEC: {} claims; {} cited financial rows via ticker lookup, without sign-in or portfolio",
        live.claim_count,
        block.output.rows.len()
    );
    query.offline = true;
    query.force_refresh = false;
    let offline = sync::run_source(
        &reference,
        &http,
        "sec_edgar",
        &query,
        &CancellationToken::new(),
    )
    .await?;
    if offline.check.verdict != Verdict::NotChecked
        || offline.claim_count != live.claim_count
        || !offline.cache_hit
    {
        return Err("SEC offline replay lost evidence or freshness disclosure".into());
    }
    let replay = terminal::execute_public_and_persist(
        &private,
        Some(&reference),
        None,
        thread.id,
        command,
        command,
    )?;
    if replay
        .output
        .rows
        .iter()
        .map(|r| &r["value"])
        .collect::<Vec<_>>()
        != block
            .output
            .rows
            .iter()
            .map(|r| &r["value"])
            .collect::<Vec<_>>()
        || replay.output.row_citations != block.output.row_citations
    {
        return Err("SEC offline replay changed original financial values or citations".into());
    }
    println!(
        "Offline SEC: {} claims retained; original terminal values and citations unchanged; NotChecked freshness",
        offline.claim_count
    );
    Ok(())
}
