mod blocks;
mod cite;
mod headline;
mod long_form;
mod pivot;
mod templates;

pub use headline::figure_free_headline;

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use crate::contracts::{
    DeckTheme, DocumentDepth, DocumentLanguage, DocumentOptions, DocumentPaper, DocumentTemplateId,
    EvidenceCard, EvidenceKind, FollowUpAction, GroundedAnswer, GroundedClaim, GroundingCoverage,
    SkillDataset,
};

use self::{
    blocks::{card_severity, dataset_table, flags, human_card_label, quotes, relationships},
    cite::CitationRegistry,
    headline::deterministic_summary,
    pivot::{exact_value, humanize},
    templates::{EmptyBehavior, SectionRecipe},
};
use super::contracts::{
    CalloutKind, ComposedDocument, DocBlock, DocColumn, DocColumnKind, DocRow, DocSection,
    DocStatus, DocTable, FigureRef, FindingLine, GapEntry, KeyFigure, Masthead, MetaItem, Run,
    SectionState, SlotOrigin, SlotRecord, TableRef, VerificationSummary,
};
use super::{
    blueprints::{SlotPurpose, slot_purposes},
    insights::{Insight, InsightKind},
    producers::compile_insights,
    realise::realise_slot,
};

pub struct CompositionInput<'a> {
    pub title: &'a str,
    pub title_ar: Option<&'a str>,
    pub dataset: &'a SkillDataset,
    pub claims: &'a [GroundedClaim],
    pub unsupported: &'a [String],
    pub model: Option<&'a str>,
    pub composition_notes: Vec<String>,
}

