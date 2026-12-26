//! Compile-time registry, conceptually informed by OpenBB provider/abstract/provider.py.
use super::Source;
use crate::contracts::AuthorityTier;
use rusqlite::{Connection, params};

pub const FINANCIAL_MODELS: &[&str] = &[
    "income_statement.revenue",
    "income_statement.net_income",
    "balance_sheet.receivables",
    "cash_flow.operating_cash_flow",
];
pub const ALL_FINANCIAL_MODELS: &[&str] = &[
    "income_statement.revenue",
    "income_statement.cost_of_revenue",
    "income_statement.gross_profit",
    "income_statement.research_and_development",
    "income_statement.selling_general_and_administrative",
    "income_statement.depreciation_and_amortization",
    "income_statement.other_operating_expenses",
    "income_statement.operating_expenses",
    "income_statement.operating_income",
    "income_statement.interest_income",
    "income_statement.interest_expense",
    "income_statement.other_non_operating_income",
    "income_statement.income_before_tax",
    "income_statement.income_tax_expense",
    "income_statement.net_income",
    "income_statement.net_income_common",
    "income_statement.basic_eps",
    "income_statement.diluted_eps",
    "income_statement.weighted_average_shares",
    "balance_sheet.cash_and_equivalents",
    "balance_sheet.short_term_investments",
    "balance_sheet.receivables",
    "balance_sheet.inventory",
    "balance_sheet.other_current_assets",
    "balance_sheet.current_assets",
    "balance_sheet.property_plant_equipment",
    "balance_sheet.goodwill",
    "balance_sheet.intangible_assets",
    "balance_sheet.long_term_investments",
    "balance_sheet.other_non_current_assets",
    "balance_sheet.non_current_assets",
    "balance_sheet.total_assets",
    "balance_sheet.accounts_payable",
    "balance_sheet.short_term_debt",
    "balance_sheet.current_lease_liabilities",
    "balance_sheet.other_current_liabilities",
    "balance_sheet.current_liabilities",
    "balance_sheet.long_term_debt",
    "balance_sheet.non_current_lease_liabilities",
    "balance_sheet.deferred_tax_liabilities",
    "balance_sheet.other_non_current_liabilities",
    "balance_sheet.non_current_liabilities",
    "balance_sheet.total_liabilities",
    "balance_sheet.share_capital",
    "balance_sheet.retained_earnings",
    "balance_sheet.other_equity",
    "balance_sheet.non_controlling_interest",
    "balance_sheet.total_equity",
    "balance_sheet.liabilities_and_equity",
    "cash_flow.operating_cash_flow",
    "cash_flow.investing_cash_flow",
    "cash_flow.financing_cash_flow",
    "cash_flow.depreciation_and_amortization",
    "cash_flow.share_based_compensation",
    "cash_flow.change_in_working_capital",
    "cash_flow.capital_expenditure",
    "cash_flow.acquisitions",
    "cash_flow.investment_purchases",
    "cash_flow.investment_sales",
    "cash_flow.debt_issued",
    "cash_flow.debt_repaid",
    "cash_flow.dividends_paid",
    "cash_flow.share_repurchases",
    "cash_flow.fx_effect",
    "cash_flow.net_change_in_cash",
    "cash_flow.beginning_cash",
    "cash_flow.ending_cash",
];
pub const SEC_MODELS: &[&str] = &[
    "income_statement.revenue",
    "income_statement.cost_of_revenue",
    "income_statement.gross_profit",
    "income_statement.research_and_development",
    "income_statement.selling_general_and_administrative",
    "income_statement.operating_expenses",
    "income_statement.operating_income",
    "income_statement.interest_expense",
    "income_statement.income_tax_expense",
    "income_statement.net_income",
    "income_statement.basic_eps",
    "income_statement.diluted_eps",
    "income_statement.weighted_average_shares",
    "balance_sheet.cash_and_equivalents",
    "balance_sheet.short_term_investments",
    "balance_sheet.receivables",
    "balance_sheet.inventory",
    "balance_sheet.other_current_assets",
    "balance_sheet.current_assets",
    "balance_sheet.property_plant_equipment",
    "balance_sheet.goodwill",
    "balance_sheet.intangible_assets",
    "balance_sheet.non_current_assets",
    "balance_sheet.total_assets",
    "balance_sheet.accounts_payable",
    "balance_sheet.short_term_debt",
    "balance_sheet.current_liabilities",
    "balance_sheet.long_term_debt",
    "balance_sheet.non_current_liabilities",
    "balance_sheet.total_liabilities",
    "balance_sheet.retained_earnings",
    "balance_sheet.total_equity",
    "balance_sheet.liabilities_and_equity",
    "cash_flow.operating_cash_flow",
    "cash_flow.investing_cash_flow",
    "cash_flow.financing_cash_flow",
    "cash_flow.share_based_compensation",
    "cash_flow.capital_expenditure",
    "cash_flow.dividends_paid",
    "cash_flow.share_repurchases",
];
pub const MACRO_MODELS: &[&str] = &[
    "macro.gdp_current_usd",
    "macro.gdp_growth_real",
    "macro.inflation_cpi",
    "macro.policy_rate",
];
pub static SOURCES: &[Source] = &[
    Source {
        id: "local_pdf",
        display_name: "Local evidence document",
        authority: AuthorityTier::Primary,
        models: &[],
        credentials: &[],
        max_age_days: 95,
        public: false,
    },
    Source {
        id: "analyst",
        display_name: "Analyst workbook or entry",
        authority: AuthorityTier::Analyst,
        models: ALL_FINANCIAL_MODELS,
        credentials: &[],
        max_age_days: 95,
        public: false,
    },
    Source {
        id: "worldbank",
        display_name: "World Bank Indicators",
        authority: AuthorityTier::Primary,
        models: MACRO_MODELS,
        credentials: &[],
        max_age_days: 1,
        public: true,
    },
    Source {
        id: "nsdp_sdmx",
        display_name: "Saudi Arabia National Summary Data Page",
        authority: AuthorityTier::Primary,
        models: MACRO_MODELS,
        credentials: &[],
        max_age_days: 31,
        public: true,
    },
    Source {
        id: "datasaudi",
        display_name: "DataSaudi",
        authority: AuthorityTier::Secondary,
        models: MACRO_MODELS,
        credentials: &[],
        max_age_days: 31,
        public: true,
    },
    Source {
        id: "cma_open_data",
        display_name: "CMA open data",
        authority: AuthorityTier::Primary,
        models: &[],
        credentials: &[],
        max_age_days: 31,
        public: true,
    },
    Source {
        id: "saudi_registers",
        display_name: "Saudi government registers",
        authority: AuthorityTier::Primary,
        models: &[],
        credentials: &[],
        max_age_days: 7,
        public: true,
    },
    Source {
        id: "saudi_documents",
        display_name: "Saudi government documents",
        authority: AuthorityTier::Primary,
        models: &[],
        credentials: &[],
        max_age_days: 31,
        public: true,
    },
    Source {
        id: "sama_stat",
        display_name: "SAMA statistical tables",
        authority: AuthorityTier::Primary,
        models: MACRO_MODELS,
        credentials: &[],
        max_age_days: 31,
        public: true,
    },
    Source {
        id: "imf",
        display_name: "IMF DataMapper",
        authority: AuthorityTier::Primary,
        models: MACRO_MODELS,
        credentials: &[],
        max_age_days: 1,
        public: true,
    },
    Source {
        id: "wikidata",
        display_name: "Wikidata",
        authority: AuthorityTier::Primary,
        models: &["entity.wikidata", "entity.legal_name"],
        credentials: &[],
        max_age_days: 7,
        public: true,
    },
    Source {
        id: "gdelt_doc",
        display_name: "GDELT DOC",
        authority: AuthorityTier::Secondary,
        models: &[],
        credentials: &[],
        max_age_days: 1,
        public: true,
    },
    Source {
        id: "wikimedia_pageviews",
        display_name: "Wikimedia Pageviews",
        authority: AuthorityTier::Primary,
        models: &[],
        credentials: &[],
        max_age_days: 1,
        public: true,
    },
    Source {
        id: "ofac",
        display_name: "OFAC Sanctions List Service",
        authority: AuthorityTier::Primary,
        models: &["sanctions.designation"],
        credentials: &[],
        max_age_days: 1,
        public: true,
    },
    Source {
        id: "un_sanctions",
        display_name: "UN Security Council Consolidated List",
        authority: AuthorityTier::Primary,
        models: &["sanctions.designation"],
        credentials: &[],
        max_age_days: 1,
        public: true,
    },
    Source {
        id: "ecb_fx",
        display_name: "ECB reference exchange rates",
        authority: AuthorityTier::Primary,
        models: &["fx.reference_rate"],
        credentials: &[],
        max_age_days: 4,
        public: true,
    },
    Source {
        id: "gleif",
        display_name: "GLEIF LEI register",
        authority: AuthorityTier::Primary,
        models: &[
            "entity.lei",
            "entity.legal_name",
            "entity.parent",
            "entity.ultimate_parent",
        ],
        credentials: &[],
        max_age_days: 7,
        public: true,
    },
    Source {
        id: "sec_edgar",
        display_name: "SEC EDGAR company facts",
        authority: AuthorityTier::Primary,
        models: SEC_MODELS,
        credentials: &[],
        max_age_days: 95,
        public: true,
    },
    Source {
        id: "etimad",
        display_name: "Etimad public tenders",
        authority: AuthorityTier::Primary,
        models: &["tender.award_value"],
        credentials: &["etimad_endpoint", "etimad_columns"],
        max_age_days: 7,
        public: true,
    },
    Source {
        id: "opensanctions",
        display_name: "OpenSanctions",
        authority: AuthorityTier::Secondary,
        models: &["sanctions.designation"],
        credentials: &["opensanctions_license", "opensanctions_api_key"],
        max_age_days: 1,
        public: true,
    },
];

