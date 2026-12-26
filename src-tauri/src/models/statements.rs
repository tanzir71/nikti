//! Explicit accounting identities. A missing component is unknown, never zero.
pub struct Footing {
    pub total: &'static str,
    pub components: &'static [(&'static str, i32)],
}
pub const FOOTINGS: &[Footing] = &[
    Footing {
        total: "income_statement.gross_profit",
        components: &[
            ("income_statement.revenue", 1),
            ("income_statement.cost_of_revenue", -1),
        ],
    },
    Footing {
        total: "income_statement.operating_income",
        components: &[
            ("income_statement.gross_profit", 1),
            ("income_statement.operating_expenses", -1),
        ],
    },
    Footing {
        total: "income_statement.net_income",
        components: &[
            ("income_statement.income_before_tax", 1),
            ("income_statement.income_tax_expense", -1),
        ],
    },
    Footing {
        total: "balance_sheet.total_assets",
        components: &[
            ("balance_sheet.current_assets", 1),
            ("balance_sheet.non_current_assets", 1),
        ],
    },
    Footing {
        total: "balance_sheet.total_liabilities",
        components: &[
            ("balance_sheet.current_liabilities", 1),
            ("balance_sheet.non_current_liabilities", 1),
        ],
    },
    Footing {
        total: "cash_flow.net_change_in_cash",
        components: &[
            ("cash_flow.operating_cash_flow", 1),
            ("cash_flow.investing_cash_flow", 1),
            ("cash_flow.financing_cash_flow", 1),
            ("cash_flow.fx_effect", 1),
        ],
    },
    Footing {
        total: "cash_flow.ending_cash",
        components: &[
            ("cash_flow.beginning_cash", 1),
            ("cash_flow.net_change_in_cash", 1),
        ],
    },
];
