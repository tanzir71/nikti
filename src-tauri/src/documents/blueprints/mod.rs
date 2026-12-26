use crate::contracts::{DocumentDepth, DocumentTemplateId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Multiplicity {
    Once,
    PerSegment,
    PerPeer,
    PerFinding,
    PerPeriod,
    PerDocument,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    AnyEvidence,
    Facts { min_periods: u8 },
    Findings,
    Documents { min: u8 },
    Sources { min: u8 },
    IndependentValues { min: u16 },
    Charts,
    Gaps,
    Quotes,
    Relationships,
    Rows,
    Peers,
    PublicContext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotPurpose {
    Lead,
    Explain,
    Compare,
    Caveat,
    Findings,
    Recommendation,
}

#[derive(Debug, Clone, Copy)]
pub struct StubSpec {
    pub would_contain: &'static str,
    pub unlock: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct BlueprintNode {
    pub id: &'static str,
    pub title: &'static str,
    pub min_depth: DocumentDepth,
    pub producers: &'static [&'static str],
    pub requires: &'static [Requirement],
    pub multiplicity: Multiplicity,
    pub slots: &'static [SlotPurpose],
    pub stub: StubSpec,
    pub children: &'static [BlueprintNode],
}

const LEAD: &[SlotPurpose] = &[SlotPurpose::Lead, SlotPurpose::Caveat];
const ANALYSIS: &[SlotPurpose] = &[
    SlotPurpose::Lead,
    SlotPurpose::Explain,
    SlotPurpose::Compare,
    SlotPurpose::Caveat,
];
const SYNTHESIS: &[SlotPurpose] = &[
    SlotPurpose::Lead,
    SlotPurpose::Findings,
    SlotPurpose::Recommendation,
];
const NONE: &[SlotPurpose] = &[];
const CAVEAT: &[SlotPurpose] = &[SlotPurpose::Caveat];
const FINDINGS: &[SlotPurpose] = &[SlotPurpose::Findings, SlotPurpose::Caveat];

const FINANCIAL_CHILDREN: &[BlueprintNode] = &[
    node(
        "financial.income",
        "Income statement",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "financial.margins",
        "Revenue and margins",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "financial.costs",
        "Cost structure",
        &["common_size"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    node(
        "financial.bridge",
        "Net income bridge",
        &["variance_bridge"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    BlueprintNode {
        id: "financial.segments",
        title: "Segments",
        min_depth: DocumentDepth::Full,
        producers: &["segment_analysis"],
        requires: &[Requirement::AnyEvidence],
        multiplicity: Multiplicity::PerSegment,
        slots: ANALYSIS,
        stub: stub("Segment performance and mix.", "Attach segment disclosures"),
        children: &[],
    },
];

const BALANCE_CHILDREN: &[BlueprintNode] = &[
    node(
        "balance.sheet",
        "Balance sheet",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "balance.leverage",
        "Net debt and leverage",
        &["ratio_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    node(
        "balance.maturities",
        "Maturity and refinancing",
        &["maturity_refinancing"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
    node(
        "balance.liquidity",
        "Liquidity",
        &["ratio_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    node(
        "balance.covenants",
        "Covenants",
        &["covenant_headroom"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
];

const CASH_CHILDREN: &[BlueprintNode] = &[
    node(
        "cash.statement",
        "Cash flow",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "cash.conversion",
        "Cash conversion",
        &["cash_conversion"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "cash.accruals",
        "Accruals",
        &["accruals"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "cash.working_capital",
        "Working capital",
        &["working_capital_analysis", "receivables_divergence"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "cash.beneish",
        "Beneish screen",
        &["beneish_m"],
        &[Requirement::Facts { min_periods: 2 }],
        ANALYSIS,
    ),
    node(
        "cash.altman",
        "Altman Z-double-prime",
        &["altman_z_em"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
];

const INTEGRITY_CHILDREN: &[BlueprintNode] = &[
    node(
        "integrity.consistency",
        "Statement consistency",
        &["statement_consistency"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    node(
        "integrity.restatements",
        "Restatements",
        &["restatement_detection"],
        &[Requirement::Documents { min: 2 }],
        ANALYSIS,
    ),
    node(
        "integrity.reconciliation",
        "Cross-source reconciliation",
        &["cross_source_reconciliation"],
        &[Requirement::Sources { min: 2 }],
        ANALYSIS,
    ),
    node(
        "integrity.benford",
        "Benford first-digit screen",
        &["benford_first_digit"],
        &[Requirement::IndependentValues { min: 300 }],
        ANALYSIS,
    ),
    node(
        "integrity.disclosures",
        "Disclosure checklist",
        &["disclosure_checklist"],
        &[Requirement::Documents { min: 1 }],
        ANALYSIS,
    ),
];

const RELATED_CHILDREN: &[BlueprintNode] = &[
    node(
        "related.transactions",
        "Transactions and balances",
        &["related_party_concentration", "related_party_map"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
    node(
        "related.customers",
        "Customer concentration",
        &["customer_concentration"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
];

const INTEGRITY_REVIEW: &[BlueprintNode] = &[
    BlueprintNode {
        id: "executive-summary",
        title: "Executive summary",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[],
        multiplicity: Multiplicity::Once,
        slots: SYNTHESIS,
        stub: stub(
            "Key figures, findings, scorecard and verification gaps.",
            "Add verified evidence",
        ),
        children: &[],
    },
    node(
        "scope",
        "Scope, sources and coverage",
        &["coverage_report", "source_coverage_map"],
        &[Requirement::AnyEvidence],
        LEAD,
    ),
    BlueprintNode {
        id: "profile",
        title: "Company profile",
        min_depth: DocumentDepth::Full,
        producers: &["summarize_filing"],
        requires: &[Requirement::AnyEvidence],
        multiplicity: Multiplicity::Once,
        slots: LEAD,
        stub: stub(
            "Verified identity and filing profile.",
            "Attach a filing or enable identity sources",
        ),
        children: &[],
    },
    BlueprintNode {
        id: "financial",
        title: "Financial performance",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[Requirement::Facts { min_periods: 1 }],
        multiplicity: Multiplicity::Once,
        slots: ANALYSIS,
        stub: stub(
            "Performance, margins, costs, bridge and segments.",
            "Attach financial statements",
        ),
        children: FINANCIAL_CHILDREN,
    },
    BlueprintNode {
        id: "balance",
        title: "Balance sheet, leverage and liquidity",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[Requirement::Facts { min_periods: 1 }],
        multiplicity: Multiplicity::Once,
        slots: ANALYSIS,
        stub: stub(
            "Balance sheet, leverage, maturities, liquidity and covenants.",
            "Attach financial statements and debt notes",
        ),
        children: BALANCE_CHILDREN,
    },
    BlueprintNode {
        id: "cash",
        title: "Cash flow and earnings quality",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[Requirement::Facts { min_periods: 1 }],
        multiplicity: Multiplicity::Once,
        slots: ANALYSIS,
        stub: stub(
            "Cash conversion, accruals, working capital and screens.",
            "Attach cash-flow and balance-sheet evidence",
        ),
        children: CASH_CHILDREN,
    },
    BlueprintNode {
        id: "integrity",
        title: "Integrity checks",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[Requirement::AnyEvidence],
        multiplicity: Multiplicity::Once,
        slots: ANALYSIS,
        stub: stub(
            "Consistency, restatements, reconciliation and disclosure checks.",
            "Attach consecutive filings",
        ),
        children: INTEGRITY_CHILDREN,
    },
    BlueprintNode {
        id: "related",
        title: "Related parties and concentration",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[Requirement::AnyEvidence],
        multiplicity: Multiplicity::PerFinding,
        slots: ANALYSIS,
        stub: stub(
            "Related-party and customer concentration analysis.",
            "Attach related-party and concentration notes",
        ),
        children: RELATED_CHILDREN,
    },
    BlueprintNode {
        id: "peers",
        title: "Peer comparison",
        min_depth: DocumentDepth::Standard,
        producers: &["peer_comparison"],
        requires: &[Requirement::Peers],
        multiplicity: Multiplicity::PerPeer,
        slots: ANALYSIS,
        stub: stub("Comparable-company metrics and dot plots.", "Pick peers"),
        children: &[],
    },
    BlueprintNode {
        id: "market",
        title: "Market and sector context",
        min_depth: DocumentDepth::Full,
        producers: &["sector_environment"],
        requires: &[Requirement::PublicContext],
        multiplicity: Multiplicity::Once,
        slots: LEAD,
        stub: stub(
            "Public macro and sector observations.",
            "Refresh Saudi data",
        ),
        children: &[],
    },
    BlueprintNode {
        id: "risks",
        title: "Risk register and open questions",
        min_depth: DocumentDepth::Standard,
        producers: &[],
        requires: &[],
        multiplicity: Multiplicity::PerFinding,
        slots: SYNTHESIS,
        stub: stub(
            "Ranked findings, mitigant slots and open questions.",
            "Add verified findings",
        ),
        children: &[],
    },
    node(
        "appendix.statements",
        "Appendix A · Statements",
        &[],
        &[Requirement::Facts { min_periods: 1 }],
        LEAD,
    ),
    BlueprintNode {
        id: "appendix.thresholds",
        title: "Appendix B · Definitions and thresholds",
        min_depth: DocumentDepth::Full,
        producers: &[],
        requires: &[],
        multiplicity: Multiplicity::Once,
        slots: LEAD,
        stub: stub("Definitions and thresholds.", "No action required"),
        children: &[],
    },
    node(
        "appendix.sources",
        "Appendix C · Source register",
        &[],
        &[Requirement::AnyEvidence],
        LEAD,
    ),
    BlueprintNode {
        id: "appendix.log",
        title: "Appendix D · Verification and generation log",
        min_depth: DocumentDepth::Full,
        producers: &[],
        requires: &[],
        multiplicity: Multiplicity::Once,
        slots: LEAD,
        stub: stub("Verification and generation log.", "No action required"),
        children: &[],
    },
    BlueprintNode {
        id: "appendix.gaps",
        title: "Appendix E · Data gaps",
        min_depth: DocumentDepth::Full,
        producers: &[],
        requires: &[],
        multiplicity: Multiplicity::Once,
        slots: LEAD,
        stub: stub("Data gaps.", "No action required"),
        children: &[],
    },
    BlueprintNode {
        id: "appendix.method",
        title: "Appendix F · Method",
        min_depth: DocumentDepth::Full,
        producers: &[],
        requires: &[],
        multiplicity: Multiplicity::Once,
        slots: LEAD,
        stub: stub("Method.", "No action required"),
        children: &[],
    },
];

const INVESTMENT_MEMO: &[BlueprintNode] = &[
    brief_node("summary", "Summary", &[], &[], NONE),
    brief_node(
        "key-figures",
        "Key figures",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        NONE,
    ),
    brief_node(
        "main-series",
        "Main series",
        &["trend_analysis"],
        &[Requirement::Charts],
        NONE,
    ),
    brief_node(
        "risk-flags",
        "Risk flags",
        &["integrity_checks"],
        &[Requirement::Findings],
        NONE,
    ),
    brief_node("open-questions", "Open questions", &[], &[], NONE),
    brief_node(
        "source-notes",
        "Source notes",
        &["summarize_filing"],
        &[Requirement::Quotes],
        NONE,
    ),
    brief_node(
        "relationships",
        "Relationships",
        &["related_party_map"],
        &[Requirement::Relationships],
        NONE,
    ),
    brief_node("data-gaps", "Data gaps", &[], &[Requirement::Gaps], NONE),
    brief_node("sources", "Sources", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const CREDIT_MEMO: &[BlueprintNode] = &[
    brief_node("summary", "Summary", &[], &[], LEAD),
    brief_node(
        "key-figures",
        "Key figures",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    brief_node(
        "leverage",
        "Leverage and coverage",
        &["ratio_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    brief_node(
        "covenants",
        "Covenants",
        &["covenant_headroom"],
        &[Requirement::AnyEvidence],
        CAVEAT,
    ),
    brief_node(
        "liquidity",
        "Liquidity and maturities",
        &["maturity_refinancing"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
    brief_node(
        "main-series",
        "Main series",
        &["trend_analysis"],
        &[Requirement::Charts],
        ANALYSIS,
    ),
    brief_node(
        "risk-flags",
        "Risk flags",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node("open-questions", "Open questions", &[], &[], NONE),
    brief_node(
        "relationships",
        "Relationships",
        &["related_party_map"],
        &[Requirement::Relationships],
        ANALYSIS,
    ),
    brief_node("data-gaps", "Data gaps", &[], &[Requirement::Gaps], CAVEAT),
    brief_node("sources", "Sources", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const IC_PAPER: &[BlueprintNode] = &[
    brief_node("executive-summary", "Executive summary", &[], &[], LEAD),
    brief_node(
        "snapshot",
        "Snapshot",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    brief_node(
        "thesis",
        "Thesis and merits",
        &[],
        &[Requirement::AnyEvidence],
        LEAD,
    ),
    brief_node(
        "risks",
        "Key risks and mitigants",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node(
        "open-questions",
        "Open questions and missing evidence",
        &[],
        &[],
        CAVEAT,
    ),
    brief_node(
        "financials",
        "Financials",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    brief_node(
        "charts",
        "Financial trends",
        &["trend_analysis"],
        &[Requirement::Charts],
        &[SlotPurpose::Compare],
    ),
    brief_node(
        "valuation",
        "Valuation inputs",
        &["dcf_scaffold"],
        &[Requirement::Peers],
        CAVEAT,
    ),
    brief_node("recommendation", "Recommendation", &[], &[], NONE),
    brief_node("traceability", "Evidence and traceability", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const COMPANY_BRIEF: &[BlueprintNode] = &[
    brief_node(
        "profile",
        "Profile",
        &["summarize_filing"],
        &[Requirement::AnyEvidence],
        LEAD,
    ),
    brief_node(
        "financial-snapshot",
        "Financial snapshot",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    brief_node(
        "main-series",
        "Main series",
        &["trend_analysis"],
        &[Requirement::Charts],
        &[SlotPurpose::Compare],
    ),
    brief_node(
        "recent-filings",
        "Recent filings",
        &["summarize_filing"],
        &[Requirement::Quotes],
        LEAD,
    ),
    brief_node(
        "flags",
        "Flags",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node("sources", "Sources", &[], &[], NONE),
];

const PORTFOLIO_ONE_PAGER: &[BlueprintNode] = &[
    brief_node(
        "holdings",
        "Holdings",
        &["portfolio_reconciliation"],
        &[Requirement::AnyEvidence],
        &[SlotPurpose::Compare],
    ),
    brief_node(
        "concentration",
        "Concentration",
        &["portfolio_concentration"],
        &[Requirement::Charts],
        &[SlotPurpose::Compare],
    ),
    brief_node(
        "flags",
        "Top flags",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node("sources", "Sources", &[], &[], NONE),
];

const SURVEILLANCE_REPORT: &[BlueprintNode] = &[
    brief_node("summary", "Summary", &[], &[], LEAD),
    brief_node(
        "coverage",
        "Coverage and blind spots",
        &["coverage_report"],
        &[Requirement::AnyEvidence],
        CAVEAT,
    ),
    brief_node(
        "findings",
        "Findings",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node(
        "dismissals",
        "Dismissals",
        &[],
        &[Requirement::Rows],
        CAVEAT,
    ),
    brief_node("data-gaps", "Data gaps", &[], &[Requirement::Gaps], CAVEAT),
    brief_node("receipt", "Receipt", &[], &[], NONE),
    brief_node("sources", "Sources", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const RED_FLAG_CHECKLIST: &[BlueprintNode] = &[
    brief_node("summary", "Summary", &[], &[], LEAD),
    brief_node(
        "checklist",
        "Red-flag checklist",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node("sources", "Sources", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const CHECK_REPORT: &[BlueprintNode] = &[
    brief_node("summary", "Summary", &[], &[], LEAD),
    brief_node(
        "checks",
        "Checks",
        &["check_results"],
        &[Requirement::AnyEvidence],
        FINDINGS,
    ),
    brief_node(
        "differences",
        "Differences",
        &["cross_source_reconciliation"],
        &[Requirement::Sources { min: 2 }],
        &[SlotPurpose::Compare],
    ),
    brief_node("unchecked", "Unchecked items", &[], &[], CAVEAT),
    brief_node("sources", "Sources", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const MARKET_BRIEF: &[BlueprintNode] = &[
    brief_node(
        "key-figures",
        "Key figures",
        &["trend_analysis"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
    brief_node("summary", "Summary", &[], &[], LEAD),
    brief_node(
        "charts",
        "Charts",
        &["trend_analysis"],
        &[Requirement::Charts],
        &[SlotPurpose::Compare],
    ),
    brief_node(
        "context",
        "Context",
        &["peer_comparison"],
        &[Requirement::PublicContext],
        &[SlotPurpose::Compare],
    ),
    brief_node("sources", "Sources and attribution", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const BOARD_DECK: &[BlueprintNode] = &[
    brief_node(
        "key-figures",
        "Key figures",
        &["trend_analysis"],
        &[Requirement::Facts { min_periods: 1 }],
        ANALYSIS,
    ),
    brief_node(
        "charts",
        "Key series",
        &["trend_analysis"],
        &[Requirement::Charts],
        &[SlotPurpose::Compare],
    ),
    brief_node(
        "flags",
        "Flags",
        &["integrity_checks"],
        &[Requirement::Findings],
        FINDINGS,
    ),
    brief_node("open-questions", "Open questions", &[], &[], CAVEAT),
    brief_node("sources", "Sources", &[], &[], NONE),
];

const DATA_APPENDIX: &[BlueprintNode] = &[
    brief_node(
        "resolved-data",
        "Resolved data",
        &["resolved_data"],
        &[Requirement::AnyEvidence],
        ANALYSIS,
    ),
    brief_node(
        "charts",
        "Charts",
        &["trend_analysis"],
        &[Requirement::Charts],
        &[SlotPurpose::Compare],
    ),
    brief_node("data-gaps", "Data gaps", &[], &[Requirement::Gaps], CAVEAT),
    brief_node("sources", "Sources", &[], &[], NONE),
    brief_node("method", "Method", &[], &[], NONE),
];

const fn node(
    id: &'static str,
    title: &'static str,
    producers: &'static [&'static str],
    requires: &'static [Requirement],
    slots: &'static [SlotPurpose],
) -> BlueprintNode {
    BlueprintNode {
        id,
        title,
        min_depth: DocumentDepth::Standard,
        producers,
        requires,
        multiplicity: Multiplicity::Once,
        slots,
        stub: stub(
            "Verified analysis for this section.",
            "Provide the missing evidence",
        ),
        children: &[],
    }
}

const fn brief_node(
    id: &'static str,
    title: &'static str,
    producers: &'static [&'static str],
    requires: &'static [Requirement],
    slots: &'static [SlotPurpose],
) -> BlueprintNode {
    BlueprintNode {
        id,
        title,
        min_depth: DocumentDepth::Brief,
        producers,
        requires,
        multiplicity: Multiplicity::Once,
        slots,
        stub: stub(
            "Verified analysis for this section.",
            "Provide the missing evidence",
        ),
        children: &[],
    }
}

const fn stub(would_contain: &'static str, unlock: &'static str) -> StubSpec {
    StubSpec {
        would_contain,
        unlock,
    }
}

pub fn for_template(template: DocumentTemplateId) -> &'static [BlueprintNode] {
    match template {
        DocumentTemplateId::IntegrityReview => INTEGRITY_REVIEW,
        DocumentTemplateId::InvestmentMemo => INVESTMENT_MEMO,
        DocumentTemplateId::CreditMemo => CREDIT_MEMO,
        DocumentTemplateId::IcPaper => IC_PAPER,
        DocumentTemplateId::CompanyBrief => COMPANY_BRIEF,
        DocumentTemplateId::PortfolioOnePager => PORTFOLIO_ONE_PAGER,
        DocumentTemplateId::SurveillanceReport => SURVEILLANCE_REPORT,
        DocumentTemplateId::RedFlagChecklist => RED_FLAG_CHECKLIST,
        DocumentTemplateId::CheckReport => CHECK_REPORT,
        DocumentTemplateId::MarketBrief => MARKET_BRIEF,
        DocumentTemplateId::BoardDeck => BOARD_DECK,
        DocumentTemplateId::DataAppendix => DATA_APPENDIX,
    }
}

pub fn slot_purposes(template: DocumentTemplateId, node_id: &str) -> &'static [SlotPurpose] {
    fn find(nodes: &'static [BlueprintNode], node_id: &str) -> Option<&'static [SlotPurpose]> {
        nodes.iter().find_map(|node| {
            (node.id == node_id)
                .then_some(node.slots)
                .or_else(|| find(node.children, node_id))
        })
    }

    find(for_template(template), node_id).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_document_template_has_a_typed_blueprint() {
        for template in [
            DocumentTemplateId::IntegrityReview,
            DocumentTemplateId::InvestmentMemo,
            DocumentTemplateId::CreditMemo,
            DocumentTemplateId::IcPaper,
            DocumentTemplateId::CompanyBrief,
            DocumentTemplateId::PortfolioOnePager,
            DocumentTemplateId::SurveillanceReport,
            DocumentTemplateId::RedFlagChecklist,
            DocumentTemplateId::CheckReport,
            DocumentTemplateId::MarketBrief,
            DocumentTemplateId::BoardDeck,
            DocumentTemplateId::DataAppendix,
        ] {
            let blueprint = for_template(template);
            assert!(!blueprint.is_empty(), "missing blueprint for {template:?}");
            assert!(blueprint.iter().all(|node| !node.id.is_empty()));
        }
    }
}