pub fn compose(
    template: DocumentTemplateId,
    options: DocumentOptions,
    input: CompositionInput<'_>,
) -> ComposedDocument {
    let document_depth = options.depth;
    let definition_template = if template == DocumentTemplateId::IntegrityReview
        && options.depth == DocumentDepth::Brief
    {
        DocumentTemplateId::InvestmentMemo
    } else {
        template
    };
    let definition = templates::definition(definition_template);
    let mut citations = CitationRegistry::default();
    let key_figures = key_figures(
        template,
        definition.ranked_metrics,
        input.dataset,
        input.unsupported.len(),
        &mut citations,
    );
    let claim_lines = blocks::claims(input.claims, &input.dataset.provenance, &mut citations);
    let summary_runs = if claim_lines.is_empty() {
        deterministic_summary(&input.dataset.provenance, &mut citations)
    } else {
        Vec::new()
    };
    let mut gaps = input
        .dataset
        .gaps
        .iter()
        .map(|gap| GapEntry {
            item: humanize(&gap.key),
            reason: gap.reason.clone(),
            resolve: Some(format!(
                "Provide or connect evidence for {}",
                humanize(&gap.key)
            )),
        })
        .collect::<Vec<_>>();
    let mut pivot = None;
    let mut sections = Vec::new();
    let mut figures = Vec::new();
    let mut tables = Vec::new();
    let mut pending_source_sections = Vec::new();
    let mut synthesized_charts;
    let document_charts = if input.dataset.charts.is_empty() {
        let empty_answer = GroundedAnswer {
            claims: Vec::new(),
            cards: input.dataset.provenance.clone(),
            charts: Vec::new(),
            unsupported: Vec::new(),
            coverage: GroundingCoverage {
                cards_offered: input.dataset.provenance.len() as u32,
                cards_cited: input.dataset.provenance.len() as u32,
                claims_accepted: 0,
                claims_rejected: 0,
                rejection_reasons: Vec::new(),
                chart_hint_overridden: false,
            },
        };
        synthesized_charts = definition
            .ranked_metrics
            .iter()
            .find_map(|metric| {
                let cards = input
                    .dataset
                    .provenance
                    .iter()
                    .filter(|card| {
                        card.series_key
                            .as_ref()
                            .is_some_and(|key| key.metric == *metric)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                (!cards.is_empty())
                    .then(|| crate::runtime::grounding::suggest_charts(&empty_answer, &cards, None))
                    .filter(|charts| !charts.is_empty())
            })
            .unwrap_or_else(|| {
                crate::runtime::grounding::suggest_charts(
                    &empty_answer,
                    &input.dataset.provenance,
                    None,
                )
            });
        if template == DocumentTemplateId::InvestmentMemo {
            synthesized_charts = synthesized_charts
                .into_iter()
                .map(|chart| {
                    if chart.kind() == crate::contracts::AnswerChartKind::Line {
                        chart.with_kind(crate::contracts::AnswerChartKind::Bar)
                    } else {
                        chart
                    }
                })
                .collect();
        }
        &synthesized_charts
    } else {
        &input.dataset.charts
    };

    for section_spec in definition.sections {
        let section_number = (sections.len() + 1).to_string();
        let mut blocks = match section_spec.recipe {
            SectionRecipe::Summary => {
                let mut summary = if claim_lines.is_empty() {
                    vec![DocBlock::Paragraph(summary_runs.clone())]
                } else {
                    vec![DocBlock::Claims(claim_lines.clone())]
                };
                if template == DocumentTemplateId::InvestmentMemo
                    && document_depth == DocumentDepth::Brief
                {
                    summary.extend(coverage_blocks(input.dataset, input.claims.len()));
                }
                summary
            }
            SectionRecipe::Pivot => {
                let pivot = pivot
                    .get_or_insert_with(|| pivot::build(&input.dataset.provenance, &mut citations));
                if template != DocumentTemplateId::InvestmentMemo || input.dataset.gaps.is_empty() {
                    gaps.extend(pivot.gaps.clone());
                }
                pivot.tables.iter().cloned().map(DocBlock::Table).collect()
            }
            SectionRecipe::Charts => document_charts
                .iter()
                .take(match (template, document_depth) {
                    (DocumentTemplateId::BoardDeck, _) => 3,
                    (_, DocumentDepth::Brief) => 1,
                    _ => usize::MAX,
                })
                .cloned()
                .map(|chart| {
                    for card_id in chart.card_ids() {
                        citations.cite_id(card_id, &input.dataset.provenance);
                    }
                    DocBlock::Chart(chart)
                })
                .collect(),
            SectionRecipe::Flags => {
                let values = flags(&input.dataset.provenance, &mut citations);
                (!values.is_empty())
                    .then(|| DocBlock::Flags(values))
                    .into_iter()
                    .collect()
            }
            SectionRecipe::OpenQuestions => {
                let question_gaps = if template == DocumentTemplateId::InvestmentMemo {
                    &[][..]
                } else {
                    gaps.as_slice()
                };
                open_questions(input.unsupported, definition.analyst_slots, question_gaps)
            }
            SectionRecipe::Quotes => quotes(&input.dataset.provenance, &mut citations),
            SectionRecipe::Relationships => {
                relationships(&input.dataset.provenance, &mut citations)
                    .map(DocBlock::Table)
                    .into_iter()
                    .collect()
            }
            SectionRecipe::Gaps => gap_blocks(&gaps),
            SectionRecipe::Sources => {
                pending_source_sections.push(sections.len());
                Vec::new()
            }
            SectionRecipe::Method => vec![DocBlock::Paragraph(vec![Run::text(method_text(
                definition.label,
                input.dataset,
                input.claims.len(),
            ))])],
            SectionRecipe::DatasetTable | SectionRecipe::Checks => {
                dataset_table(input.dataset, &input.dataset.provenance, &mut citations)
                    .map(DocBlock::Table)
                    .into_iter()
                    .collect()
            }
            SectionRecipe::KeyValues => key_value_blocks(&key_figures, &input.dataset.provenance),
            SectionRecipe::FindingsChecklist => {
                finding_table(&input.dataset.provenance, &mut citations)
                    .map(DocBlock::Table)
                    .into_iter()
                    .collect()
            }
            SectionRecipe::Coverage => coverage_blocks(input.dataset, input.claims.len()),
            SectionRecipe::Thresholds => vec![DocBlock::Table(long_form::thresholds_table())],
            SectionRecipe::GenerationLog => vec![DocBlock::Table(long_form::generation_log_table(
                definition.sections,
                input.dataset,
            ))],
            SectionRecipe::PublicContext => public_context_blocks(input.dataset, &mut citations),
            SectionRecipe::Stub(would_contain) => {
                vec![stub_block(section_spec.title, would_contain)]
            }
        };
        if blocks.is_empty() {
            match section_spec.empty {
                EmptyBehavior::Omit => continue,
                EmptyBehavior::Gap | EmptyBehavior::Always => {
                    blocks.push(stub_block(
                        section_spec.title,
                        "Verified evidence for this section.",
                    ));
                }
            }
        }
        let state = if blocks
            .iter()
            .all(|block| matches!(block, DocBlock::Stub { .. }))
        {
            SectionState::Stub
        } else if blocks
            .iter()
            .any(|block| matches!(block, DocBlock::Stub { .. }))
        {
            SectionState::Partial
        } else {
            SectionState::Filled
        };
        collect_refs(
            &section_number,
            section_spec.title,
            &blocks,
            &mut figures,
            &mut tables,
        );
        sections.push(DocSection {
            number: section_number,
            id: section_spec.id.into(),
            title: section_spec.title.into(),
            state,
            blocks,
            children: Vec::new(),
        });
    }

    for card in &input.dataset.provenance {
        citations.cite(card);
    }
    let sources = citations.into_sources();
    for index in pending_source_sections {
        if let Some(section) = sections.get_mut(index) {
            section.blocks = vec![DocBlock::Table(blocks::sources_table(&sources))];
            section.state = SectionState::Filled;
            collect_refs(
                &section.number,
                &section.title,
                &section.blocks,
                &mut figures,
                &mut tables,
            );
        }
    }

    gaps.sort_by(|left, right| {
        left.item
            .cmp(&right.item)
            .then(left.reason.cmp(&right.reason))
    });
    gaps.dedup_by(|left, right| left.item == right.item && left.reason == right.reason);
    let findings = findings(&input.dataset.provenance);
    let verification = VerificationSummary {
        claims_verified: input.claims.len() as u32,
        claims_total: input.claims.len() as u32,
        cards_cited: sources.len() as u32,
        cards_total: input.dataset.provenance.len() as u32,
        claims_dropped: 0,
        figures_by_model: 0,
        model: input.model.map(str::to_owned),
    };
    let status = if options.sample {
        DocStatus::Sample
    } else if gaps.is_empty() && input.unsupported.is_empty() {
        DocStatus::Verified
    } else if sources.is_empty() {
        DocStatus::Partial
    } else {
        DocStatus::DraftForAnalystReview
    };
    let prepared = input.dataset.computed_at.format("%d %b %Y").to_string();
    let masthead = Masthead {
        eyebrow: format!(
            "{} · {}",
            definition.label.to_ascii_uppercase(),
            status_label(status)
        ),
        title: input.title.to_owned(),
        title_ar: input.title_ar.map(str::to_owned),
        subtitle: definition.subtitle.into(),
        meta: vec![
            MetaItem {
                label: "Prepared".into(),
                value: prepared,
            },
            MetaItem {
                label: "Evidence".into(),
                value: format!(
                    "{} {}",
                    input.dataset.provenance.len(),
                    if input.dataset.provenance.len() == 1 {
                        "card"
                    } else {
                        "cards"
                    }
                ),
            },
            MetaItem {
                label: "Coverage".into(),
                value: format!("{} cited", sources.len()),
            },
            MetaItem {
                label: "Status".into(),
                value: status_label(status).into(),
            },
        ],
        status,
    };
    let slots = definition
        .analyst_slots
        .iter()
        .enumerate()
        .map(|(index, purpose)| SlotRecord {
            id: format!("analyst-slot-{}", index + 1),
            section: "open-questions".into(),
            purpose: (*purpose).into(),
            insight_ids: Vec::new(),
            origin: SlotOrigin::Deterministic,
            rejection_reasons: Vec::new(),
            draft: None,
            final_slot: None,
        })
        .collect::<Vec<_>>();
    let insights = compile_insights(input.dataset);
    let method = method_text(definition.label, input.dataset, input.claims.len());
    let fingerprint = fingerprint(
        template,
        &options,
        input.title,
        input.dataset,
        input.claims,
        input.unsupported,
    );
    let mut document = ComposedDocument {
        template,
        options,
        masthead,
        key_figures,
        verification,
        sections,
        figures,
        tables,
        findings,
        insights,
        slots,
        job_id: None,
        sources,
        gaps,
        method,
        composition_notes: input.composition_notes,
        fingerprint,
    };
    if template == DocumentTemplateId::IntegrityReview && document_depth != DocumentDepth::Brief {
        long_form::apply_integrity_blueprint(&mut document, input.dataset);
    }
    if !document.insights.is_empty() {
        populate_narrative_slots(&mut document);
    }
    if template == DocumentTemplateId::IntegrityReview && document_depth != DocumentDepth::Brief {
        replace_generation_log(&mut document.sections, &document.slots);
    }
    document
}

fn replace_generation_log(sections: &mut [DocSection], slots: &[SlotRecord]) {
    for section in sections {
        if section.id == "appendix.log" {
            section.blocks = vec![DocBlock::Table(long_form::slot_generation_log_table(slots))];
            section.state = SectionState::Filled;
        }
        replace_generation_log(&mut section.children, slots);
    }
}

fn populate_narrative_slots(document: &mut ComposedDocument) {
    fn visit(
        template: DocumentTemplateId,
        sections: &mut [DocSection],
        insights: &[Insight],
        records: &mut Vec<SlotRecord>,
    ) {
        for section in sections {
            if section.state != SectionState::Stub {
                let section_insights = selected_insights(&section.id, insights);
                let mut blocks = Vec::new();
                for (index, purpose) in slot_purposes(template, &section.id)
                    .iter()
                    .copied()
                    .filter(|purpose| *purpose != SlotPurpose::Recommendation)
                    .enumerate()
                {
                    let selected = match purpose {
                        SlotPurpose::Caveat => section_insights
                            .iter()
                            .copied()
                            .filter(|insight| insight.kind == InsightKind::Gap)
                            .collect::<Vec<_>>(),
                        SlotPurpose::Compare if section_insights.len() < 2 => Vec::new(),
                        _ => section_insights.clone(),
                    };
                    if selected.is_empty() {
                        continue;
                    }
                    let slot_id = format!(
                        "{}.{}.{}",
                        section.id,
                        format!("{purpose:?}").to_ascii_lowercase(),
                        index + 1
                    );
                    let realised = realise_slot(
                        &slot_id,
                        purpose,
                        &selected.into_iter().cloned().collect::<Vec<_>>(),
                    );
                    if realised.sentences.is_empty() {
                        continue;
                    }
                    let insight_ids = realised
                        .sentences
                        .iter()
                        .flat_map(|sentence| sentence.insight_ids.iter().cloned())
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>();
                    blocks.push(DocBlock::NarrativeSlot {
                        slot_id: slot_id.clone(),
                        sentences: realised.sentences.clone(),
                    });
                    records.push(SlotRecord {
                        id: slot_id,
                        section: section.id.clone(),
                        purpose: realised.purpose.clone(),
                        insight_ids,
                        origin: SlotOrigin::Deterministic,
                        rejection_reasons: Vec::new(),
                        draft: Some(realised.clone()),
                        final_slot: Some(realised),
                    });
                }
                if !blocks.is_empty() {
                    blocks.append(&mut section.blocks);
                    section.blocks = blocks;
                }
            }
            visit(template, &mut section.children, insights, records);
        }
    }

    let mut records = Vec::new();
    visit(
        document.template,
        &mut document.sections,
        &document.insights,
        &mut records,
    );
    document.slots.extend(records);
}

fn selected_insights<'a>(section_id: &str, insights: &'a [Insight]) -> Vec<&'a Insight> {
    let family = section_id.split('.').next().unwrap_or(section_id);
    let mapped = match family {
        "leverage" | "covenants" | "liquidity" => &["balance"][..],
        "relationships" => &["related"][..],
        "risk-flags" | "flags" | "findings" | "checklist" | "checks" | "differences" => {
            &["integrity", "related", "risks"][..]
        }
        "data-gaps" | "open-questions" | "unchecked" | "coverage" | "dismissals" | "valuation" => {
            &["risks"][..]
        }
        "summary" | "executive-summary" | "snapshot" | "key-figures" | "profile" | "thesis"
        | "financials" | "financial-snapshot" | "main-series" | "charts" | "source-notes"
        | "recent-filings" | "holdings" | "concentration" | "context" | "resolved-data" => &[
            "financial",
            "balance",
            "cash",
            "integrity",
            "related",
            "risks",
        ][..],
        _ => &[family][..],
    };
    let mut selected = insights
        .iter()
        .filter(|insight| mapped.contains(&insight.section.as_str()))
        .collect::<Vec<_>>();
    if selected.is_empty()
        && matches!(
            family,
            "executive-summary" | "scope" | "profile" | "risks" | "appendix"
        )
    {
        selected.extend(insights.iter());
    }
    selected.sort_by(|left, right| {
        right
            .materiality
            .cmp(&left.materiality)
            .then(left.id.cmp(&right.id))
    });
    selected.truncate(4);
    selected
}