pub fn allowed_hosts(source: &str) -> &'static [&'static str] {
    match source {
        "worldbank" => &["api.worldbank.org"],
        "nsdp_sdmx" => &["mof.gov.sa", "www.mof.gov.sa"],
        "datasaudi" => &["api.datasaudi.sa"],
        "cma_open_data" | "cma_odl" => &["cma.gov.sa", "www.cma.gov.sa"],
        "gastat_pubs" => &["www.stats.gov.sa", "stats.gov.sa"],
        "saudi_registers" => &["cma.gov.sa", "www.sama.gov.sa"],
        "saudi_documents" => &[
            "www.mof.gov.sa",
            "mof.gov.sa",
            "misa.gov.sa",
            "cma.gov.sa",
            "www.stats.gov.sa",
            "stats.gov.sa",
        ],
        "sama_stat" => &["www.sama.gov.sa"],
        "imf" => &["www.imf.org", "api.imf.org"],
        "wikidata" => &["www.wikidata.org", "query.wikidata.org"],
        "gdelt_doc" => &["api.gdeltproject.org"],
        "wikimedia_pageviews" => &["wikimedia.org"],
        "gleif" => &["api.gleif.org"],
        "sec_edgar" => &["data.sec.gov", "www.sec.gov"],
        "ecb_fx" => &["data-api.ecb.europa.eu", "www.ecb.europa.eu"],
        "ofac" => &["sanctionslistservice.ofac.treas.gov", "www.treasury.gov"],
        "un_sanctions" => &["scsanctions.un.org", "main.un.org"],
        "etimad" => &["*.etimad.sa"],
        "opensanctions" => &["api.opensanctions.org"],
        _ => &[],
    }
}

