//! Export gates read canonical resolutions, including acknowledged disagreements.
use crate::{
    checks::{snapshot, suite::Scope},
    index::database::Database,
};

pub fn require_resolved(database: &Database, scope: &str) -> Result<(), String> {
    let snapshot = snapshot::load(
        database,
        &Scope {
            portfolio: scope.into(),
            periods: 40,
        },
        chrono::Utc::now(),
    )?;
    // Inspect every period, including unresolved history outside the visible window.
    let mut unresolved = database.with_connection(|connection| {
        let mut statement=connection.prepare("SELECT entity_id,model_id,period,basis,currency FROM resolved_facts WHERE method='unresolved' ORDER BY entity_id,model_id,period,basis,currency")?;
        let rows=statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)))?.collect::<Result<Vec<_>,_>>()?;
        Ok(rows.into_iter().filter(|r|snapshot.entities.contains(&r.0)).map(|r|format!("{} / {} / {} / {} / {}",r.0,r.1,r.2,r.3,r.4)).collect::<Vec<_>>())
    }).map_err(|e|e.to_string())?;
    unresolved.extend(
        snapshot
            .currency_reviews
            .iter()
            .filter(|r| super::currency_review::is_blocking(r))
            .map(|r| {
                format!(
                    "{} / {} / {}: currency reconciliation remains unresolved ({})",
                    r.entity_id, r.model_id, r.period, r.reason
                )
            }),
    );
    if unresolved.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Export blocked by unresolved facts: {}. Select a cited claim and record a decision before exporting these figures.",
            unresolved.join("; ")
        ))
    }
}
