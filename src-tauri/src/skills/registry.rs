use crate::contracts::{
    ArtifactKind, Maturity, ParamKind, ParamSpec, Requirement, SkillCategory, SkillManifest,
};

#[derive(Clone, Copy)]
struct SkillDefinition {
    id: &'static str,
    category: SkillCategory,
    offline: bool,
    narrates: bool,
    outputs: &'static [ArtifactKind],
    description: &'static str,
    requires: fn() -> Vec<Requirement>,
}

macro_rules! skill {
    ($id:literal, $category:ident, $offline:literal, $narrates:literal, [$($output:ident),*], $description:literal) => {
        SkillDefinition {
            id: $id,
            category: SkillCategory::$category,
            offline: $offline,
            narrates: $narrates,
            outputs: &[$(ArtifactKind::$output),*],
            description: $description,
            requires: || requirements_for($id, $offline, $narrates),
        }
    };
}

const SKILLS: &[SkillDefinition] = &[
    skill!(
        "extract_matrix",
        Extraction,
        false,
        true,
        [Xlsx, Docx],
        "Build a cited question-by-document extraction grid."
    ),
    skill!(
        "extract_financials",
        Extraction,
        false,
        false,
        [Xlsx],
        "Extract statement line items with page and rectangle provenance."
    ),
    skill!(
        "table_extraction",
        Extraction,
        true,
        false,
        [Xlsx],
        "Recover filing tables from PDF geometry without model inference."
    ),
    skill!(
        "normalize_statements",
        Extraction,
        false,
        false,
        [Xlsx],
        "Map statement rows onto the local chart of accounts."
    ),
    skill!(
        "reconcile_sources",
        Extraction,
        true,
        false,
        [Xlsx, Docx],
        "Compare the same metric across sources and expose exact disagreements."
    ),
    skill!(
        "entity_resolution_review",
        Extraction,
        false,
        false,
        [Markdown],
        "Review proposed entity aliases before applying a merge."
    ),
    skill!(
        "ocr_backfill",
        Extraction,
        true,
        false,
        [Markdown],
        "OCR scanned filings and re-index spans with confidence metadata."
    ),
    skill!(
        "peer_comparison",
        Analysis,
        false,
        true,
        [Xlsx, Docx],
        "Compare peers on exact metrics, ranks, quartiles, and deltas."
    ),
    skill!(
        "comps_table",
        Analysis,
        false,
        false,
        [Xlsx],
        "Build a sourced trading-comparables table from cached figures."
    ),
    skill!(
        "ratio_analysis",
        Analysis,
        false,
        true,
        [Xlsx, Docx],
        "Compute governed financial ratios from exact decimal inputs."
    ),
    skill!(
        "dupont_decomposition",
        Analysis,
        true,
        false,
        [Xlsx],
        "Run a three- or five-step DuPont identity with reconciliation."
    ),
    skill!(
        "trend_analysis",
        Analysis,
        false,
        true,
        [Docx],
        "Compute period trends, growth, rolling measures, and inflections."
    ),
    skill!(
        "variance_bridge",
        Analysis,
        false,
        false,
        [Xlsx, Svg],
        "Build a waterfall bridge that hard-fails unless it closes."
    ),
    skill!(
        "common_size",
        Analysis,
        false,
        false,
        [Xlsx, Docx],
        "Express statement rows against a verified base line item."
    ),
    skill!(
        "period_delta",
        Analysis,
        true,
        false,
        [Xlsx],
        "Calculate exact absolute and relative changes between two periods."
    ),
    skill!(
        "working_capital_analysis",
        Analysis,
        true,
        false,
        [Xlsx],
        "Compute DSO, DIO, DPO, and the cash conversion cycle."
    ),
    skill!(
        "cash_flow_quality",
        Analysis,
        false,
        true,
        [Xlsx, Docx],
        "Screen accruals, cash conversion, and capital intensity."
    ),
    skill!(
        "segment_analysis",
        Analysis,
        false,
        false,
        [Xlsx],
        "Compare reported segments by contribution and growth."
    ),
    skill!(
        "growth_decomposition",
        Analysis,
        false,
        false,
        [Xlsx, Svg],
        "Decompose growth into verified volume, price, and mix drivers."
    ),
    skill!(
        "sensitivity_table",
        Analysis,
        true,
        false,
        [Xlsx],
        "Generate a deterministic two-variable sensitivity grid."
    ),
    skill!(
        "scenario_model",
        Analysis,
        false,
        false,
        [Xlsx],
        "Build scenarios from explicit, user-editable assumptions."
    ),
    skill!(
        "dcf_scaffold",
        Analysis,
        false,
        false,
        [Xlsx],
        "Create a DCF structure with real historicals and blank assumptions."
    ),
    skill!(
        "red_flag_checklist",
        Surveillance,
        false,
        true,
        [Docx, Xlsx],
        "Package deterministic detector flags into a review checklist."
    ),
    skill!(
        "coverage_report",
        Surveillance,
        true,
        false,
        [Docx, Xlsx],
        "Report requested versus available coverage and blind spots."
    ),
    skill!(
        "blind_spot_report",
        Surveillance,
        false,
        true,
        [Docx],
        "Summarize deterministic surveillance blind spots."
    ),
    skill!(
        "related_party_map",
        Surveillance,
        false,
        true,
        [Svg, Xlsx, Docx],
        "Trace reviewed related-party paths and exposures."
    ),
    skill!(
        "beneficial_ownership_trace",
        Surveillance,
        true,
        false,
        [Svg, Docx],
        "Follow ownership chains and mark unknown endpoints as gaps."
    ),
    skill!(
        "circular_transaction_trace",
        Surveillance,
        true,
        false,
        [Svg, Xlsx],
        "Detect and export cycles in transaction relationships."
    ),
    skill!(
        "concentration_analysis",
        Surveillance,
        true,
        false,
        [Xlsx, Svg],
        "Calculate top-N share and HHI with weight reconciliation."
    ),
    skill!(
        "covenant_monitor",
        Surveillance,
        true,
        false,
        [Xlsx, Docx],
        "Test user-defined covenant thresholds and headroom."
    ),
    skill!(
        "going_concern_screen",
        Surveillance,
        false,
        true,
        [Docx],
        "Run a governed going-concern indicator battery."
    ),
    skill!(
        "earnings_quality_screen",
        Surveillance,
        false,
        true,
        [Xlsx, Docx],
        "Screen accruals, receivables divergence, and one-offs."
    ),
    skill!(
        "anomaly_timeline",
        Surveillance,
        false,
        true,
        [Xlsx, Svg],
        "Rank deterministic metric step-changes on a timeline."
    ),
    skill!(
        "audit_receipt",
        Surveillance,
        true,
        false,
        [Pdf],
        "Generate a hashed minimal-disclosure verification receipt."
    ),
    skill!(
        "document_qa",
        Research,
        false,
        true,
        [Markdown],
        "Answer document questions through the grounded citation loop."
    ),
    skill!(
        "summarize_filing",
        Research,
        false,
        true,
        [Docx, Markdown],
        "Create section-level cited filing summaries."
    ),
    skill!(
        "filing_diff",
        Research,
        false,
        true,
        [Docx, Xlsx],
        "Diff narrative sections and financial statements between filings."
    ),
    skill!(
        "thematic_search",
        Research,
        false,
        false,
        [Xlsx],
        "Search a corpus and group page-level cited results by theme."
    ),
    skill!(
        "transcript_analysis",
        Research,
        false,
        true,
        [Docx, Xlsx],
        "Segment speakers, group topics, and preserve exact quotes."
    ),
    skill!(
        "citation_audit",
        Research,
        true,
        false,
        [Docx],
        "Re-resolve artifact citations and flag stale or broken sources."
    ),
    skill!(
        "source_coverage_map",
        Research,
        true,
        false,
        [Xlsx, Svg],
        "Map entity, period, and document-type coverage."
    ),
    skill!(
        "export_memo",
        Deliverable,
        false,
        true,
        [Docx, Pdf],
        "Render a cited memo from verified thread material."
    ),
    skill!(
        "export_workbook",
        Deliverable,
        true,
        false,
        [Xlsx],
        "Export exact values, formulas, provenance, and native charts."
    ),
    skill!(
        "export_report_pdf",
        Deliverable,
        true,
        false,
        [Pdf],
        "Typeset a deterministic report PDF from resolved blocks."
    ),
    skill!(
        "generate_chart",
        Deliverable,
        true,
        false,
        [Png, Svg],
        "Render a deterministic chart from a verified dataset."
    ),
    skill!(
        "investment_memo",
        Deliverable,
        false,
        true,
        [Docx, Pdf],
        "Draft an investment memo with sourced figures and open questions."
    ),
    skill!(
        "credit_memo",
        Deliverable,
        false,
        true,
        [Docx, Pdf],
        "Draft a credit memo with computed ratios and covenant tables."
    ),
    skill!(
        "ic_paper",
        Deliverable,
        false,
        true,
        [Docx, Pdf],
        "Assemble an investment-committee paper with explicit decision inputs."
    ),
    skill!(
        "company_profile",
        Deliverable,
        false,
        true,
        [Pdf, Docx],
        "Create a sourced company tearsheet."
    ),
    skill!(
        "portfolio_one_pager",
        Deliverable,
        false,
        true,
        [Pdf, Png],
        "Create a reconciled one-page portfolio overview."
    ),
    skill!(
        "board_deck",
        Deliverable,
        false,
        true,
        [Pptx, Pdf],
        "Assemble a board-ready slide sequence from verified content."
    ),
    skill!(
        "pitch_pack",
        Deliverable,
        false,
        false,
        [Pdf],
        "Compose existing artifacts into a controlled pitch pack."
    ),
    skill!(
        "data_room_index",
        Deliverable,
        true,
        false,
        [Xlsx, Pdf],
        "Inventory local data-room files with hashes and coverage."
    ),
    skill!(
        "draft_summary_email",
        Deliverable,
        false,
        true,
        [Markdown],
        "Draft a figure-safe summary email from cited cards."
    ),
    skill!(
        "scheduled_surveillance",
        Automation,
        true,
        false,
        [Docx],
        "Run detectors on a cadence and notify only on new findings."
    ),
    skill!(
        "watchlist_monitor",
        Automation,
        true,
        false,
        [Xlsx],
        "Monitor user-defined metric thresholds across a watchlist."
    ),
    skill!(
        "saved_view",
        Automation,
        true,
        false,
        [Markdown],
        "Persist a terminal result as a refreshable live view."
    ),
    skill!(
        "batch_apply",
        Automation,
        true,
        false,
        [Xlsx, Docx],
        "Apply a registered skill across entities with explicit per-entity gaps."
    ),
    skill!(
        "artifact_compare",
        Automation,
        true,
        false,
        [Xlsx, Docx],
        "Diff two compatible artifact datasets cell by cell."
    ),
    skill!(
        "skill_recipe",
        Automation,
        true,
        false,
        [Markdown],
        "Compose vetted skills into a declarative reusable recipe."
    ),
];

