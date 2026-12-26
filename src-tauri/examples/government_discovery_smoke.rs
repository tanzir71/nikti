//! Explicit, bounded live checks using a fresh public-only store.
use nikti_lib::{
    coverage::government, index::database::Database, sources::http::HttpClient,
};
use std::sync::Arc;
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Arc::new(Database::open_reference_in_memory()?);
    government::seed(&db)?;
    nikti_lib::opendata::set_offline(&db, false)?;
    let http = HttpClient::new(db.clone())?;
    let publishers = std::env::args().skip(1).collect::<Vec<_>>();
    let publishers = if publishers.is_empty() {
        vec!["moh".into(), "mof".into(), "sama".into(), "sidf".into()]
    } else {
        publishers
    };
    if publishers.len() > 6 {
        return Err("At most six publishers per bounded live check".into());
    }
    for publisher in publishers {
        let count = government::run_session(&db, &http, Some(&publisher), 1).await?;
        let coverage = government::coverage(&db)?;
        let status = coverage
            .publishers
            .iter()
            .find(|p| p.id == publisher)
            .ok_or("Publisher is not registered")?;
        println!(
            "{}: {} page attempted; {}; {} dataset links; {} publications; {} pending; {}",
            publisher,
            count,
            status.state,
            status.datasets,
            status.publications,
            status.pending,
            status.message.as_deref().unwrap_or("no access error")
        );
    }
    Ok(())
}