pub fn template_for_skill(skill_id: &str) -> DocumentTemplateId {
    match skill_id {
        "investment_memo" | "export_memo" | "draft_summary_email" => {
            DocumentTemplateId::InvestmentMemo
        }
        "credit_memo" => DocumentTemplateId::CreditMemo,
        "ic_paper" => DocumentTemplateId::IcPaper,
        "company_profile" => DocumentTemplateId::CompanyBrief,
        "portfolio_one_pager" => DocumentTemplateId::PortfolioOnePager,
        "coverage_report" | "blind_spot_report" => DocumentTemplateId::SurveillanceReport,
        "red_flag_checklist" | "earnings_quality_screen" | "going_concern_screen" => {
            DocumentTemplateId::RedFlagChecklist
        }
        "reconcile_sources" | "citation_audit" | "paste_to_check" => {
            DocumentTemplateId::CheckReport
        }
        "market_brief" => DocumentTemplateId::MarketBrief,
        "board_deck" | "pitch_pack" => DocumentTemplateId::BoardDeck,
        _ => DocumentTemplateId::DataAppendix,
    }
}

pub fn default_options(template: DocumentTemplateId) -> DocumentOptions {
    let depth = match template {
        DocumentTemplateId::IntegrityReview | DocumentTemplateId::SurveillanceReport => {
            DocumentDepth::Full
        }
        DocumentTemplateId::CreditMemo
        | DocumentTemplateId::IcPaper
        | DocumentTemplateId::BoardDeck
        | DocumentTemplateId::DataAppendix => DocumentDepth::Standard,
        _ => DocumentDepth::Brief,
    };
    DocumentOptions {
        paper: DocumentPaper::A4,
        language: DocumentLanguage::En,
        deck_theme: DeckTheme::Light,
        classification: "INTERNAL".into(),
        include_appendix: !matches!(
            template,
            DocumentTemplateId::CompanyBrief | DocumentTemplateId::PortfolioOnePager
        ),
        sample: false,
        depth,
        entity_id: None,
        peers: Vec::new(),
        period_start: None,
        period_end: None,
    }
}

