//! Concept reference: OpenBB/core/openbb_core/provider/standard_models/{income_statement,balance_sheet,cash_flow}.py.
//! Independent Rust registry; no OpenBB code or runtime dependency is used.
use super::{Dimension, StandardModel, ValueKind};
use rusqlite::{Connection, params};

pub const VERSION: &str = "1";
const FINANCIAL_DIMENSIONS: &[Dimension] = &[
    Dimension::Entity,
    Dimension::Period,
    Dimension::Basis,
    Dimension::Currency,
    Dimension::Restatement,
];
macro_rules! model {
    ($family:literal, $key:literal, $label:literal, $kind:ident, [$($alias:literal),*]) => {
        StandardModel { id: concat!($family, ".", $key), family: $family, label: $label,
            value_kind: ValueKind::$kind, unit_required: matches!(ValueKind::$kind, ValueKind::Money),
            dimensions: FINANCIAL_DIMENSIONS, aliases: &[$($alias),*] }
    };
}

pub static MODELS: &[StandardModel] = &[
    model!(
        "income_statement",
        "revenue",
        "Revenue",
        Money,
        ["revenue", "total_revenue", "sales", "revenues"]
    ),
    model!(
        "income_statement",
        "cost_of_revenue",
        "Cost of revenue",
        Money,
        ["cost_of_revenue", "cost_of_sales", "cost_of_goods_sold"]
    ),
    model!(
        "income_statement",
        "gross_profit",
        "Gross profit",
        Money,
        ["gross_profit"]
    ),
    model!(
        "income_statement",
        "research_and_development",
        "Research and development",
        Money,
        ["research_and_development"]
    ),
    model!(
        "income_statement",
        "selling_general_and_administrative",
        "Selling, general and administrative expense",
        Money,
        ["selling_general_and_administrative", "sga"]
    ),
    model!(
        "income_statement",
        "depreciation_and_amortization",
        "Depreciation and amortization",
        Money,
        ["depreciation_and_amortization"]
    ),
    model!(
        "income_statement",
        "other_operating_expenses",
        "Other operating expenses",
        Money,
        ["other_operating_expenses"]
    ),
    model!(
        "income_statement",
        "operating_expenses",
        "Operating expenses",
        Money,
        ["operating_expenses", "total_operating_expenses"]
    ),
    model!(
        "income_statement",
        "operating_income",
        "Operating income",
        Money,
        ["operating_income", "operating_profit"]
    ),
    model!(
        "income_statement",
        "interest_income",
        "Interest income",
        Money,
        ["interest_income"]
    ),
    model!(
        "income_statement",
        "interest_expense",
        "Interest expense",
        Money,
        ["interest_expense", "finance_costs"]
    ),
    model!(
        "income_statement",
        "other_non_operating_income",
        "Other non-operating income",
        Money,
        ["other_non_operating_income"]
    ),
    model!(
        "income_statement",
        "income_before_tax",
        "Income before tax",
        Money,
        ["income_before_tax", "pretax_income"]
    ),
    model!(
        "income_statement",
        "income_tax_expense",
        "Income tax expense",
        Money,
        ["income_tax_expense", "tax_expense"]
    ),
    model!(
        "income_statement",
        "net_income",
        "Net income",
        Money,
        [
            "net_income",
            "net_profit",
            "net_profit_loss",
            "net_profit_(loss)"
        ]
    ),
    model!(
        "income_statement",
        "net_income_common",
        "Net income attributable to common shareholders",
        Money,
        ["net_income_common"]
    ),
    model!(
        "income_statement",
        "basic_eps",
        "Basic earnings per share",
        Money,
        ["basic_eps", "eps_basic"]
    ),
    model!(
        "income_statement",
        "diluted_eps",
        "Diluted earnings per share",
        Money,
        ["diluted_eps", "eps_diluted"]
    ),
    model!(
        "income_statement",
        "weighted_average_shares",
        "Weighted average shares",
        Count,
        ["weighted_average_shares"]
    ),
    model!(
        "balance_sheet",
        "cash_and_equivalents",
        "Cash and cash equivalents",
        Money,
        ["cash_and_equivalents", "cash_and_cash_equivalents"]
    ),
    model!(
        "balance_sheet",
        "short_term_investments",
        "Short-term investments",
        Money,
        ["short_term_investments"]
    ),
    model!(
        "balance_sheet",
        "receivables",
        "Receivables",
        Money,
        [
            "receivables",
            "accounts_receivable",
            "trade_receivables",
            "net_receivables"
        ]
    ),
    model!(
        "balance_sheet",
        "inventory",
        "Inventory",
        Money,
        ["inventory", "inventories"]
    ),
    model!(
        "balance_sheet",
        "other_current_assets",
        "Other current assets",
        Money,
        ["other_current_assets"]
    ),
    model!(
        "balance_sheet",
        "current_assets",
        "Current assets",
        Money,
        ["current_assets", "total_current_assets"]
    ),
    model!(
        "balance_sheet",
        "property_plant_equipment",
        "Property, plant and equipment",
        Money,
        ["property_plant_equipment", "ppe"]
    ),
    model!("balance_sheet", "goodwill", "Goodwill", Money, ["goodwill"]),
    model!(
        "balance_sheet",
        "intangible_assets",
        "Intangible assets",
        Money,
        ["intangible_assets"]
    ),
    model!(
        "balance_sheet",
        "long_term_investments",
        "Long-term investments",
        Money,
        ["long_term_investments"]
    ),
    model!(
        "balance_sheet",
        "other_non_current_assets",
        "Other non-current assets",
        Money,
        ["other_non_current_assets"]
    ),
    model!(
        "balance_sheet",
        "non_current_assets",
        "Non-current assets",
        Money,
        ["non_current_assets", "total_non_current_assets"]
    ),
    model!(
        "balance_sheet",
        "total_assets",
        "Total assets",
        Money,
        ["total_assets", "assets"]
    ),
    model!(
        "balance_sheet",
        "accounts_payable",
        "Accounts payable",
        Money,
        ["accounts_payable", "trade_payables"]
    ),
    model!(
        "balance_sheet",
        "short_term_debt",
        "Short-term debt",
        Money,
        ["short_term_debt"]
    ),
    model!(
        "balance_sheet",
        "current_lease_liabilities",
        "Current lease liabilities",
        Money,
        ["current_lease_liabilities"]
    ),
    model!(
        "balance_sheet",
        "other_current_liabilities",
        "Other current liabilities",
        Money,
        ["other_current_liabilities"]
    ),
    model!(
        "balance_sheet",
        "current_liabilities",
        "Current liabilities",
        Money,
        ["current_liabilities", "total_current_liabilities"]
    ),
    model!(
        "balance_sheet",
        "long_term_debt",
        "Long-term debt",
        Money,
        ["long_term_debt"]
    ),
    model!(
        "balance_sheet",
        "non_current_lease_liabilities",
        "Non-current lease liabilities",
        Money,
        ["non_current_lease_liabilities"]
    ),
    model!(
        "balance_sheet",
        "deferred_tax_liabilities",
        "Deferred tax liabilities",
        Money,
        ["deferred_tax_liabilities"]
    ),
    model!(
        "balance_sheet",
        "other_non_current_liabilities",
        "Other non-current liabilities",
        Money,
        ["other_non_current_liabilities"]
    ),
    model!(
        "balance_sheet",
        "non_current_liabilities",
        "Non-current liabilities",
        Money,
        ["non_current_liabilities", "total_non_current_liabilities"]
    ),
    model!(
        "balance_sheet",
        "total_liabilities",
        "Total liabilities",
        Money,
        ["total_liabilities", "liabilities"]
    ),
    model!(
        "balance_sheet",
        "share_capital",
        "Share capital",
        Money,
        ["share_capital", "common_stock"]
    ),
    model!(
        "balance_sheet",
        "retained_earnings",
        "Retained earnings",
        Money,
        ["retained_earnings"]
    ),
    model!(
        "balance_sheet",
        "other_equity",
        "Other equity",
        Money,
        ["other_equity"]
    ),
    model!(
        "balance_sheet",
        "non_controlling_interest",
        "Non-controlling interest",
        Money,
        ["non_controlling_interest", "minority_interest"]
    ),
    model!(
        "balance_sheet",
        "total_equity",
        "Total equity",
        Money,
        ["total_equity", "equity", "stockholders_equity"]
    ),
    model!(
        "balance_sheet",
        "liabilities_and_equity",
        "Liabilities and equity",
        Money,
        ["liabilities_and_equity"]
    ),
    model!(
        "cash_flow",
        "operating_cash_flow",
        "Operating cash flow",
        Money,
        [
            "operating_cash_flow",
            "cash_from_operations",
            "net_cash_from_operating_activities"
        ]
    ),
    model!(
        "cash_flow",
        "investing_cash_flow",
        "Investing cash flow",
        Money,
        ["investing_cash_flow", "net_cash_from_investing_activities"]
    ),
    model!(
        "cash_flow",
        "financing_cash_flow",
        "Financing cash flow",
        Money,
        ["financing_cash_flow", "net_cash_from_financing_activities"]
    ),
    model!(
        "cash_flow",
        "depreciation_and_amortization",
        "Cash flow depreciation and amortization",
        Money,
        ["cash_flow_depreciation_and_amortization"]
    ),
    model!(
        "cash_flow",
        "share_based_compensation",
        "Share-based compensation",
        Money,
        ["share_based_compensation"]
    ),
    model!(
        "cash_flow",
        "change_in_working_capital",
        "Change in working capital",
        Money,
        ["change_in_working_capital"]
    ),
    model!(
        "cash_flow",
        "capital_expenditure",
        "Capital expenditure",
        Money,
        ["capital_expenditure", "capex"]
    ),
    model!(
        "cash_flow",
        "acquisitions",
        "Acquisitions",
        Money,
        ["acquisitions"]
    ),
    model!(
        "cash_flow",
        "investment_purchases",
        "Investment purchases",
        Money,
        ["investment_purchases"]
    ),
    model!(
        "cash_flow",
        "investment_sales",
        "Investment sales",
        Money,
        ["investment_sales"]
    ),
    model!(
        "cash_flow",
        "debt_issued",
        "Debt issued",
        Money,
        ["debt_issued"]
    ),
    model!(
        "cash_flow",
        "debt_repaid",
        "Debt repaid",
        Money,
        ["debt_repaid"]
    ),
    model!(
        "cash_flow",
        "dividends_paid",
        "Dividends paid",
        Money,
        ["dividends_paid"]
    ),
    model!(
        "cash_flow",
        "share_repurchases",
        "Share repurchases",
        Money,
        ["share_repurchases"]
    ),
    model!(
        "cash_flow",
        "fx_effect",
        "Foreign exchange effect on cash",
        Money,
        ["fx_effect", "effect_of_exchange_rate_changes"]
    ),
    model!(
        "cash_flow",
        "net_change_in_cash",
        "Net change in cash",
        Money,
        ["net_change_in_cash"]
    ),
    model!(
        "cash_flow",
        "beginning_cash",
        "Beginning cash",
        Money,
        ["beginning_cash"]
    ),
    model!(
        "cash_flow",
        "ending_cash",
        "Ending cash",
        Money,
        ["ending_cash"]
    ),
    model!(
        "fx",
        "reference_rate",
        "Reference exchange rate",
        Ratio,
        ["reference_rate"]
    ),
    model!("entity", "legal_name", "Legal name", Text, ["legal_name"]),
    model!("entity", "lei", "Legal entity identifier", Text, ["lei"]),
    model!(
        "entity",
        "wikidata",
        "Wikidata entity identifier",
        Text,
        ["wikidata", "qid"]
    ),
    model!(
        "entity",
        "parent",
        "Direct accounting consolidation parent",
        Text,
        ["direct_accounting_parent"]
    ),
    model!(
        "entity",
        "ultimate_parent",
        "Ultimate accounting consolidation parent",
        Text,
        ["ultimate_parent"]
    ),
    model!(
        "relationships",
        "related_party",
        "Related party",
        Text,
        ["related_party"]
    ),
    model!(
        "tender",
        "award_value",
        "Tender award value",
        Money,
        ["award_value"]
    ),
    model!(
        "bankruptcy",
        "events",
        "Bankruptcy events",
        Count,
        ["bankruptcy_events", "bankruptcy_event_count"]
    ),
    model!(
        "bankruptcy",
        "event",
        "Bankruptcy event",
        Text,
        ["bankruptcy_event"]
    ),
    model!(
        "sanctions",
        "designation",
        "Sanctions designation",
        Text,
        ["sanctions_designation"]
    ),
    model!(
        "macro",
        "gdp_current_usd",
        "GDP, current US dollars",
        Money,
        ["gdp_current_usd"]
    ),
    model!(
        "macro",
        "gdp_growth_real",
        "Real GDP growth",
        Ratio,
        ["gdp_growth", "real_gdp_growth"]
    ),
    model!(
        "macro",
        "inflation_cpi",
        "Consumer price inflation",
        Ratio,
        ["inflation", "cpi"]
    ),
    model!(
        "macro",
        "policy_rate",
        "Policy interest rate",
        Ratio,
        ["policy_rate"]
    ),
];