const EXECUTABLE_SKILLS: &[&str] = &[
    "coverage_report",
    "source_coverage_map",
    "data_room_index",
    "citation_audit",
    "export_workbook",
    "peer_comparison",
    "ratio_analysis",
    "period_delta",
    "generate_chart",
    "common_size",
    "trend_analysis",
    "dupont_decomposition",
    "working_capital_analysis",
    "cash_flow_quality",
    "earnings_quality_screen",
    "anomaly_timeline",
    "going_concern_screen",
    "growth_decomposition",
    "red_flag_checklist",
    "filing_diff",
    "export_memo",
    "variance_bridge",
    "dcf_scaffold",
    "extract_matrix",
    "related_party_map",
    "concentration_analysis",
    "investment_memo",
    "comps_table",
    "scenario_model",
    "blind_spot_report",
    "audit_receipt",
    "thematic_search",
    "export_report_pdf",
    "draft_summary_email",
    "credit_memo",
    "ic_paper",
    "company_profile",
    "pitch_pack",
    "artifact_compare",
    "beneficial_ownership_trace",
    "circular_transaction_trace",
    "extract_financials",
    "table_extraction",
    "normalize_statements",
    "reconcile_sources",
    "segment_analysis",
    "sensitivity_table",
    "covenant_monitor",
    "summarize_filing",
    "transcript_analysis",
    "portfolio_one_pager",
    "entity_resolution_review",
    "ocr_backfill",
    "document_qa",
    "board_deck",
    "scheduled_surveillance",
    "watchlist_monitor",
    "saved_view",
    "batch_apply",
    "skill_recipe",
];

