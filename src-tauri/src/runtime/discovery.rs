//! Workspace discovery is deterministic and works without inference or network access.
use crate::{
    contracts::{DiscoveryKind, ResearchCompany, ResearchCompanyPage},
    index::database::Database,
};
use rusqlite::params;

pub fn companies(
    database: &Database,
    search: &str,
    offset: u32,
    limit: u32,
) -> Result<ResearchCompanyPage, String> {
    if search.chars().count() > 160 {
        return Err("Company search is limited to 160 characters".into());
    }
    let limit = limit.clamp(1, 100);
    database.with_connection(|connection| {
        const FROM: &str = "FROM entities entity
            LEFT JOIN (SELECT company_id,MAX(fetched_at) checked_at FROM workspace_facts GROUP BY company_id) local
              ON local.company_id=entity.id
            WHERE entity.kind='company' AND entity.in_portfolio=1";
        const FILTER: &str = " AND (?1=''
            OR instr(lower(entity.canonical_name),lower(?1))>0
            OR EXISTS(SELECT 1 FROM json_each(entity.aliases) WHERE instr(lower(value),lower(?1))>0)
            OR EXISTS(
                SELECT 1 FROM json_each(CASE WHEN json_valid(entity.external_ids)
                    THEN entity.external_ids ELSE '{}' END)
                WHERE key IN ('ticker', 'symbol', 'tadawul_symbol', 'name_ar')
                  AND instr(lower(value),lower(?1))>0
            ))";
        let (total, cached) = connection.query_row(&format!("SELECT count(*),COALESCE(sum(local.company_id IS NOT NULL),0) {FROM}"), [], |row| Ok((row.get(0)?,row.get(1)?)))?;
        let matched = connection.query_row(&format!("SELECT count(*) {FROM} {FILTER}"), [search.trim()], |row| row.get(0))?;
        let mut statement = connection.prepare(&format!("SELECT entity.id,entity.canonical_name,local.company_id IS NOT NULL,'local',local.checked_at {FROM} {FILTER} ORDER BY entity.canonical_name COLLATE NOCASE,entity.id LIMIT ?2 OFFSET ?3"))?;
        let companies = statement.query_map(params![search.trim(),limit,offset], |row| Ok(ResearchCompany { id: row.get(0)?,name: row.get(1)?,cached: row.get(2)?,status: row.get(3)?,checked_at: row.get(4)? }))?.collect::<Result<Vec<_>,_>>()?;
        Ok(ResearchCompanyPage {total,cached,matched,offset,limit,companies})
    }).map_err(|error| error.to_string())
}

pub fn reply(
    database: &Database,
    reference: Option<&Database>,
    portfolio_error: Option<&str>,
    kind: DiscoveryKind,
) -> Result<String, String> {
    match kind {
        DiscoveryKind::Companies => {
            if let Some(error) = portfolio_error {
                return Ok(format!(
                    "The company catalog is temporarily unavailable because the local workspace could not be opened. Your saved data has been preserved.\n\nDetails: {error}\n\nPublic source discovery remains available in Sources."
                ));
            }
            let page = companies(database, "", 0, 20)?;
            if page.total == 0 {
                return Ok("Your local company catalog is empty. Import a workbook to start. You can also research companies through enabled public sources.".into());
            }
            Ok(format!(
                "{} companies are in your research catalog. {} have locally stored financial facts.\n\nSearch or select a company below to start researching it.",
                page.total, page.cached
            ))
        }
        DiscoveryKind::Sources => {
            let Some(reference) = reference else {
                return Ok("The public reference store is unavailable. Open Sources to review its status; your portfolio data remains independent.".into());
            };
            let sources = crate::opendata::list_sources(reference)?;
            let offline = crate::opendata::offline(reference)?;
            let rows = sources
                .into_iter()
                .map(|source| {
                    format!(
                        "- **{}** — {}. {}",
                        source.title,
                        source.capability,
                        if !source.enabled {
                            "Disabled"
                        } else if offline {
                            "Offline: cached data only"
                        } else {
                            "Enabled"
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(format!(
                "These public sources are configured in {}. Some companies may have no cached data.\n\n{rows}\n\nOpen Sources to inspect coverage, recent fetches, and settings.",
                crate::brand::NAME
            ))
        }
        DiscoveryKind::Capabilities => {
            let skills = crate::skills::list();
            let rows = skills
                .into_iter()
                .map(|skill| {
                    format!(
                        "- **{}** (`/{}`) — {}",
                        skill.title, skill.id, skill.description
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(format!(
                "You can ask financial concepts, browse available companies and sources, or research company evidence with citations. These workflows are available:\n\n{rows}\n\nStart by asking which companies are available, or name a company and what you want to investigate."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn company_picker_finds_watchlist_symbols_and_localized_names() {
        let db = Database::open_in_memory().unwrap();
        db.with_connection(|c| c.execute_batch(
            r#"INSERT INTO entities(id,kind,canonical_name,external_ids,in_portfolio) VALUES
               ('a','company','Example Holdings','{"tadawul_symbol":"SAMPLE-EX","name_ar":"مثال القابضة"}',1),
               ('b','company','Example Glass','{"ticker":"2025"}',1);"#,
        )).unwrap();
        for term in ["sample-ex", "القابضة"] {
            let page = companies(&db, term, 0, 8).unwrap();
            assert_eq!(page.matched, 1);
            assert_eq!(page.companies[0].name, "Example Holdings");
        }
        let names =
            |input: &str| super::super::resolve_turn::catalogue_matches(&db, input).unwrap();
        assert_eq!(
            names("Revenue for @sample-ex in 2025?"),
            ["Example Holdings"]
        );
        assert_eq!(names("Revenue for @2025?"), ["Example Glass"]);
        assert_eq!(names("إيرادات مثال القابضة"), ["Example Holdings"]);
        assert!(names("Revenue for name@sample-ex in 2025").is_empty());
    }

    #[test]
    fn catalog_includes_local_companies_and_searches_aliases_without_inference() {
        let db = Database::open_in_memory().unwrap();
        db.with_connection(|c| { c.execute_batch("INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio) VALUES('a','company','Example Holdings','[\"EXH\"]',1);") }).unwrap();
        let page = companies(&db, "exh", 0, 20).unwrap();
        assert_eq!((page.total, page.matched, page.cached), (1, 1, 0));
        assert!(!page.companies[0].cached);
        assert!(companies(&db, "exh", 1, 20).unwrap().companies.is_empty());
        assert_eq!(companies(&db, "missing", 0, 20).unwrap().matched, 0);
    }
}