/// Catalogue identities stay stable; HTTP cache/logging use registered connectors.
pub fn canonical_id(source: &str) -> &str {
    match source {
        "cma_odl" => "cma_open_data",
        "gastat_pubs" => "saudi_documents",
        "nsdp" => "nsdp_sdmx",
        _ => source,
    }
}

pub fn host_allowed(source: &str, host: &str) -> bool {
    if cfg!(test) && matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return true;
    }
    allowed_hosts(source).iter().any(|allowed| {
        allowed
            .strip_prefix("*.")
            .is_some_and(|suffix| host == suffix || host.ends_with(&format!(".{suffix}")))
            || *allowed == host
    }) || crate::coverage::register::entries()
        .iter()
        .filter(|entry| entry.id == source)
        .flat_map(|entry| entry.hosts.iter().chain(entry.domains.iter()))
        .any(|allowed| {
            let allowed = allowed.trim_start_matches("www.");
            let host = host.trim_start_matches("www.");
            host == allowed || host.ends_with(&format!(".{allowed}"))
        })
}

pub fn metadata(source: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match source {
        "local" => (
            "Private local data",
            "Local evidence",
            "local files and facts",
            "local",
        ),
        "worldbank" => (
            "CC BY 4.0",
            "World Bank, World Development Indicators",
            "macro",
            "generic",
        ),
        "nsdp_sdmx" => (
            "Saudi Ministry of Finance provider terms",
            "Saudi Arabia NSDP (IMF SDDS)",
            "Saudi macro statistics",
            "generic",
        ),
        "datasaudi" => (
            "DataSaudi provider terms",
            "Official publisher via DataSaudi (Ministry of Economy and Planning)",
            "Saudi macro statistics",
            "generic",
        ),
        "cma_open_data" => (
            "CMA open-data terms",
            "Capital Market Authority",
            "capital-market statistics",
            "generic",
        ),
        "saudi_registers" => (
            "Publisher register terms",
            "CMA and Saudi Central Bank",
            "licence and registration lists",
            "entity_revealing",
        ),
        "saudi_documents" => (
            "Saudi government document terms",
            "Saudi government issuers",
            "laws, regulations and fiscal reports",
            "generic",
        ),
        "sama_stat" => (
            "SAMA open-data terms",
            "Saudi Central Bank",
            "monetary and banking statistics",
            "generic",
        ),
        "imf" => (
            "IMF terms",
            "International Monetary Fund, DataMapper",
            "macro",
            "generic",
        ),
        "wikidata" => (
            "CC0",
            "Wikidata contributors",
            "identity",
            "entity_revealing",
        ),
        "gdelt_doc" => (
            "GDELT unrestricted use; attribution required",
            "The GDELT Project",
            "news attention",
            "generic",
        ),
        "wikimedia_pageviews" => (
            "CC0",
            "Wikimedia Analytics API",
            "public attention",
            "generic",
        ),
        "gleif" => (
            "CC0",
            "Global Legal Entity Identifier Foundation",
            "identity, ownership",
            "entity_revealing",
        ),
        "sec_edgar" => (
            "US public domain",
            "U.S. Securities and Exchange Commission",
            "company financials, filings",
            "entity_revealing",
        ),
        "ecb_fx" => ("ECB reuse terms", "European Central Bank", "fx", "generic"),
        "ofac" => (
            "US public data",
            "U.S. Treasury OFAC",
            "sanctions",
            "generic",
        ),
        "un_sanctions" => (
            "UN public data",
            "United Nations Security Council",
            "sanctions",
            "generic",
        ),
        "opensanctions" => (
            "CC BY-NC 4.0 / commercial",
            "OpenSanctions",
            "sanctions",
            "entity_revealing",
        ),
        _ => ("Provider terms", "See provider", "other", "generic"),
    }
}

pub fn seed(connection: &Connection) -> rusqlite::Result<()> {
    for source in SOURCES {
        let authority = match source.authority {
            AuthorityTier::Primary => "primary",
            AuthorityTier::Secondary => "secondary",
            AuthorityTier::Derived => "derived",
            AuthorityTier::Analyst => "analyst",
        };
        connection.execute("INSERT INTO sources(id, display_name, authority) VALUES (?1, ?2, ?3) ON CONFLICT(id) DO NOTHING", params![source.id, source.display_name, authority])?;
        for model in source.models {
            connection.execute("INSERT OR IGNORE INTO source_coverage(source_id, model_id, entity_id, observed_at, claim_count) VALUES (?1, ?2, NULL, 0, 0)", params![source.id, model])?;
        }
    }
    Ok(())
}

pub fn missing_credentials(
    available: &std::collections::BTreeSet<String>,
) -> Vec<(String, Vec<String>)> {
    SOURCES
        .iter()
        .filter_map(|source| {
            let missing: Vec<String> = source
                .credentials
                .iter()
                .filter(|key| !available.contains(**key))
                .map(|key| key.to_string())
                .collect();
            (!missing.is_empty()).then(|| (source.id.to_owned(), missing))
        })
        .collect()
}