fn key_figures(
    template: DocumentTemplateId,
    ranked_metrics: &[&str],
    dataset: &SkillDataset,
    unsupported_count: usize,
    citations: &mut CitationRegistry,
) -> Vec<KeyFigure> {
    let mut latest = BTreeMap::<String, &EvidenceCard>::new();
    for card in &dataset.provenance {
        let Some(key) = &card.series_key else {
            continue;
        };
        let replace = latest.get(&key.metric).is_none_or(|current| {
            current
                .series_key
                .as_ref()
                .is_none_or(|current_key| key.period_ordinal > current_key.period_ordinal)
        });
        if replace {
            latest.insert(key.metric.clone(), card);
        }
    }
    let mut ordered = Vec::new();
    for ranked in ranked_metrics {
        if let Some((metric, card)) = latest
            .iter()
            .find(|(metric, _)| normalize_metric(metric) == normalize_metric(ranked))
        {
            ordered.push((metric.clone(), *card));
        }
    }
    for (metric, card) in &latest {
        if !ordered.iter().any(|(existing, _)| existing == metric) {
            ordered.push((metric.to_string(), *card));
        }
    }
    let mut figures = ordered
        .into_iter()
        .take(3)
        .map(|(metric, card)| {
            let key = card
                .series_key
                .as_ref()
                .expect("latest cards have series keys");
            KeyFigure {
                label: humanize(&metric),
                value: exact_value(card),
                unit: key.unit.clone(),
                period: Some(key.period.clone()),
                cite: Some(citations.cite(card)),
                status: None,
            }
        })
        .collect::<Vec<_>>();
    let findings = dataset
        .provenance
        .iter()
        .filter(|card| card.kind == EvidenceKind::Finding)
        .count();
    let (label, value) = match template {
        DocumentTemplateId::RedFlagChecklist | DocumentTemplateId::SurveillanceReport => {
            ("Findings", findings)
        }
        _ => ("Open questions", unsupported_count + dataset.gaps.len()),
    };
    figures.push(KeyFigure {
        label: label.into(),
        value: value.to_string(),
        unit: None,
        period: None,
        cite: None,
        status: (value > 0).then_some(crate::contracts::Severity::Medium),
    });
    figures.truncate(4);
    figures
}