pub fn is_executable(id: &str) -> bool {
    EXECUTABLE_SKILLS.contains(&id)
}

pub fn list() -> Vec<SkillManifest> {
    SKILLS
        .iter()
        .map(|skill| {
            let title = title_case(skill.id);
            let mut keywords = skill.id.split('_').map(str::to_owned).collect::<Vec<_>>();
            keywords.push(category_keyword(skill.category).into());
            keywords.sort();
            keywords.dedup();
            let mut outputs = skill.outputs.to_vec();
            if outputs.contains(&ArtifactKind::Docx) && !outputs.contains(&ArtifactKind::Pdf) {
                outputs.push(ArtifactKind::Pdf);
            }
            SkillManifest {
                id: skill.id.into(),
                title: title.clone(),
                description: skill.description.into(),
                category: skill.category,
                keywords,
                outputs,
                requires: (skill.requires)(),
                requires_inference: !skill.offline,
                narrates: skill.narrates,
                example_prompt: example_prompt(skill.id, &title),
                maturity: if matches!(
                    skill.id,
                    "coverage_report"
                        | "source_coverage_map"
                        | "data_room_index"
                        | "citation_audit"
                        | "export_workbook"
                ) {
                    Maturity::Stable
                } else if is_executable(skill.id) {
                    Maturity::Beta
                } else {
                    Maturity::Experimental
                },
                params: params_for(skill.id),
                shares_engine_with: shared_engine(skill.id).map(str::to_owned),
            }
        })
        .collect()
}

