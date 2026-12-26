//! Endpoints/terms confirmed 2026-09-09:
//! https://www.sec.gov/search-filings/edgar-application-programming-interfaces
//! https://www.sec.gov/about/webmaster-frequently-asked-questions
//! Published maximum is 10 requests/second; this client uses one/second/host.
//! Mapping reference: OpenBB/providers/sec/openbb_sec/utils/statement_schema/schemas/.
//! Preserve duration boundaries, accession, taxonomy, form, and filing date.
//! Company-facts numeric JSON uses serde_json arbitrary_precision, never f64.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

pub struct SecEdgar;
pub const TICKERS_URL: &str = "https://www.sec.gov/files/company_tickers.json";
pub const MAPPINGS: &[(&str, &str)] = &[
    ("Revenues", "income_statement.revenue"),
    (
        "RevenueFromContractWithCustomerExcludingAssessedTax",
        "income_statement.revenue",
    ),
    ("SalesRevenueNet", "income_statement.revenue"),
    ("CostOfRevenue", "income_statement.cost_of_revenue"),
    (
        "CostOfGoodsAndServicesSold",
        "income_statement.cost_of_revenue",
    ),
    ("GrossProfit", "income_statement.gross_profit"),
    (
        "ResearchAndDevelopmentExpense",
        "income_statement.research_and_development",
    ),
    (
        "SellingGeneralAndAdministrativeExpense",
        "income_statement.selling_general_and_administrative",
    ),
    ("OperatingExpenses", "income_statement.operating_expenses"),
    ("OperatingIncomeLoss", "income_statement.operating_income"),
    ("InterestExpense", "income_statement.interest_expense"),
    (
        "IncomeTaxExpenseBenefit",
        "income_statement.income_tax_expense",
    ),
    ("NetIncomeLoss", "income_statement.net_income"),
    ("EarningsPerShareBasic", "income_statement.basic_eps"),
    ("EarningsPerShareDiluted", "income_statement.diluted_eps"),
    (
        "WeightedAverageNumberOfSharesOutstandingBasic",
        "income_statement.weighted_average_shares",
    ),
    (
        "CashAndCashEquivalentsAtCarryingValue",
        "balance_sheet.cash_and_equivalents",
    ),
    (
        "ShortTermInvestments",
        "balance_sheet.short_term_investments",
    ),
    ("AccountsReceivableNetCurrent", "balance_sheet.receivables"),
    ("InventoryNet", "balance_sheet.inventory"),
    ("OtherAssetsCurrent", "balance_sheet.other_current_assets"),
    ("AssetsCurrent", "balance_sheet.current_assets"),
    (
        "PropertyPlantAndEquipmentNet",
        "balance_sheet.property_plant_equipment",
    ),
    ("Goodwill", "balance_sheet.goodwill"),
    (
        "FiniteLivedIntangibleAssetsNet",
        "balance_sheet.intangible_assets",
    ),
    ("AssetsNoncurrent", "balance_sheet.non_current_assets"),
    ("Assets", "balance_sheet.total_assets"),
    ("AccountsPayableCurrent", "balance_sheet.accounts_payable"),
    ("ShortTermBorrowings", "balance_sheet.short_term_debt"),
    ("LiabilitiesCurrent", "balance_sheet.current_liabilities"),
    ("LongTermDebtNoncurrent", "balance_sheet.long_term_debt"),
    (
        "LiabilitiesNoncurrent",
        "balance_sheet.non_current_liabilities",
    ),
    ("Liabilities", "balance_sheet.total_liabilities"),
    (
        "RetainedEarningsAccumulatedDeficit",
        "balance_sheet.retained_earnings",
    ),
    ("StockholdersEquity", "balance_sheet.total_equity"),
    (
        "LiabilitiesAndStockholdersEquity",
        "balance_sheet.liabilities_and_equity",
    ),
    (
        "NetCashProvidedByUsedInOperatingActivities",
        "cash_flow.operating_cash_flow",
    ),
    (
        "NetCashProvidedByUsedInInvestingActivities",
        "cash_flow.investing_cash_flow",
    ),
    (
        "NetCashProvidedByUsedInFinancingActivities",
        "cash_flow.financing_cash_flow",
    ),
    (
        "ShareBasedCompensation",
        "cash_flow.share_based_compensation",
    ),
    (
        "PaymentsToAcquirePropertyPlantAndEquipment",
        "cash_flow.capital_expenditure",
    ),
    ("PaymentsOfDividends", "cash_flow.dividends_paid"),
    (
        "PaymentsForRepurchaseOfCommonStock",
        "cash_flow.share_repurchases",
    ),
];
pub fn models() -> Vec<&'static str> {
    MAPPINGS
        .iter()
        .map(|(_, model)| *model)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub fn user_agent() -> Result<String, ConnectorError> {
    let agent = crate::egress::setting("sec_contact").or_else(||std::env::var(crate::setting_name!("SEC_USER_AGENT")).ok()).unwrap_or_default();
    if !agent.contains('@') || agent.contains(['\r', '\n']) {
        return Err(ConnectorError::Configuration(
            concat!(
                crate::setting_name!("SEC_USER_AGENT"),
                " must include a real contact email"
            )
            .into(),
        ));
    }
    Ok(format!("{} {agent}", crate::brand::USER_AGENT))
}
pub fn ticker_plan(query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
    let mut plan = connector::plan(TICKERS_URL, query, Duration::from_secs(86400))?;
    plan.headers.push(("User-Agent", user_agent()?));
    Ok(plan)
}
pub fn ticker_cik(raw: &RawPayload, ticker: &str) -> Result<(String, String), ConnectorError> {
    let root: Value = serde_json::from_slice(&raw.bytes)
        .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
    let records = root
        .as_object()
        .ok_or_else(|| ConnectorError::ShapeDrift("SEC ticker object missing".into()))?;
    for record in records.values() {
        if record
            .get("ticker")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case(ticker))
        {
            let cik = record
                .get("cik_str")
                .and_then(Value::as_u64)
                .filter(|cik| *cik <= 9_999_999_999)
                .ok_or_else(|| ConnectorError::ShapeDrift("invalid ticker CIK".into()))?;
            let name = record
                .get("title")
                .and_then(Value::as_str)
                .ok_or_else(|| ConnectorError::ShapeDrift("missing ticker company name".into()))?;
            return Ok((format!("{cik:010}"), name.into()));
        }
    }
    Err(ConnectorError::Unavailable(format!(
        "SEC has no ticker mapping for {ticker}"
    )))
}
impl Connector for SecEdgar {
    fn source_id(&self) -> &'static str {
        "sec_edgar"
    }
    fn produces(&self) -> &[&'static str] {
        static MODELS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
        MODELS.get_or_init(models)
    }
    fn terms_url(&self) -> &'static str {
        "https://www.sec.gov/about/webmaster-frequently-asked-questions"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let cik = query
            .entity
            .as_deref()
            .unwrap_or("")
            .trim_start_matches("SEC:")
            .trim_start_matches("CIK");
        if cik.is_empty() || cik.len() > 10 || !cik.bytes().all(|c| c.is_ascii_digit()) {
            return Err(ConnectorError::Query(
                "SEC company facts requires a CIK; ticker resolution runs before planning".into(),
            ));
        }
        let mut plan = connector::plan(
            &format!("https://data.sec.gov/api/xbrl/companyfacts/CIK{cik:0>10}.json"),
            query,
            Duration::from_secs(3600),
        )?;
        plan.headers.push(("User-Agent", user_agent()?));
        Ok(plan)
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        let root: Value = serde_json::from_slice(&raw.bytes)
            .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
        let cik = root
            .get("cik")
            .and_then(Value::as_u64)
            .filter(|c| *c <= 9_999_999_999)
            .ok_or_else(|| ConnectorError::ShapeDrift("missing CIK".into()))?;
        let name = root
            .get("entityName")
            .and_then(Value::as_str)
            .ok_or_else(|| ConnectorError::ShapeDrift("missing entityName".into()))?;
        let facts = root
            .pointer("/facts/us-gaap")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                ConnectorError::ShapeDrift(
                    "US-GAAP facts missing; other taxonomies require an explicit mapping".into(),
                )
            })?;
        let mut claims = Vec::new();
        let mut ids = BTreeSet::new();
        for (tag, model) in MAPPINGS {
            let Some(concept) = facts.get(*tag) else {
                continue;
            };
            let units = concept
                .get("units")
                .and_then(Value::as_object)
                .ok_or_else(|| ConnectorError::ShapeDrift(format!("missing units for {tag}")))?;
            for (unit, records) in units {
                let records = records.as_array().ok_or_else(|| {
                    ConnectorError::ShapeDrift(format!("invalid observations for {tag}"))
                })?;
                for record in records {
                    let field = |key: &str| {
                        record.get(key).and_then(Value::as_str).ok_or_else(|| {
                            ConnectorError::ShapeDrift(format!("missing {tag}.{key}"))
                        })
                    };
                    let end = field("end")?;
                    connector::date(end)?;
                    let filed = connector::date(field("filed")?)?;
                    let accession = field("accn")?;
                    let start = record.get("start").and_then(Value::as_str);
                    if let Some(start) = start {
                        connector::date(start)?;
                    }
                    let period = start
                        .map(|start| format!("{start}/{end}"))
                        .unwrap_or_else(|| end.into());
                    let value = record
                        .get("val")
                        .filter(|v| v.is_number())
                        .ok_or_else(|| {
                            ConnectorError::ShapeDrift(format!("non-numeric {tag}.val"))
                        })?
                        .to_string();
                    let currency = unit
                        .split('/')
                        .next()
                        .filter(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase()))
                        .unwrap_or("N/A")
                        .to_owned();
                    let mut extra: BTreeMap<String, String> = record
                        .as_object()
                        .ok_or_else(|| {
                            ConnectorError::ShapeDrift("observation is not an object".into())
                        })?
                        .iter()
                        .map(|(k, v)| {
                            (
                                k.clone(),
                                v.as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| v.to_string()),
                            )
                        })
                        .collect();
                    extra.insert("entity_name".into(), name.into());
                    extra.insert("taxonomy".into(), "us-gaap".into());
                    extra.insert("tag".into(), (*tag).into());
                    extra.insert("concept_metadata".into(),serde_json::json!({"label":concept.get("label"),"description":concept.get("description")}).to_string());
                    // Value is part of record identity: conflicting entries within
                    // the same accession survive rather than last-write-wins.
                    let record_id = format!("{accession}:{tag}:{period}:{unit}:{value}");
                    let claim = connector::claim(
                        "sec_edgar",
                        format!("SEC:{cik:010}"),
                        model,
                        period,
                        value,
                        currency,
                        Some(unit.clone()),
                        record_id,
                        filed,
                        fetched_at,
                        raw,
                        extra,
                    );
                    if ids.insert(claim.id.clone()) {
                        claims.push(claim);
                    }
                }
            }
        }
        if claims.is_empty() {
            return Err(ConnectorError::ShapeDrift(
                "no supported financial concepts".into(),
            ));
        }
        claims.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(claims)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorded_xbrl_retains_dimensions_and_large_values() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/public/sec-aapl-companyfacts.json"),
            "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json",
        );
        let claims = SecEdgar.normalise(&raw, raw.fetched_at).unwrap();
        assert!(claims.len() > 100);
        assert!(
            claims
                .iter()
                .all(|c| crate::models::registry::lookup(&c.model_id).is_some())
        );
        assert!(
            claims
                .iter()
                .any(|c| c.model_id == "income_statement.revenue" && c.period.contains('/'))
        );
        assert!(
            claims
                .iter()
                .all(|c| c.extra.contains_key("accn") && c.extra.contains_key("filed"))
        );
        assert_eq!(claims, SecEdgar.normalise(&raw, raw.fetched_at).unwrap());
    }
    #[test]
    fn recorded_ticker_map_has_authoritative_identity() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/public/sec-tickers.json"),
            TICKERS_URL,
        );
        assert_eq!(ticker_cik(&raw, "AAPL").unwrap().0, "0000320193");
        assert!(ticker_cik(&raw, "DOES_NOT_EXIST").is_err());
    }
}