pub fn lookup(id: &str) -> Option<&'static StandardModel> {
    MODELS.iter().find(|model| model.id == id)
}
pub fn normalize_alias(alias: &str) -> String {
    alias
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
}
pub fn resolve_alias(alias: &str) -> Option<&'static StandardModel> {
    let normalized = normalize_alias(alias);
    lookup(&normalized).or_else(|| {
        MODELS
            .iter()
            .find(|model| model.aliases.contains(&normalized.as_str()))
    })
}

pub fn seed(connection: &Connection) -> rusqlite::Result<()> {
    for model in MODELS {
        connection.execute("INSERT INTO standard_models(id, family, label, value_kind, unit_required, registry_version) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(id) DO NOTHING", params![model.id, model.family, model.label, model.value_kind.as_str(), model.unit_required, VERSION])?;
        for alias in std::iter::once(&model.id).chain(model.aliases.iter()) {
            connection.execute("INSERT INTO model_aliases(alias, model_id, decided_by, decided_at) VALUES (?1, ?2, 'registry:v1', 0) ON CONFLICT(alias) DO NOTHING", params![alias, model.id])?;
        }
    }
    // Correct the original registry wording without reinterpreting analyst aliases.
    connection.execute(
        "UPDATE standard_models SET label=?1 WHERE id='entity.parent'",
        [lookup("entity.parent").expect("registered parent").label],
    )?;
    connection.execute("DELETE FROM model_aliases WHERE alias='legal_parent' AND model_id='entity.parent' AND decided_by='registry:v1'", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_are_explicit_and_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for model in MODELS {
            assert!(seen.insert(model.id));
            for alias in model.aliases {
                assert!(seen.insert(alias), "duplicate {alias}");
            }
        }
        assert_eq!(
            resolve_alias("  Total revenue ").unwrap().id,
            "income_statement.revenue"
        );
        assert!(resolve_alias("totally unknown metric").is_none());
    }
}