fn requirements_for(id: &str, offline: bool, narrates: bool) -> Vec<Requirement> {
    let mut requirements = Vec::new();
    match id {
        "peer_comparison" | "comps_table" => {
            requirements.push(Requirement::EntityFacts { min_periods: 1 });
            requirements.push(Requirement::Peers { min: 2 });
        }
        "trend_analysis" => requirements.push(Requirement::EntityFacts { min_periods: 3 }),
        "variance_bridge" | "period_delta" | "growth_decomposition" => {
            requirements.push(Requirement::EntityFacts { min_periods: 2 });
        }
        "summarize_filing" | "document_qa" | "extract_matrix" | "extract_financials"
        | "table_extraction" | "ocr_backfill" | "citation_audit" => {
            requirements.push(Requirement::Documents { min: 1 });
        }
        "filing_diff" => requirements.push(Requirement::Documents { min: 2 }),
        "portfolio_one_pager" | "concentration_analysis" => {
            requirements.push(Requirement::Workbook);
        }
        "related_party_map" => requirements.push(Requirement::Edges {
            kinds: vec!["related_party".into()],
        }),
        "beneficial_ownership_trace" => requirements.push(Requirement::Edges {
            kinds: vec!["owns".into(), "controls".into()],
        }),
        "circular_transaction_trace" => requirements.push(Requirement::Edges {
            kinds: vec!["transacts_with".into()],
        }),
        "red_flag_checklist" => requirements.push(Requirement::Findings),
        "export_memo"
        | "export_report_pdf"
        | "investment_memo"
        | "credit_memo"
        | "ic_paper"
        | "board_deck"
        | "pitch_pack"
        | "draft_summary_email" => {
            requirements.push(Requirement::VerifiedCards { min: 3 });
        }
        "coverage_report" | "source_coverage_map" | "data_room_index" | "saved_view" => {}
        _ if matches!(
            id,
            "ratio_analysis"
                | "dupont_decomposition"
                | "common_size"
                | "working_capital_analysis"
                | "cash_flow_quality"
                | "segment_analysis"
                | "sensitivity_table"
                | "scenario_model"
                | "dcf_scaffold"
                | "earnings_quality_screen"
                | "anomaly_timeline"
                | "going_concern_screen"
                | "company_profile"
                | "generate_chart"
        ) =>
        {
            requirements.push(Requirement::EntityFacts { min_periods: 1 })
        }
        _ => {}
    }
    if !offline && narrates {
        requirements.push(Requirement::Model);
    }
    requirements
}

