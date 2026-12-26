//! Public views read only reference.sqlite. Neither auth nor portfolio data is consulted.
use super::terminal::{
    TerminalCommand, TerminalError, TerminalNextAction, TerminalOutput, public_query,
};
use crate::{index::database::Database, models::store};
use rusqlite::OptionalExtension;
use std::collections::{BTreeMap, BTreeSet};

pub fn query(
    database: &Database,
    command: &TerminalCommand,
) -> Result<TerminalOutput, TerminalError> {
    let (source, identifier) = public_query(command)
        .ok_or_else(|| TerminalError::Execution("not a public data command".into()))?;
    let scope = match command {
        TerminalCommand::Description { entity }
        | TerminalCommand::FinancialAnalysis { entity, .. }
        | TerminalCommand::Counterparties { entity } => entity,
        _ => unreachable!(),
    };
    let (all,entities,failure,resolutions)=database.with_connection(|connection| {
        let claims=store::claims(connection)?;
        let mut statement=connection.prepare("SELECT id,aliases FROM entities WHERE origin=?1 AND in_portfolio=0 ORDER BY id")?;
        let mut entities=BTreeSet::new();
        for row in statement.query_map([source],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))? {
            let (id,aliases)=row?;
            let aliases:Vec<String>=serde_json::from_str(&aliases).map_err(store::json_error)?;
            if id.eq_ignore_ascii_case(scope)||aliases.iter().any(|alias|alias.eq_ignore_ascii_case(scope))||(source=="sec_edgar"&&id.trim_start_matches("SEC:").trim_start_matches('0')==identifier.trim_start_matches("CIK").trim_start_matches('0')) {entities.insert(id);}
        }
        if source=="ecb_fx"&&identifier=="ALL" {entities.extend(claims.iter().filter(|c|c.source_id==source).map(|c|c.entity_id.clone()));}
        let failure=connection.query_row("SELECT reason FROM source_failures WHERE source_id=?1 ORDER BY observed_at DESC LIMIT 1",[source],|r|r.get::<_,String>(0)).optional()?;
        let mut statement=connection.prepare("SELECT c.id,r.method FROM fact_claims c JOIN resolved_facts r ON r.entity_id=c.entity_id AND r.model_id=c.model_id AND r.period=c.period AND r.basis=c.basis AND r.currency=c.currency WHERE c.active=1")?;
        let resolutions=statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<rusqlite::Result<BTreeMap<_,_>>>()?;
        Ok((claims,entities,failure,resolutions))
    }).map_err(|e|TerminalError::Execution(e.to_string()))?;
    let period = match command {
        TerminalCommand::FinancialAnalysis { period, .. } => period.as_deref(),
        _ => None,
    };
    let mut claims: Vec<_> = all
        .into_iter()
        .filter(|claim| {
            claim.source_id == source
                && (entities.contains(&claim.entity_id)
                    || (matches!(command, TerminalCommand::Counterparties { .. })
                        && entities.contains(&claim.value)))
        })
        .filter(|claim| match command {
            TerminalCommand::Counterparties { .. } => matches!(
                claim.model_id.as_str(),
                "entity.parent" | "entity.ultimate_parent"
            ),
            TerminalCommand::Description { .. } => claim.model_id.starts_with("entity."),
            _ => true,
        })
        .collect();
    if let Some(period) = period {
        claims.retain(|c| c.period == period);
    } else {
        // Latest observation per entity/model; preserve different durations ending
        // on the same day and every source claim instead of choosing a value.
        let mut latest = BTreeMap::new();
        for claim in &claims {
            let end = claim.period.rsplit('/').next().unwrap_or(&claim.period);
            latest
                .entry((&claim.entity_id, &claim.model_id))
                .and_modify(|last: &mut &str| *last = (*last).max(end))
                .or_insert(end);
        }
        let keep: BTreeSet<String> = claims
            .iter()
            .filter(|c| {
                latest
                    .get(&(&c.entity_id, &c.model_id))
                    .is_some_and(|end| *end == c.period.rsplit('/').next().unwrap_or(&c.period))
            })
            .map(|c| c.id.clone())
            .collect();
        claims.retain(|c| keep.contains(&c.id));
    }
    if claims.is_empty() {
        return Ok(TerminalOutput::empty(&failure.unwrap_or_else(||format!("No cached {source} records match this scope and period. Sync this public source to check for new records.")),TerminalNextAction::SyncSources));
    }
    let mut output=TerminalOutput {export_block_reason:None,column_labels:BTreeMap::new(),column_provenance: BTreeMap::new(), column_units: BTreeMap::new(),chart: None, chart_note: None,columns:["claim_id","entity","model","period","value","unit","currency","scale","basis","source","authority","as_of","resolution","provenance","coverage"].into_iter().map(str::to_owned).collect(),rows:vec![],row_citations:vec![],message:"Public source snapshots. Values are source claims; inspect reconciliation before selecting a disputed value.".into(),reason:failure.clone(),next_action:failure.as_ref().map(|_|TerminalNextAction::SyncSources)};
    for claim in claims {
        output.rows.push(BTreeMap::from([
            ("claim_id".into(), claim.id.clone()),
            ("currency".into(), claim.currency),
            (
                "scale".into(),
                claim.scale.map(|v| v.to_string()).unwrap_or_default(),
            ),
            (
                "authority".into(),
                format!("{:?}", claim.authority).to_lowercase(),
            ),
            (
                "resolution".into(),
                resolutions
                    .get(&claim.id)
                    .cloned()
                    .unwrap_or_else(|| "not_resolved".into()),
            ),
            ("entity".into(), claim.entity_id),
            ("model".into(), claim.model_id),
            ("period".into(), claim.period),
            ("value".into(), claim.value),
            ("unit".into(), claim.unit.unwrap_or_default()),
            ("basis".into(), format!("{:?}", claim.basis).to_lowercase()),
            ("source".into(), claim.source_id),
            ("as_of".into(), claim.record_as_of.to_rfc3339()),
            ("provenance".into(), "sourced".into()),
            (
                "coverage".into(),
                claim
                    .extra
                    .get("coverage_gaps")
                    .cloned()
                    .or_else(|| failure.clone())
                    .unwrap_or_default(),
            ),
        ]));
        output.row_citations.push(vec![claim.citation]);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use crate::{
        contracts::{NewThreadInput, ThreadKind},
        index::stores::Stores,
        sources::{
            connector::{self, Connector, SourceQuery},
            connectors::{
                ecb_fx::{EcbFx, URL},
                gleif::Gleif,
            },
            sync,
        },
    };
    #[test]
    fn corrupted_portfolio_still_executes_cited_public_command() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(crate::brand::DATABASE), b"corrupt").unwrap();
        let stores = Stores::open(dir.path()).unwrap();
        assert!(stores.portfolio_error.is_some());
        let reference = stores.reference.unwrap();
        let raw = connector::fixture(include_bytes!("../../fixtures/public/ecb-daily.xml"), URL);
        let query = SourceQuery {
            start_date: None,
            end_date: None,
            entity: None,
            force_refresh: false,
            offline: true,
        };
        let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
        sync::persist(
            &reference,
            &EcbFx,
            &EcbFx.plan(&query).unwrap(),
            &raw,
            &claims,
        )
        .unwrap();
        let lei = "HWUPKR0MPOU8FGXBT394";
        let gleif_query = SourceQuery {
            entity: Some(format!("LEI:{lei}")),
            ..query.clone()
        };
        let gleif_plan = Gleif.plan(&gleif_query).unwrap();
        let gleif_raw = connector::fixture(
            include_bytes!("../../fixtures/public/gleif-lei.json"),
            gleif_plan.url.as_str(),
        );
        let gleif_claims = Gleif.normalise(&gleif_raw, gleif_raw.fetched_at).unwrap();
        sync::persist(&reference, &Gleif, &gleif_plan, &gleif_raw, &gleif_claims).unwrap();
        let thread = super::super::threads::create(
            &stores.portfolio,
            NewThreadInput {
                title: "Public reference".into(),
                scope: "PUBLIC".into(),
                kind: ThreadKind::Terminal,
                period: None,
            },
        )
        .unwrap();
        let block = super::super::terminal::execute_public_and_persist(
            &stores.portfolio,
            Some(&reference),
            None,
            thread.id,
            "FX:EUR/GBP FA",
            "FX:EUR/GBP FA",
        )
        .unwrap();
        assert_eq!(block.output.rows[0]["value"], "0.85740");
        assert_eq!(block.output.rows[0]["scale"], "0");
        assert_eq!(block.output.rows[0]["resolution"], "single_source");
        assert!(!block.output.rows[0]["claim_id"].is_empty());
        assert_eq!(block.citations.len(), 1);
        let description = super::super::terminal::execute_public_and_persist(
            &stores.portfolio,
            Some(&reference),
            None,
            thread.id,
            &format!("LEI:{lei} DES"),
            &format!("LEI:{lei} DES"),
        )
        .unwrap();
        assert!(
            description
                .output
                .rows
                .iter()
                .any(|row| row["model"] == "entity.legal_name")
        );
        assert!(description.citations.len() >= 2);
        let counterparties = super::super::terminal::execute_public_and_persist(
            &stores.portfolio,
            Some(&reference),
            None,
            thread.id,
            &format!("LEI:{lei} CP"),
            &format!("LEI:{lei} CP"),
        )
        .unwrap();
        assert!(
            counterparties
                .output
                .rows
                .iter()
                .all(|row| row["model"] == "entity.parent")
        );
        assert!(!counterparties.citations.is_empty());
        super::super::terminal::pin_persisted_block(&stores.portfolio, thread.id, block.id)
            .unwrap();
        let refreshed = super::super::terminal::refresh_pinned_with_reference(
            &stores.portfolio,
            Some(&reference),
            None,
            thread.id,
        )
        .unwrap()
        .unwrap();
        assert_eq!(refreshed.block.output.rows[0]["value"], "0.85740");
        assert_eq!(
            super::super::terminal::list_blocks(&stores.portfolio, thread.id)
                .unwrap()
                .len(),
            3
        );

        assert!(
            super::super::terminal::execute_and_persist(
                &stores.portfolio,
                thread.id,
                "PRIVATE FA",
                "PRIVATE FA"
            )
            .is_err()
        );
    }
}
