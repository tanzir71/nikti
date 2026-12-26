use super::{Check, CheckContext, CheckOutcome, Requirement};
use crate::contracts::CheckFamily;
pub struct RegisteredCheck {
    pub id: &'static str,
    pub title: &'static str,
    pub family: CheckFamily,
    pub parameters: &'static [&'static str],
}
pub static CHECKS: &[RegisteredCheck] = &[
    RegisteredCheck {
        id: "currency_normalization",
        title: "Cited ECB closing-rate comparison",
        family: CheckFamily::CrossSource,
        parameters: &["model_id"],
    },
    RegisteredCheck {
        id: "statement_footing",
        title: "Statement footing",
        family: CheckFamily::InternalConsistency,
        parameters: &["tolerance"],
    },
    RegisteredCheck {
        id: "cross_foot",
        title: "Assets equal liabilities and equity",
        family: CheckFamily::InternalConsistency,
        parameters: &["tolerance"],
    },
    RegisteredCheck {
        id: "period_continuity",
        title: "Period continuity",
        family: CheckFamily::InternalConsistency,
        parameters: &["maxGapDays"],
    },
    RegisteredCheck {
        id: "unit_scale_coherence",
        title: "Unit and scale coherence",
        family: CheckFamily::InternalConsistency,
        parameters: &[],
    },
    RegisteredCheck {
        id: "referential_integrity",
        title: "Edge endpoint integrity",
        family: CheckFamily::InternalConsistency,
        parameters: &[],
    },
    RegisteredCheck {
        id: "adapter_shape_stable",
        title: "Adapter shape stability",
        family: CheckFamily::InternalConsistency,
        parameters: &[],
    },
    RegisteredCheck {
        id: "model_cross_source",
        title: "Independent source agreement",
        family: CheckFamily::CrossSource,
        parameters: &["model_id", "minimumSources"],
    },
    RegisteredCheck {
        id: "revenue_cross_source",
        title: "Revenue source agreement",
        family: CheckFamily::CrossSource,
        parameters: &["minimumSources"],
    },
    RegisteredCheck {
        id: "source_staleness",
        title: "Source staleness",
        family: CheckFamily::Freshness,
        parameters: &["maxAgeDays"],
    },
    RegisteredCheck {
        id: "filing_freshness",
        title: "Filing freshness",
        family: CheckFamily::Freshness,
        parameters: &["maxAgeDays"],
    },
    RegisteredCheck {
        id: "coverage_completeness",
        title: "Canonical model coverage",
        family: CheckFamily::Freshness,
        parameters: &[],
    },
    RegisteredCheck {
        id: "document_claims",
        title: "Document claims against sources",
        family: CheckFamily::ClaimVsSource,
        parameters: &["documentScope"],
    },
    RegisteredCheck {
        id: "memo_claims",
        title: "Memo claims against sources",
        family: CheckFamily::ClaimVsSource,
        parameters: &["documentScope"],
    },
];
pub fn get(id: &str) -> Option<&'static RegisteredCheck> {
    CHECKS.iter().find(|c| c.id == id)
}
impl Check for RegisteredCheck {
    fn version(&self) -> &'static str {
        match self.id {
            "statement_footing"
            | "cross_foot"
            | "model_cross_source"
            | "revenue_cross_source"
            | "document_claims"
            | "memo_claims" => "2",
            _ => "1",
        }
    }
    fn id(&self) -> &'static str {
        self.id
    }
    fn title(&self) -> &'static str {
        self.title
    }
    fn family(&self) -> CheckFamily {
        self.family
    }
    fn requires(&self) -> Vec<Requirement> {
        match self.id {
            "statement_footing" => vec![Requirement::AnyModel {
                ids: crate::models::statements::FOOTINGS
                    .iter()
                    .map(|rule| rule.total)
                    .collect(),
            }],
            "cross_foot" => vec![
                Requirement::Model {
                    id: "balance_sheet.total_assets",
                    periods: 1,
                },
                Requirement::Model {
                    id: "balance_sheet.total_liabilities",
                    periods: 1,
                },
                Requirement::Model {
                    id: "balance_sheet.total_equity",
                    periods: 1,
                },
            ],
            "model_cross_source" | "revenue_cross_source" => {
                vec![Requirement::Sources { minimum: 2 }]
            }
            "referential_integrity" => vec![Requirement::GraphEdges { kinds: vec![] }],
            "document_claims" | "memo_claims" => vec![Requirement::IndexedDocuments],
            "currency_normalization"
            | "period_continuity"
            | "unit_scale_coherence"
            | "filing_freshness" => vec![Requirement::Facts],
            "coverage_completeness" => vec![Requirement::EntityScope],
            "source_staleness" => vec![Requirement::SourceRecords],
            "adapter_shape_stable" => vec![Requirement::AdapterContracts],
            _ => vec![],
        }
    }
    fn run(&self, ctx: &CheckContext<'_>) -> CheckOutcome {
        if self.id == "currency_normalization" {
            return super::fx::run(self, ctx);
        }
        match self.family {
            CheckFamily::InternalConsistency => super::consistency::run(self, ctx),
            CheckFamily::CrossSource => super::reconcile::run(self, ctx),
            CheckFamily::Freshness => super::freshness::run(self, ctx),
            CheckFamily::ClaimVsSource => super::claim::run(self, ctx),
        }
    }
}
