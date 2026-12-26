use crate::contracts::DocumentTemplateId;

#[derive(Debug, Clone, Copy)]
pub struct TemplateDefinition {
    pub label: &'static str,
    pub subtitle: &'static str,
    pub ranked_metrics: &'static [&'static str],
    pub analyst_slots: &'static [&'static str],
    pub sections: &'static [TemplateSection],
}

#[derive(Debug, Clone, Copy)]
pub struct TemplateSection {
    pub id: &'static str,
    pub title: &'static str,
    pub recipe: SectionRecipe,
    pub empty: EmptyBehavior,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionRecipe {
    Summary,
    Pivot,
    Charts,
    Flags,
    OpenQuestions,
    Quotes,
    Relationships,
    Gaps,
    Sources,
    Method,
    DatasetTable,
    KeyValues,
    FindingsChecklist,
    Checks,
    Coverage,
    Thresholds,
    GenerationLog,
    PublicContext,
    Stub(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyBehavior {
    Omit,
    Gap,
    Always,
}

const MEMO: &[TemplateSection] = &[
    section(
        "summary",
        "Summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "key-figures",
        "Key figures",
        SectionRecipe::Pivot,
        EmptyBehavior::Gap,
    ),
    section(
        "main-series",
        "Main series",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "risk-flags",
        "Risk flags",
        SectionRecipe::Flags,
        EmptyBehavior::Omit,
    ),
    section(
        "open-questions",
        "Open questions",
        SectionRecipe::OpenQuestions,
        EmptyBehavior::Always,
    ),
    section(
        "source-notes",
        "Source notes",
        SectionRecipe::Quotes,
        EmptyBehavior::Omit,
    ),
    section(
        "relationships",
        "Relationships",
        SectionRecipe::Relationships,
        EmptyBehavior::Omit,
    ),
    section(
        "data-gaps",
        "Data gaps",
        SectionRecipe::Gaps,
        EmptyBehavior::Omit,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const CREDIT: &[TemplateSection] = &[
    section(
        "summary",
        "Summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "key-figures",
        "Key figures",
        SectionRecipe::Pivot,
        EmptyBehavior::Gap,
    ),
    section(
        "leverage",
        "Leverage and coverage",
        SectionRecipe::KeyValues,
        EmptyBehavior::Gap,
    ),
    section(
        "covenants",
        "Covenants",
        SectionRecipe::Stub("Covenant thresholds, tested values and headroom."),
        EmptyBehavior::Gap,
    ),
    section(
        "liquidity",
        "Liquidity and maturities",
        SectionRecipe::Quotes,
        EmptyBehavior::Gap,
    ),
    section(
        "main-series",
        "Main series",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "risk-flags",
        "Risk flags",
        SectionRecipe::Flags,
        EmptyBehavior::Omit,
    ),
    section(
        "open-questions",
        "Open questions",
        SectionRecipe::OpenQuestions,
        EmptyBehavior::Always,
    ),
    section(
        "relationships",
        "Relationships",
        SectionRecipe::Relationships,
        EmptyBehavior::Omit,
    ),
    section(
        "data-gaps",
        "Data gaps",
        SectionRecipe::Gaps,
        EmptyBehavior::Omit,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const IC_PAPER: &[TemplateSection] = &[
    section(
        "executive-summary",
        "Executive summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "snapshot",
        "Snapshot",
        SectionRecipe::KeyValues,
        EmptyBehavior::Gap,
    ),
    section(
        "thesis",
        "Thesis and merits",
        SectionRecipe::Summary,
        EmptyBehavior::Gap,
    ),
    section(
        "risks",
        "Key risks and mitigants",
        SectionRecipe::Flags,
        EmptyBehavior::Gap,
    ),
    section(
        "open-questions",
        "Open questions and missing evidence",
        SectionRecipe::OpenQuestions,
        EmptyBehavior::Always,
    ),
    section(
        "financials",
        "Financials",
        SectionRecipe::Pivot,
        EmptyBehavior::Gap,
    ),
    section(
        "charts",
        "Financial trends",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "valuation",
        "Valuation inputs",
        SectionRecipe::Stub("Valuation assumptions, comparable companies or a DCF scaffold."),
        EmptyBehavior::Gap,
    ),
    section(
        "recommendation",
        "Recommendation",
        SectionRecipe::Stub("Analyst recommendation and decision requested."),
        EmptyBehavior::Always,
    ),
    section(
        "traceability",
        "Evidence and traceability",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const COMPANY_BRIEF: &[TemplateSection] = &[
    section(
        "profile",
        "Profile",
        SectionRecipe::KeyValues,
        EmptyBehavior::Gap,
    ),
    section(
        "financial-snapshot",
        "Financial snapshot",
        SectionRecipe::Pivot,
        EmptyBehavior::Gap,
    ),
    section(
        "main-series",
        "Main series",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "recent-filings",
        "Recent filings",
        SectionRecipe::Quotes,
        EmptyBehavior::Omit,
    ),
    section("flags", "Flags", SectionRecipe::Flags, EmptyBehavior::Omit),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
];

const PORTFOLIO: &[TemplateSection] = &[
    section(
        "holdings",
        "Holdings",
        SectionRecipe::DatasetTable,
        EmptyBehavior::Gap,
    ),
    section(
        "concentration",
        "Concentration",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "flags",
        "Top flags",
        SectionRecipe::Flags,
        EmptyBehavior::Omit,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
];

const SURVEILLANCE: &[TemplateSection] = &[
    section(
        "summary",
        "Summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "coverage",
        "Coverage and blind spots",
        SectionRecipe::Coverage,
        EmptyBehavior::Gap,
    ),
    section(
        "findings",
        "Findings",
        SectionRecipe::FindingsChecklist,
        EmptyBehavior::Gap,
    ),
    section(
        "dismissals",
        "Dismissals",
        SectionRecipe::DatasetTable,
        EmptyBehavior::Omit,
    ),
    section(
        "data-gaps",
        "Data gaps",
        SectionRecipe::Gaps,
        EmptyBehavior::Omit,
    ),
    section(
        "receipt",
        "Receipt",
        SectionRecipe::KeyValues,
        EmptyBehavior::Always,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const RED_FLAGS: &[TemplateSection] = &[
    section(
        "summary",
        "Summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "checklist",
        "Red-flag checklist",
        SectionRecipe::FindingsChecklist,
        EmptyBehavior::Always,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const CHECK: &[TemplateSection] = &[
    section(
        "summary",
        "Summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "checks",
        "Checks",
        SectionRecipe::Checks,
        EmptyBehavior::Gap,
    ),
    section(
        "differences",
        "Differences",
        SectionRecipe::Quotes,
        EmptyBehavior::Omit,
    ),
    section(
        "unchecked",
        "Unchecked items",
        SectionRecipe::OpenQuestions,
        EmptyBehavior::Always,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const MARKET: &[TemplateSection] = &[
    section(
        "key-figures",
        "Key figures",
        SectionRecipe::Pivot,
        EmptyBehavior::Gap,
    ),
    section(
        "summary",
        "Summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "charts",
        "Charts",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "context",
        "Context",
        SectionRecipe::DatasetTable,
        EmptyBehavior::Gap,
    ),
    section(
        "sources",
        "Sources and attribution",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const BOARD: &[TemplateSection] = &[
    section(
        "key-figures",
        "Key figures",
        SectionRecipe::KeyValues,
        EmptyBehavior::Always,
    ),
    section(
        "charts",
        "Key series",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section("flags", "Flags", SectionRecipe::Flags, EmptyBehavior::Omit),
    section(
        "open-questions",
        "Open questions",
        SectionRecipe::OpenQuestions,
        EmptyBehavior::Always,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
];

const DATA_APPENDIX: &[TemplateSection] = &[
    section(
        "resolved-data",
        "Resolved data",
        SectionRecipe::DatasetTable,
        EmptyBehavior::Gap,
    ),
    section(
        "charts",
        "Charts",
        SectionRecipe::Charts,
        EmptyBehavior::Omit,
    ),
    section(
        "data-gaps",
        "Data gaps",
        SectionRecipe::Gaps,
        EmptyBehavior::Omit,
    ),
    section(
        "sources",
        "Sources",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "method",
        "Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const INTEGRITY: &[TemplateSection] = &[
    section(
        "executive-summary",
        "Executive summary",
        SectionRecipe::Summary,
        EmptyBehavior::Always,
    ),
    section(
        "scope",
        "Scope, sources and coverage",
        SectionRecipe::Coverage,
        EmptyBehavior::Always,
    ),
    section(
        "profile",
        "Company profile",
        SectionRecipe::KeyValues,
        EmptyBehavior::Gap,
    ),
    section(
        "financial",
        "Financial performance",
        SectionRecipe::Pivot,
        EmptyBehavior::Gap,
    ),
    section(
        "balance",
        "Balance sheet, leverage and liquidity",
        SectionRecipe::Stub("Balance sheet, leverage, maturity, liquidity and covenant analysis."),
        EmptyBehavior::Gap,
    ),
    section(
        "cash",
        "Cash flow and earnings quality",
        SectionRecipe::Stub("Cash conversion, accruals and working-capital analysis."),
        EmptyBehavior::Gap,
    ),
    section(
        "integrity",
        "Integrity checks",
        SectionRecipe::Checks,
        EmptyBehavior::Gap,
    ),
    section(
        "related",
        "Related parties and concentration",
        SectionRecipe::Relationships,
        EmptyBehavior::Gap,
    ),
    section(
        "peers",
        "Peer comparison",
        SectionRecipe::Stub("Peer selection and comparable-company analysis."),
        EmptyBehavior::Gap,
    ),
    section(
        "market",
        "Market and sector context",
        SectionRecipe::PublicContext,
        EmptyBehavior::Gap,
    ),
    section(
        "risks",
        "Risk register and open questions",
        SectionRecipe::Flags,
        EmptyBehavior::Always,
    ),
    section(
        "appendix.statements",
        "Appendix A · Statements",
        SectionRecipe::DatasetTable,
        EmptyBehavior::Always,
    ),
    section(
        "appendix.thresholds",
        "Appendix B · Definitions and thresholds",
        SectionRecipe::Thresholds,
        EmptyBehavior::Always,
    ),
    section(
        "appendix.sources",
        "Appendix C · Source register",
        SectionRecipe::Sources,
        EmptyBehavior::Always,
    ),
    section(
        "appendix.log",
        "Appendix D · Verification and generation log",
        SectionRecipe::GenerationLog,
        EmptyBehavior::Always,
    ),
    section(
        "appendix.gaps",
        "Appendix E · Data gaps",
        SectionRecipe::Gaps,
        EmptyBehavior::Always,
    ),
    section(
        "appendix.method",
        "Appendix F · Method",
        SectionRecipe::Method,
        EmptyBehavior::Always,
    ),
];

const fn section(
    id: &'static str,
    title: &'static str,
    recipe: SectionRecipe,
    empty: EmptyBehavior,
) -> TemplateSection {
    TemplateSection {
        id,
        title,
        recipe,
        empty,
    }
}

pub fn definition(template: DocumentTemplateId) -> TemplateDefinition {
    match template {
        DocumentTemplateId::IntegrityReview => TemplateDefinition {
            label: "Integrity review",
            subtitle: "A deterministic review of financial performance, integrity signals and open evidence gaps.",
            ranked_metrics: &["net_income", "revenue", "borrowings"],
            analyst_slots: &["Overall assessment", "Risk mitigants and owners"],
            sections: INTEGRITY,
        },
        DocumentTemplateId::InvestmentMemo => TemplateDefinition {
            label: "Investment memo",
            subtitle: "Verified financial evidence, key trends, risks and questions for analyst review.",
            ranked_metrics: &["net_income", "revenue", "borrowings"],
            analyst_slots: &["Thesis and recommendation"],
            sections: MEMO,
        },
        DocumentTemplateId::CreditMemo => TemplateDefinition {
            label: "Credit memo",
            subtitle: "Verified credit evidence, leverage, liquidity and covenant questions.",
            ranked_metrics: &["borrowings", "ebitda", "cash"],
            analyst_slots: &["Credit view and recommendation", "Covenant terms"],
            sections: CREDIT,
        },
        DocumentTemplateId::IcPaper => TemplateDefinition {
            label: "IC paper",
            subtitle: "Decision material grounded in verified evidence with explicit analyst-only judgments.",
            ranked_metrics: &["revenue", "ebitda", "net_income"],
            analyst_slots: &["Decision requested", "Investment thesis", "Recommendation"],
            sections: IC_PAPER,
        },
        DocumentTemplateId::CompanyBrief => TemplateDefinition {
            label: "Company brief",
            subtitle: "A compact, source-linked company and financial snapshot.",
            ranked_metrics: &["revenue", "net_income", "assets"],
            analyst_slots: &[],
            sections: COMPANY_BRIEF,
        },
        DocumentTemplateId::PortfolioOnePager => TemplateDefinition {
            label: "Portfolio one-pager",
            subtitle: "Holdings, concentration and top verified portfolio flags.",
            ranked_metrics: &["weight", "market_value", "return"],
            analyst_slots: &[],
            sections: PORTFOLIO,
        },
        DocumentTemplateId::SurveillanceReport => TemplateDefinition {
            label: "Surveillance report",
            subtitle: "Coverage, findings, blind spots and a reproducible surveillance receipt.",
            ranked_metrics: &["findings", "coverage", "gaps"],
            analyst_slots: &["Finding disposition notes"],
            sections: SURVEILLANCE,
        },
        DocumentTemplateId::RedFlagChecklist => TemplateDefinition {
            label: "Red-flag checklist",
            subtitle: "Ranked findings with evidence and analyst review fields.",
            ranked_metrics: &["findings", "coverage", "gaps"],
            analyst_slots: &["Analyst notes"],
            sections: RED_FLAGS,
        },
        DocumentTemplateId::CheckReport => TemplateDefinition {
            label: "Check report",
            subtitle: "Confirmed, contradicted and unresolved checks with source traceability.",
            ranked_metrics: &["confirmed", "contradicted", "unsupported"],
            analyst_slots: &[],
            sections: CHECK,
        },
        DocumentTemplateId::MarketBrief => TemplateDefinition {
            label: "Market brief",
            subtitle: "A source-attributed market snapshot with verified context.",
            ranked_metrics: &["gdp", "inflation", "interest_rate"],
            analyst_slots: &[],
            sections: MARKET,
        },
        DocumentTemplateId::BoardDeck => TemplateDefinition {
            label: "Board deck",
            subtitle: "A concise evidence-led board summary with editable charts.",
            ranked_metrics: &["revenue", "ebitda", "net_income"],
            analyst_slots: &["Board decision requested"],
            sections: BOARD,
        },
        DocumentTemplateId::DataAppendix => TemplateDefinition {
            label: "Data appendix",
            subtitle: "Resolved values, charts, gaps and source traceability.",
            ranked_metrics: &[],
            analyst_slots: &[],
            sections: DATA_APPENDIX,
        },
    }
}
