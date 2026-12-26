//! Explicit live connector smoke check. Uses independent in-memory stores only;
//! no portfolio, inference, user files or persisted settings.
use nikti_lib::{
    contracts::Verdict,
    index::database::Database,
    models::{
        reference_links::{self, ReferenceLinkInput},
        store,
    },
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
        start_date: None,
        end_date: None,
        entity: Some("LEI:HWUPKR0MPOU8FGXBT394".into()),
        force_refresh: true,
        offline: false,
    };
    let live = sync::run_source(
        &reference,
        &http,
        "gleif",
        &query,
        &CancellationToken::new(),
    )
    .await?;
    if live.check.verdict != Verdict::Confirmed {
        return Err(format!(
            "Live GLEIF unavailable: {:?}",
            live.check.not_checked_reason
        )
        .into());
    }
    let claims = reference.with_connection(|c| store::claims(c))?;
    let children = claims
        .iter()
        .filter(|c| c.model_id == "entity.parent")
        .count();
    println!(
        "Live GLEIF: {} cited claims, {children} direct accounting children, all pages verified",
        live.claim_count
    );
    let private = Database::open_in_memory()?;
    private.with_connection(|c|c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('smoke-parent','company','Synthetic parent',1),('smoke-child','company','Synthetic child',1)",[]))?;
    for (public_id, entity_id) in [
        ("LEI:HWUPKR0MPOU8FGXBT394", "smoke-parent"),
        ("LEI:2549008YU9EOMHFUA249", "smoke-child"),
    ] {
        reference_links::decide(
            &private,
            &reference,
            ReferenceLinkInput {
                public_id: public_id.into(),
                entity_id: entity_id.into(),
                reason: "Explicit in-memory smoke-test identity".into(),
            },
            "smoke-test",
        )?;
    }
    let count:u32=private.with_connection(|c|c.query_row("SELECT COUNT(*) FROM edges WHERE src='smoke-child' AND dst='smoke-parent' AND kind='entity.parent'",[],|r|r.get(0)))?;
    if count != 1 {
        return Err("Expected one mapped private accounting parent edge".into());
    }
    query.offline = true;
    query.force_refresh = false;
    let offline = sync::run_source(
        &reference,
        &http,
        "gleif",
        &query,
        &CancellationToken::new(),
    )
    .await?;
    if offline.check.verdict != Verdict::NotChecked
        || offline.claim_count != live.claim_count
        || !offline.cache_hit
    {
        return Err("Offline replay lost evidence or freshness disclosure".into());
    }
    println!(
        "Private identity mapping: verified; offline replay: {} cited claims retained with NotChecked freshness",
        offline.claim_count
    );
    Ok(())
}