fn open_questions(unsupported: &[String], slots: &[&str], gaps: &[GapEntry]) -> Vec<DocBlock> {
    let mut questions = unsupported
        .iter()
        .cloned()
        .chain(
            slots
                .iter()
                .map(|slot| format!("Analyst input required: {slot}")),
        )
        .chain(gaps.iter().filter_map(|gap| gap.resolve.clone()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|question| vec![Run::text(question)])
        .collect::<Vec<_>>();
    if questions.is_empty() {
        questions.push(vec![Run::text(
            "No open questions were identified from the supplied evidence.",
        )]);
    }
    vec![DocBlock::Callout {
        kind: CalloutKind::Warning,
        title: "Open questions".into(),
        items: questions,
    }]
}

fn gap_blocks(gaps: &[GapEntry]) -> Vec<DocBlock> {
    if gaps.is_empty() {
        return Vec::new();
    }
    vec![DocBlock::Table(DocTable {
        id: "data-gaps".into(),
        title: "Data gaps".into(),
        columns: vec![
            DocColumn {
                label: "Item".into(),
                kind: DocColumnKind::Text,
            },
            DocColumn {
                label: "Reason".into(),
                kind: DocColumnKind::Text,
            },
            DocColumn {
                label: "How to resolve".into(),
                kind: DocColumnKind::Text,
            },
        ],
        rows: gaps
            .iter()
            .map(|gap| DocRow {
                cells: vec![
                    vec![Run::text(&gap.item)],
                    vec![Run::text(&gap.reason)],
                    vec![Run::text(
                        gap.resolve.as_deref().unwrap_or("Analyst review required"),
                    )],
                ],
            })
            .collect(),
        footnote: Some("No missing value has been estimated.".into()),
    })]
}

fn public_context_blocks(
    dataset: &SkillDataset,
    citations: &mut CitationRegistry,
) -> Vec<DocBlock> {
    let public = dataset
        .provenance
        .iter()
        .filter(|card| card.kind == EvidenceKind::PublicObservation)
        .collect::<Vec<_>>();
    if public.is_empty() {
        return Vec::new();
    }
    let public_ids = public
        .iter()
        .map(|card| card.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut latest = BTreeMap::<String, &EvidenceCard>::new();
    for card in &public {
        let Some(key) = card.series_key.as_ref() else {
            continue;
        };
        let replace = latest
            .get(&key.metric)
            .and_then(|existing| existing.series_key.as_ref())
            .is_none_or(|existing| key.period_ordinal > existing.period_ordinal);
        if replace {
            latest.insert(key.metric.clone(), card);
        }
    }
    let rows = latest
        .into_values()
        .take(10)
        .map(|card| {
            let key = card.series_key.as_ref().expect("public series card");
            let display = card
                .values
                .get("display")
                .cloned()
                .unwrap_or_else(|| card.summary.clone());
            let unit = card.values.get("unitLabel").cloned().unwrap_or_default();
            let source = card
                .values
                .get("sourceLine")
                .cloned()
                .unwrap_or_else(|| "Official Saudi source".into());
            let cite = citations.cite(card);
            DocRow {
                cells: vec![
                    vec![Run::text(&card.label)],
                    vec![Run::text(&key.period)],
                    vec![Run::Value {
                        exact: format!("{display}{unit}"),
                        cite: Some(cite),
                    }],
                    vec![Run::text(source), Run::Cite { number: cite }],
                ],
            }
        })
        .collect::<Vec<_>>();
    let mut blocks = dataset
        .charts
        .iter()
        .filter(|chart| {
            chart
                .card_ids()
                .iter()
                .any(|id| public_ids.contains(id.as_str()))
        })
        .take(4)
        .cloned()
        .map(|chart| {
            for id in chart.card_ids() {
                citations.cite_id(id, &dataset.provenance);
            }
            DocBlock::Chart(chart)
        })
        .collect::<Vec<_>>();
    blocks.push(DocBlock::Table(DocTable {
        id: "saudi-market-context".into(), title: "Saudi macro and sector indicators".into(),
        columns: vec![
            DocColumn { label:"Indicator".into(),kind:DocColumnKind::Text },
            DocColumn { label:"Period".into(),kind:DocColumnKind::Period },
            DocColumn { label:"Value".into(),kind:DocColumnKind::Number },
            DocColumn { label:"Source".into(),kind:DocColumnKind::Source },
        ], rows, footnote: Some("Prepared from the local Saudi data pack; stale and revision state remain attached to each evidence card.".into()),
    }));
    blocks
}

fn key_value_blocks(key_figures: &[KeyFigure], cards: &[EvidenceCard]) -> Vec<DocBlock> {
    let mut values = key_figures
        .iter()
        .map(|figure| {
            (
                figure.label.clone(),
                vec![Run::Value {
                    exact: figure.value.clone(),
                    cite: figure.cite,
                }],
            )
        })
        .collect::<Vec<_>>();
    values.extend(
        cards
            .iter()
            .filter(|card| card.series_key.is_none() && card.kind == EvidenceKind::Fact)
            .take(8)
            .map(|card| {
                (
                    human_card_label(card),
                    vec![Run::text(blocks::expanded_summary(card))],
                )
            }),
    );
    (!values.is_empty())
        .then(|| DocBlock::KeyValues(values))
        .into_iter()
        .collect()
}

fn finding_table(cards: &[EvidenceCard], citations: &mut CitationRegistry) -> Option<DocTable> {
    let findings = cards
        .iter()
        .filter(|card| card.kind == EvidenceKind::Finding)
        .collect::<Vec<_>>();
    if findings.is_empty() {
        return None;
    }
    Some(DocTable {
        id: "findings".into(),
        title: "Findings".into(),
        columns: vec![
            DocColumn {
                label: "Flag".into(),
                kind: DocColumnKind::Text,
            },
            DocColumn {
                label: "Severity".into(),
                kind: DocColumnKind::Verdict,
            },
            DocColumn {
                label: "Evidence".into(),
                kind: DocColumnKind::Source,
            },
            DocColumn {
                label: "Analyst note".into(),
                kind: DocColumnKind::Text,
            },
        ],
        rows: findings
            .into_iter()
            .map(|card| {
                let cite = citations.cite(card);
                DocRow {
                    cells: vec![
                        vec![Run::text(blocks::expanded_summary(card))],
                        vec![Run::text(format!("{:?}", card_severity(card)))],
                        vec![Run::Cite { number: cite }],
                        vec![Run::text("")],
                    ],
                }
            })
            .collect(),
        footnote: Some("Analyst note is intentionally left blank for review.".into()),
    })
}

fn coverage_blocks(dataset: &SkillDataset, claims: usize) -> Vec<DocBlock> {
    vec![DocBlock::Callout {
        kind: CalloutKind::Verification,
        title: "Verification".into(),
        items: vec![
            vec![Run::text(format!(
                "{} evidence cards were available; {} verified claims were composed.",
                dataset.provenance.len(),
                claims
            ))],
            vec![Run::text("Figures written by a model: None")],
        ],
    }]
}

fn stub_block(title: &str, would_contain: &str) -> DocBlock {
    DocBlock::Stub {
        title: title.into(),
        would_contain: would_contain.into(),
        unlock: FollowUpAction::Ask {
            text: format!("Find the evidence needed for {title}"),
            frame: None,
        },
    }
}

fn findings(cards: &[EvidenceCard]) -> Vec<FindingLine> {
    let mut findings = cards
        .iter()
        .filter(|card| card.kind == EvidenceKind::Finding)
        .map(|card| FindingLine {
            severity: card_severity(card),
            title: card.label.clone(),
            runs: vec![Run::text(blocks::expanded_summary(card))],
            section_ref: Some("risk-register".into()),
        })
        .collect::<Vec<_>>();
    findings.sort_by_key(|finding| match finding.severity {
        crate::contracts::Severity::High => 0,
        crate::contracts::Severity::Medium => 1,
        crate::contracts::Severity::Low => 2,
    });
    findings
}

fn collect_refs(
    section_number: &str,
    section_title: &str,
    blocks: &[DocBlock],
    figures: &mut Vec<FigureRef>,
    tables: &mut Vec<TableRef>,
) {
    let mut figure_index = 0;
    let mut table_index = 0;
    for block in blocks {
        match block {
            DocBlock::Chart(chart) => {
                figure_index += 1;
                figures.push(FigureRef {
                    number: format!("{section_number}.{figure_index}"),
                    title: chart.title().into(),
                    anchor: format!("figure-{}", chart.id()),
                });
            }
            DocBlock::Table(table) => {
                table_index += 1;
                tables.push(TableRef {
                    number: format!("{section_number}.{table_index}"),
                    title: if table.title.is_empty() {
                        section_title.into()
                    } else {
                        table.title.clone()
                    },
                    anchor: format!("table-{}", table.id),
                });
            }
            _ => {}
        }
    }
}

fn method_text(template_label: &str, dataset: &SkillDataset, claims: usize) -> String {
    format!(
        "This {template_label} was assembled deterministically from {} verified evidence cards and {} verified claims at {}. Exact values remain linked to their source cards. Model-authored figures are prohibited. {}",
        dataset.provenance.len(),
        claims,
        dataset.computed_at.to_rfc3339(),
        dataset.methodology.trim()
    )
}

fn fingerprint(
    template: DocumentTemplateId,
    options: &DocumentOptions,
    title: &str,
    dataset: &SkillDataset,
    claims: &[GroundedClaim],
    unsupported: &[String],
) -> String {
    let bytes = serde_json::to_vec(&(template, options, title, dataset, claims, unsupported))
        .expect("document composition inputs are serializable");
    hex::encode(Sha256::digest(bytes))
}

fn normalize_metric(metric: &str) -> String {
    metric
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn status_label(status: DocStatus) -> &'static str {
    match status {
        DocStatus::DraftForAnalystReview => "DRAFT FOR ANALYST REVIEW",
        DocStatus::Verified => "VERIFIED",
        DocStatus::Partial => "PARTIAL",
        DocStatus::Sample => "SAMPLE — FICTIONAL DATA",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::contracts::{BBox, Citation, DataGap, EvidenceCard, SeriesKey, SourceKind};

    fn card(id: &str, metric: &str, period: &str, ordinal: i64, value: &str) -> EvidenceCard {
        EvidenceCard {
            id: id.into(),
            kind: EvidenceKind::Fact,
            label: format!("Al Noor · {metric} · {period}"),
            summary: format!("Al Noor · {metric} · {period} · {{V1}}"),
            values: BTreeMap::from([("V1".into(), value.into())]),
            series_key: Some(SeriesKey {
                entity_id: "al-noor".into(),
                entity_name: "Al Noor".into(),
                metric: metric.into(),
                period: period.into(),
                period_ordinal: ordinal,
                unit: Some("SARm".into()),
            }),
            citation: Some(Citation {
                document_id: "internal-doc-id".into(),
                backend_record_id: format!("record-{id}"),
                page: 41,
                bbox: BBox {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 1.0,
                    y2: 1.0,
                },
                record_as_of: Utc.with_ymd_and_hms(2026, 9, 30, 0, 0, 0).unwrap(),
            }),
            source_kind: SourceKind::LocalDocument,
            as_of: Utc.with_ymd_and_hms(2026, 9, 30, 0, 0, 0).unwrap(),
            confidence: 1.0,
            used_by: Vec::new(),
        }
    }

    #[test]
    fn composes_numbered_sources_pivot_gaps_and_stable_fingerprint() {
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: vec![
                card("revenue-23", "revenue", "FY2023", 2023, "100 SARm"),
                card("revenue-24", "revenue", "FY2024", 2024, "125 SARm"),
                card("income-24", "net_income", "FY2024", 2024, "20 SARm"),
            ],
            gaps: vec![DataGap {
                key: "borrowings".into(),
                reason: "No verified borrowing value".into(),
            }],
            charts: Vec::new(),
            computed_at: Utc.with_ymd_and_hms(2026, 10, 4, 0, 0, 0).unwrap(),
            methodology: "Only persisted evidence was used.".into(),
        };
        let make = || {
            compose(
                DocumentTemplateId::InvestmentMemo,
                default_options(DocumentTemplateId::InvestmentMemo),
                CompositionInput {
                    title: "Al Noor Cement",
                    title_ar: Some("أسمنت النور"),
                    dataset: &dataset,
                    claims: &[],
                    unsupported: &[],
                    model: None,
                    composition_notes: vec!["app-only note".into()],
                },
            )
        };
        let first = make();
        let second = make();
        assert_eq!(first.fingerprint, second.fingerprint);
        assert_eq!(first.sources[0].number, 1);
        assert!(!first.sources[0].label.contains("internal-doc-id"));
        assert!(first.gaps.iter().any(|gap| gap.item == "Borrowings"));
        assert!(
            first
                .sections
                .iter()
                .any(|section| section.id == "key-figures")
        );
        assert!(
            first
                .slots
                .iter()
                .all(|slot| slot.section == "open-questions" && slot.draft.is_none())
        );
        let rendered = serde_json::to_string(&first.sections).unwrap();
        assert!(!rendered.contains("app-only note"));
    }

    #[test]
    fn integrity_review_renders_ready_saudi_public_context() {
        let mut public = card(
            "saudi-cpi",
            "inflation_cpi",
            "2026-08",
            2026 * 12 + 8,
            "1.82",
        );
        public.kind = EvidenceKind::PublicObservation;
        public.label = "Saudi CPI inflation".into();
        public.source_kind = SourceKind::PublicDataset;
        public.values = BTreeMap::from([
            ("display".into(), "1.82".into()),
            ("unitLabel".into(), "% y/y".into()),
            ("sourceLine".into(), "GASTAT via DataSaudi".into()),
        ]);
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: vec![public],
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc.with_ymd_and_hms(2026, 10, 4, 0, 0, 0).unwrap(),
            methodology: "Local Saudi pack fixture.".into(),
        };

        let document = compose(
            DocumentTemplateId::IntegrityReview,
            default_options(DocumentTemplateId::IntegrityReview),
            CompositionInput {
                title: "Al Noor Cement",
                title_ar: None,
                dataset: &dataset,
                claims: &[],
                unsupported: &[],
                model: None,
                composition_notes: Vec::new(),
            },
        );
        let market = document
            .sections
            .iter()
            .find(|section| section.id == "market")
            .unwrap();
        assert_eq!(market.state, SectionState::Filled);
        assert!(market.blocks.iter().any(|block| {
            matches!(block, DocBlock::Table(table) if table.id == "saudi-market-context" && !table.rows.is_empty())
        }));
        assert!(
            document
                .sources
                .iter()
                .any(|source| source.label.contains("Saudi CPI"))
        );
    }

    #[test]
    fn every_known_skill_maps_to_a_specific_or_appendix_template() {
        assert_eq!(
            template_for_skill("credit_memo"),
            DocumentTemplateId::CreditMemo
        );
        assert_eq!(
            template_for_skill("board_deck"),
            DocumentTemplateId::BoardDeck
        );
        assert_eq!(
            template_for_skill("unknown_analysis"),
            DocumentTemplateId::DataAppendix
        );
    }

    #[test]
    fn every_standard_template_plan_matches_its_composed_sections() {
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: vec![
                card("revenue-23", "revenue", "FY2023", 2023, "100"),
                card("revenue-24", "revenue", "FY2024", 2024, "125"),
            ],
            gaps: vec![DataGap {
                key: "borrowings".into(),
                reason: "No verified borrowing value".into(),
            }],
            charts: Vec::new(),
            computed_at: Utc.with_ymd_and_hms(2026, 10, 4, 0, 0, 0).unwrap(),
            methodology: "Deterministic fixture.".into(),
        };
        for template in [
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
            let options = default_options(template);
            let plan = crate::documents::plan::compile(
                template,
                options.depth,
                crate::documents::plan::CoverageProbe::from_dataset(&dataset),
            );
            let document = compose(
                template,
                options,
                CompositionInput {
                    title: "Al Noor Cement",
                    title_ar: None,
                    dataset: &dataset,
                    claims: &[],
                    unsupported: &[],
                    model: None,
                    composition_notes: Vec::new(),
                },
            );
            let report = crate::documents::qa::validate_document(&document, Some(&plan));
            assert!(report.passed, "{template:?} failed QA: {:?}", report.errors);
        }
    }

    #[test]
    fn full_integrity_review_has_the_blueprint_tree_and_long_form_page_range() {
        let dataset = SkillDataset {
            columns: vec![crate::contracts::DatasetColumn {
                id: "value".into(),
                label: "Value".into(),
                unit: Some("SARm".into()),
            }],
            rows: vec![vec![crate::contracts::CellValue::Exact {
                value: "125".into(),
                card_id: Some("revenue-24".into()),
            }]],
            provenance: vec![
                card("revenue-23", "revenue", "FY2023", 2023, "100"),
                card("revenue-24", "revenue", "FY2024", 2024, "125"),
                card("income-24", "net_income", "FY2024", 2024, "20"),
            ],
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc.with_ymd_and_hms(2026, 10, 4, 0, 0, 0).unwrap(),
            methodology: "Deterministic fixture.".into(),
        };
        let document = compose(
            DocumentTemplateId::IntegrityReview,
            default_options(DocumentTemplateId::IntegrityReview),
            CompositionInput {
                title: "Al Noor Cement",
                title_ar: None,
                dataset: &dataset,
                claims: &[],
                unsupported: &[],
                model: None,
                composition_notes: Vec::new(),
            },
        );
        assert_eq!(document.sections.len(), 17);
        assert_eq!(
            document
                .sections
                .iter()
                .filter(|section| section.id.starts_with("appendix."))
                .count(),
            6
        );
        assert!(
            document
                .sections
                .iter()
                .flat_map(|section| section.children.iter())
                .count()
                >= 20
        );
        let pdf =
            crate::skills::render::render(crate::contracts::ArtifactKind::Pdf, &document).unwrap();
        let pages = lopdf::Document::load_mem(&pdf).unwrap().get_pages().len();
        assert!(
            (25..=40).contains(&pages),
            "expected 25–40 pages, got {pages}"
        );

        for (depth, range) in [
            (DocumentDepth::Brief, 1_usize..=4),
            (DocumentDepth::Standard, 8_usize..=15),
        ] {
            let mut options = default_options(DocumentTemplateId::IntegrityReview);
            options.depth = depth;
            let document = compose(
                DocumentTemplateId::IntegrityReview,
                options,
                CompositionInput {
                    title: "Al Noor Cement",
                    title_ar: None,
                    dataset: &dataset,
                    claims: &[],
                    unsupported: &[],
                    model: None,
                    composition_notes: Vec::new(),
                },
            );
            let pdf = crate::skills::render::render(crate::contracts::ArtifactKind::Pdf, &document)
                .unwrap();
            let pages = lopdf::Document::load_mem(&pdf).unwrap().get_pages().len();
            assert!(
                range.contains(&pages),
                "expected {depth:?} page range, got {pages}"
            );
        }
    }
}