fn title_case(id: &str) -> String {
    id.split('_')
        .map(|word| {
            if let Some(acronym) = match word {
                "dcf" => Some("DCF"),
                "ocr" => Some("OCR"),
                "ic" => Some("IC"),
                "hhi" => Some("HHI"),
                "kpi" => Some("KPI"),
                "xlsx" => Some("XLSX"),
                "pdf" => Some("PDF"),
                _ => None,
            } {
                return acronym.to_owned();
            }
            let mut characters = word.chars();
            characters.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + characters.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn params_for(id: &str) -> Vec<ParamSpec> {
    let mut params = vec![ParamSpec {
        id: "entity".into(),
        label: "Entity".into(),
        kind: ParamKind::Entity,
        required: !matches!(
            id,
            "coverage_report" | "source_coverage_map" | "data_room_index"
        ),
        hint: "Company, portfolio, or country".into(),
    }];
    if id.contains("peer") || id.contains("comparison") || id.contains("benchmark") {
        params.push(ParamSpec {
            id: "peers".into(),
            label: "Peers".into(),
            kind: ParamKind::Peers,
            required: true,
            hint: "One or more comparison entities".into(),
        });
    }
    params.push(ParamSpec {
        id: "period".into(),
        label: "Period".into(),
        kind: ParamKind::Period,
        required: false,
        hint: "For example FY2022–FY2024 or latest".into(),
    });
    if id.contains("threshold") || id.contains("anomaly") || id.contains("monitor") {
        params.push(ParamSpec {
            id: "threshold".into(),
            label: "Threshold".into(),
            kind: ParamKind::Threshold,
            required: false,
            hint: "Exact alert or materiality threshold".into(),
        });
    }
    params
}

fn example_prompt(id: &str, title: &str) -> String {
    match id {
        "peer_comparison" => "Compare Al Rajhi and SNB net income FY2022–FY2024".into(),
        "dcf_scaffold" => "Build a DCF scaffold for Aramco using FY2024 as the base period".into(),
        "variance_bridge" => "Build a revenue variance bridge for FY2023 to FY2024".into(),
        "coverage_report" => "Show evidence coverage and blind spots for the current thread".into(),
        "reconcile_sources" => {
            "Reconcile revenue across local, account, and public sources for FY2024".into()
        }
        _ => format!("Use {title} for ACME using its FY2024 filing and verified facts"),
    }
}

fn shared_engine(id: &str) -> Option<&'static str> {
    match id {
        "board_deck" => Some("presentation_builder"),
        "saved_view" => Some("coverage_report"),
        "watchlist_monitor" => Some("scheduled_surveillance"),
        "skill_recipe" => Some("batch_apply"),
        _ => None,
    }
}

fn category_keyword(category: SkillCategory) -> &'static str {
    match category {
        SkillCategory::Extraction => "extract",
        SkillCategory::Analysis => "analyze",
        SkillCategory::Surveillance => "risk",
        SkillCategory::Research => "research",
        SkillCategory::Deliverable => "export",
        SkillCategory::Automation => "automate",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_manifest_is_discoverable_and_actionable() {
        let manifests = list();
        assert_eq!(manifests.len(), SKILLS.len());
        assert!(manifests.len() >= 51);
        for manifest in manifests {
            assert!(!manifest.description.trim().is_empty(), "{}", manifest.id);
            assert!(
                !manifest.example_prompt.trim().is_empty(),
                "{}",
                manifest.id
            );
            assert!(manifest.keywords.len() >= 2, "{}", manifest.id);
        }
    }

    #[test]
    fn tier_one_skills_are_available_offline() {
        for id in [
            "coverage_report",
            "source_coverage_map",
            "data_room_index",
            "citation_audit",
            "export_workbook",
        ] {
            let manifest = list().into_iter().find(|skill| skill.id == id).unwrap();
            assert!(!manifest.requires_inference, "{id}");
            assert_eq!(manifest.maturity, Maturity::Stable);
        }
    }

    #[test]
    fn only_locally_executable_skills_are_beta_or_stable() {
        assert_eq!(EXECUTABLE_SKILLS.len(), SKILLS.len());
        for manifest in list() {
            assert_eq!(
                manifest.maturity != Maturity::Experimental,
                is_executable(&manifest.id),
                "{}",
                manifest.id
            );
        }
    }

    #[test]
    fn every_docx_skill_also_declares_a_pdf_twin() {
        for manifest in list() {
            if manifest.outputs.contains(&ArtifactKind::Docx) {
                assert!(
                    manifest.outputs.contains(&ArtifactKind::Pdf),
                    "{}",
                    manifest.id
                );
            }
        }
    }
}
