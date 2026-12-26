use std::collections::BTreeMap;

use crate::contracts::{DocumentDepth, DocumentTemplateId};
use crate::contracts::{AnswerChartKind, CellValue, ChartSpec, NumberFormat, SkillDataset};
use crate::documents::{
    CalloutKind as ComposedCalloutKind, ComposedDocument, DocBlock, DocColumnKind, DocSection,
    Emphasis, Run as ComposedRun,
};

use super::Fixed;

pub type Length = Fixed;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub title: String,
    pub prefer_single_page: bool,
    pub context: String,
    pub classification: String,
    pub run_label: Option<String>,
    pub blocks: Vec<Block>,
    pub footnotes: BTreeMap<u32, Vec<Inline>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Block {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
        id: String,
    },
    Paragraph {
        inlines: Vec<Inline>,
        style: ParagraphStyle,
    },
    Table(TableBlock),
    Figure {
        image: ImageRef,
        caption: Vec<Inline>,
        width: Length,
    },
    Chart {
        spec: ChartSpec,
        caption: Vec<Inline>,
    },
    Callout {
        kind: CalloutKind,
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Block>>,
    },
    Spacer(Length),
    PageBreak,
    KeepTogether(Vec<Block>),
    TocPlaceholder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text {
        text: String,
        style: TextStyle,
    },
    FootnoteRef {
        number: u32,
    },
    Link {
        inlines: Vec<Inline>,
        target: String,
    },
    PageRef {
        target_id: String,
    },
    LineBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Left,
    Right,
    Center,
    Justify,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineHeight {
    #[default]
    Normal,
    Multiple(u16),
    Exact(Length),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextDirection {
    Ltr,
    Rtl,
    #[default]
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParagraphStyle {
    pub align: Align,
    pub indent_first: Length,
    pub space_before: Length,
    pub space_after: Length,
    pub line_height: LineHeight,
    pub keep_with_next: bool,
    pub widow_penalty: i32,
    pub orphan_penalty: i32,
    pub direction: TextDirection,
}

impl Default for ParagraphStyle {
    fn default() -> Self {
        Self {
            align: Align::Start,
            indent_first: Fixed::ZERO,
            space_before: Fixed::ZERO,
            space_after: Fixed::from_mm(2),
            line_height: LineHeight::Normal,
            keep_with_next: false,
            widow_penalty: 1_000,
            orphan_penalty: 1_000,
            direction: TextDirection::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    pub id: String,
    pub alt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Warning,
    DataGap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnWidth {
    Auto,
    Fixed(Length),
    Percent(u16),
    Numeric,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSpec {
    pub header: String,
    pub width: ColumnWidth,
    pub align: Align,
    pub unit: Option<String>,
    pub format: NumberFormat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub cells: Vec<String>,
    pub breakable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableStyle {
    pub repeat_header: bool,
    pub keep_header_with_rows: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableBlock {
    pub columns: Vec<ColumnSpec>,
    pub header_rows: Vec<Row>,
    pub body_rows: Vec<Row>,
    pub footer_rows: Vec<Row>,
    pub style: TableStyle,
}

fn short_masthead(document: &ComposedDocument) -> Vec<Block> {
    let mut blocks = vec![
        paragraph(&document.masthead.eyebrow),
        heading(1, &document.masthead.title, "cover"),
    ];
    if let Some(title_ar) = &document.masthead.title_ar {
        blocks.push(paragraph(title_ar));
    }
    blocks.push(paragraph(&document.masthead.subtitle));
    if !document.masthead.meta.is_empty() {
        blocks.push(Block::Table(TableBlock {
            columns: document
                .masthead
                .meta
                .iter()
                .map(|item| text_column(&item.label))
                .collect(),
            header_rows: vec![Row {
                cells: document
                    .masthead
                    .meta
                    .iter()
                    .map(|item| item.label.clone())
                    .collect(),
                breakable: false,
            }],
            body_rows: vec![Row {
                cells: document
                    .masthead
                    .meta
                    .iter()
                    .map(|item| item.value.clone())
                    .collect(),
                breakable: false,
            }],
            footer_rows: Vec::new(),
            style: TableStyle {
                repeat_header: false,
                keep_header_with_rows: 1,
            },
        }));
    }
    if !document.key_figures.is_empty() {
        blocks.push(key_figures_table(document));
    }
    blocks
}

fn long_cover(document: &ComposedDocument, classification: &str) -> Vec<Block> {
    let (label, status) = document
        .masthead
        .eyebrow
        .split_once(" · ")
        .unwrap_or((&document.masthead.eyebrow, "DRAFT FOR ANALYST REVIEW"));
    let depth = match document.options.depth {
        DocumentDepth::Exhaustive => "EXHAUSTIVE DEPTH",
        _ => "FULL DEPTH",
    };
    let period_scope = match (
        document.options.period_start.as_deref(),
        document.options.period_end.as_deref(),
    ) {
        (Some(start), Some(end)) if start != end => format!("{start}–{end}"),
        (Some(period), _) | (_, Some(period)) => period.to_owned(),
        _ => {
            let periods = document
                .key_figures
                .iter()
                .filter_map(|figure| figure.period.clone())
                .collect::<std::collections::BTreeSet<_>>();
            match (periods.first(), periods.last()) {
                (Some(start), Some(end)) if start != end => format!("{start}–{end}"),
                (Some(period), _) => period.clone(),
                _ => "Available verified periods".into(),
            }
        }
    };
    let document_count = document
        .sources
        .iter()
        .map(|source| source.document_title.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let prepared = document
        .masthead
        .meta
        .iter()
        .find(|item| item.label == "Prepared")
        .map(|item| item.value.clone())
        .unwrap_or_else(|| "Not recorded".into());
    let peer_note = match document.options.peers.len() {
        0 => String::new(),
        1 => " · one peer".into(),
        count => format!(" · {count} peers"),
    };
    let rows = vec![
        Row {
            cells: vec!["SCOPE".into(), format!("{period_scope}{peer_note}")],
            breakable: false,
        },
        Row {
            cells: vec![
                "EVIDENCE".into(),
                format!(
                    "{} cards · {document_count} documents · {} tables · {} figures",
                    document.verification.cards_total,
                    document.tables.len(),
                    document.figures.len()
                ),
            ],
            breakable: false,
        },
        Row {
            cells: vec![
                "FINDINGS".into(),
                format!(
                    "{} findings · {} data gaps",
                    document.findings.len(),
                    document.gaps.len()
                ),
            ],
            breakable: false,
        },
        Row {
            cells: vec!["PREPARED".into(), prepared],
            breakable: false,
        },
        Row {
            cells: vec![
                "TEXT ORIGIN".into(),
                if document.verification.model.is_some() {
                    "Deterministic realiser · verified model enrichment".into()
                } else {
                    "Deterministic realiser · model enrichment not run".into()
                },
            ],
            breakable: false,
        },
        Row {
            cells: vec!["CLASSIFICATION".into(), classification.into()],
            breakable: false,
        },
    ];
    let mut blocks = vec![
        paragraph(&format!("{label} · {depth} · {status}")),
        heading(1, &document.masthead.title, "cover"),
    ];
    if let Some(title_ar) = &document.masthead.title_ar {
        blocks.push(paragraph(title_ar));
    }
    blocks.push(paragraph(&document.masthead.subtitle));
    blocks.push(Block::Table(TableBlock {
        columns: vec![
            ColumnSpec {
                header: "Item".into(),
                width: ColumnWidth::Percent(2200),
                align: Align::Start,
                unit: None,
                format: NumberFormat {
                    unit: None,
                    decimals: None,
                    preserve_exact: true,
                },
            },
            ColumnSpec {
                header: "Detail".into(),
                width: ColumnWidth::Percent(7800),
                align: Align::Start,
                unit: None,
                format: NumberFormat {
                    unit: None,
                    decimals: None,
                    preserve_exact: true,
                },
            },
        ],
        header_rows: Vec::new(),
        body_rows: rows,
        footer_rows: Vec::new(),
        style: TableStyle {
            repeat_header: false,
            keep_header_with_rows: 0,
        },
    }));
    blocks.push(Block::Spacer(Fixed::from_mm(100)));
    blocks.push(Block::Callout {
        kind: CalloutKind::Note,
        blocks: vec![Block::Paragraph {
            inlines: vec![
                Inline::Text {
                    text: "How to read this report. ".into(),
                    style: TextStyle {
                        bold: true,
                        ..TextStyle::default()
                    },
                },
                text("Superscript citations point to the source register. Figures preserve cited values or deterministic formulas. Bands and flags apply review thresholds; they are not ratings or recommendations."),
            ],
            style: ParagraphStyle::default(),
        }],
    });
    blocks
}

fn key_figures_table(document: &ComposedDocument) -> Block {
    Block::Table(TableBlock {
        columns: document
            .key_figures
            .iter()
            .map(|figure| ColumnSpec {
                header: figure.label.clone(),
                width: ColumnWidth::Percent((10_000 / document.key_figures.len().max(1)) as u16),
                align: Align::End,
                unit: figure.unit.clone(),
                format: NumberFormat {
                    unit: figure.unit.clone(),
                    decimals: None,
                    preserve_exact: true,
                },
            })
            .collect(),
        header_rows: vec![Row {
            cells: document
                .key_figures
                .iter()
                .map(|figure| figure.label.clone())
                .collect(),
            breakable: false,
        }],
        body_rows: vec![Row {
            cells: document
                .key_figures
                .iter()
                .map(|figure| {
                    let mut value = figure.value.clone();
                    if let Some(unit) = &figure.unit {
                        value.push(' ');
                        value.push_str(unit);
                    }
                    if let Some(cite) = figure.cite {
                        value.push_str(&format!(" [{cite}]"));
                    }
                    value
                })
                .collect(),
            breakable: false,
        }],
        footer_rows: Vec::new(),
        style: TableStyle {
            repeat_header: false,
            keep_header_with_rows: 1,
        },
    })
}

impl Document {
    pub fn from_composed(document: &ComposedDocument) -> Self {
        let long = matches!(
            document.options.depth,
            DocumentDepth::Full | DocumentDepth::Exhaustive
        );
        let classification = if document.options.sample
            && !document
                .options
                .classification
                .to_ascii_uppercase()
                .contains("SAMPLE")
        {
            format!(
                "{} · SAMPLE — FICTIONAL DATA",
                document.options.classification
            )
        } else {
            document.options.classification.clone()
        };
        let mut blocks = if long {
            long_cover(document, &classification)
        } else {
            short_masthead(document)
        };
        if long {
            blocks.push(Block::PageBreak);
            blocks.push(heading(1, "Contents", "contents"));
            blocks.push(Block::TocPlaceholder);
            blocks.push(Block::PageBreak);
            blocks.push(heading(1, "Figures and tables", "lists"));
            blocks.push(heading(2, "Figures", "list-of-figures"));
            if document.figures.is_empty() {
                blocks.push(paragraph("No figures in this evidence scope."));
            } else {
                blocks.extend(document.figures.iter().map(|figure| {
                    paragraph(&format!("Figure {} — {}", figure.number, figure.title))
                }));
            }
            blocks.push(heading(2, "Tables", "list-of-tables"));
            if document.tables.is_empty() {
                blocks.push(paragraph("No tables in this evidence scope."));
            } else {
                blocks.extend(
                    document.tables.iter().map(|table| {
                        paragraph(&format!("Table {} — {}", table.number, table.title))
                    }),
                );
            }
            blocks.push(Block::PageBreak);
        }
        append_composed_sections(&document.sections, &mut blocks);
        let footnotes = document
            .sources
            .iter()
            .map(|source| {
                let contents = source.link.as_ref().map_or_else(
                    || vec![text(&source.label)],
                    |target| {
                        vec![Inline::Link {
                            inlines: vec![text(&source.label)],
                            target: target.clone(),
                        }]
                    },
                );
                (source.number, contents)
            })
            .collect();
        Self {
            title: document.masthead.title.clone(),
            prefer_single_page: document.options.depth == DocumentDepth::Brief
                && matches!(
                    document.template,
                    DocumentTemplateId::InvestmentMemo
                        | DocumentTemplateId::PortfolioOnePager
                        | DocumentTemplateId::IntegrityReview
                ),
            context: format!(
                "{} · {}",
                document.masthead.title,
                document
                    .masthead
                    .eyebrow
                    .split(" · ")
                    .next()
                    .unwrap_or(concat!(crate::brand::product_name!(), " document"))
            ),
            classification,
            run_label: Some(document.fingerprint.chars().take(6).collect()),
            blocks,
            footnotes,
        }
    }

    pub fn from_dataset(title: &str, dataset: &SkillDataset) -> Self {
        let mut blocks = vec![
            heading(1, title, "cover"),
            paragraph(&dataset.methodology),
            heading(1, "Resolved data", "resolved-data"),
            Block::Table(TableBlock {
                columns: dataset
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(column_index, column)| {
                        let numeric = is_numeric_column(dataset, column_index);
                        ColumnSpec {
                            header: column.label.clone(),
                            width: if numeric {
                                ColumnWidth::Numeric
                            } else {
                                ColumnWidth::Auto
                            },
                            align: if numeric { Align::End } else { Align::Start },
                            unit: column.unit.clone(),
                            format: NumberFormat {
                                unit: column.unit.clone(),
                                decimals: None,
                                preserve_exact: true,
                            },
                        }
                    })
                    .collect(),
                header_rows: vec![Row {
                    cells: dataset
                        .columns
                        .iter()
                        .map(|column| column.label.clone())
                        .collect(),
                    breakable: false,
                }],
                body_rows: dataset
                    .rows
                    .iter()
                    .map(|row| Row {
                        cells: row.iter().map(cell_text).collect(),
                        breakable: false,
                    })
                    .collect(),
                footer_rows: Vec::new(),
                style: TableStyle {
                    repeat_header: true,
                    keep_header_with_rows: 2,
                },
            }),
        ];
        blocks.extend(
            dataset
                .charts
                .iter()
                .cloned()
                .enumerate()
                .map(|(index, spec)| {
                    let period_note = (matches!(
                        spec.kind(),
                        AnswerChartKind::Bar
                            | AnswerChartKind::GroupedBar
                            | AnswerChartKind::StackedBar
                    ) && spec.series().len() == 1
                        && spec.series()[0].points.len() > 1)
                        .then_some(" Prior periods in grey, latest in colour.")
                        .unwrap_or_default();
                    Block::Chart {
                        caption: vec![text(format!(
                            "Figure {}. {}{period_note}",
                            index + 1,
                            spec.source_note()
                        ))],
                        spec,
                    }
                }),
        );
        if !dataset.gaps.is_empty() {
            blocks.push(heading(1, "Data gaps", "data-gaps"));
            blocks.push(Block::Callout {
                kind: CalloutKind::DataGap,
                blocks: dataset
                    .gaps
                    .iter()
                    .map(|gap| paragraph(&format!("{} — {}", gap.key, gap.reason)))
                    .collect(),
            });
        }
        if !dataset.provenance.is_empty() {
            blocks.push(heading(1, "Sources", "sources"));
            for card in &dataset.provenance {
                let location = card.citation.as_ref().map_or_else(
                    || format!("{:?}", card.source_kind).to_ascii_lowercase(),
                    |citation| format!("{} · page {}", citation.document_id, citation.page),
                );
                let label = format!("{} — {} ({location})", card.id, card.label);
                let inlines = if let Some(citation) = &card.citation {
                    vec![Inline::Link {
                        inlines: vec![text(label)],
                        target: evidence_link(citation),
                    }]
                } else {
                    vec![text(label)]
                };
                blocks.push(Block::Paragraph {
                    inlines,
                    style: ParagraphStyle::default(),
                });
            }
        }
        Self {
            title: title.into(),
            prefer_single_page: false,
            context: "Verified local data".into(),
            classification: "INTERNAL".into(),
            run_label: None,
            blocks,
            footnotes: BTreeMap::new(),
        }
    }

    pub fn headings(&self) -> Vec<(String, String)> {
        fn collect(blocks: &[Block], output: &mut Vec<(String, String)>) {
            for block in blocks {
                match block {
                    Block::Heading { inlines, id, .. } if id != "cover" && id != "contents" => {
                        output.push((id.clone(), inline_text(inlines, &BTreeMap::new())));
                    }
                    Block::KeepTogether(inner) | Block::Callout { blocks: inner, .. } => {
                        collect(inner, output)
                    }
                    Block::List { items, .. } => {
                        for item in items {
                            collect(item, output);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut output = Vec::new();
        collect(&self.blocks, &mut output);
        output
    }

    pub fn has_page_refs(&self) -> bool {
        fn inlines_have_ref(inlines: &[Inline]) -> bool {
            inlines.iter().any(|inline| match inline {
                Inline::PageRef { .. } => true,
                Inline::Link { inlines, .. } => inlines_have_ref(inlines),
                _ => false,
            })
        }
        fn blocks_have_ref(blocks: &[Block]) -> bool {
            blocks.iter().any(|block| match block {
                Block::Heading { inlines, .. } | Block::Paragraph { inlines, .. } => {
                    inlines_have_ref(inlines)
                }
                Block::Figure { caption, .. } | Block::Chart { caption, .. } => {
                    inlines_have_ref(caption)
                }
                Block::Callout { blocks, .. } | Block::KeepTogether(blocks) => {
                    blocks_have_ref(blocks)
                }
                Block::List { items, .. } => items.iter().any(|item| blocks_have_ref(item)),
                _ => false,
            })
        }
        blocks_have_ref(&self.blocks)
    }
}

fn append_composed_sections(sections: &[DocSection], output: &mut Vec<Block>) {
    append_composed_sections_at_level(sections, output, 1);
}

fn append_composed_sections_at_level(sections: &[DocSection], output: &mut Vec<Block>, level: u8) {
    for section in sections {
        output.push(Block::Heading {
            level: level.min(3),
            inlines: vec![text(format!("{} {}", section.number, section.title))],
            id: section.id.clone(),
        });
        for block in &section.blocks {
            append_composed_block(block, output);
        }
        append_composed_sections_at_level(&section.children, output, level.saturating_add(1));
    }
}

fn append_composed_block(block: &DocBlock, output: &mut Vec<Block>) {
    match block {
        DocBlock::Paragraph(runs) => output.push(Block::Paragraph {
            inlines: composed_inlines(runs),
            style: ParagraphStyle::default(),
        }),
        DocBlock::NarrativeSlot { sentences, .. } => {
            output.extend(sentences.iter().map(|sentence| Block::Paragraph {
                inlines: vec![text(&sentence.text)],
                style: ParagraphStyle::default(),
            }));
        }
        DocBlock::Claims(claims) => output.push(Block::List {
            ordered: false,
            items: claims
                .iter()
                .map(|claim| {
                    vec![Block::Paragraph {
                        inlines: composed_inlines(&claim.runs),
                        style: ParagraphStyle::default(),
                    }]
                })
                .collect(),
        }),
        DocBlock::Table(table) => output.push(Block::Table(TableBlock {
            columns: table
                .columns
                .iter()
                .map(|column| {
                    let numeric = matches!(
                        column.kind,
                        DocColumnKind::Number | DocColumnKind::Period | DocColumnKind::Verdict
                    );
                    ColumnSpec {
                        header: column.label.clone(),
                        width: if numeric {
                            ColumnWidth::Numeric
                        } else {
                            ColumnWidth::Auto
                        },
                        align: if numeric { Align::End } else { Align::Start },
                        unit: None,
                        format: NumberFormat {
                            unit: None,
                            decimals: None,
                            preserve_exact: true,
                        },
                    }
                })
                .collect(),
            header_rows: vec![Row {
                cells: table
                    .columns
                    .iter()
                    .map(|column| column.label.clone())
                    .collect(),
                breakable: false,
            }],
            body_rows: table
                .rows
                .iter()
                .map(|row| Row {
                    cells: row
                        .cells
                        .iter()
                        .map(|runs| crate::documents::run_text(runs))
                        .collect(),
                    breakable: false,
                })
                .collect(),
            footer_rows: table
                .footnote
                .as_ref()
                .map(|footnote| Row {
                    cells: vec![footnote.clone()],
                    breakable: false,
                })
                .into_iter()
                .collect(),
            style: TableStyle {
                repeat_header: true,
                keep_header_with_rows: 2,
            },
        })),
        DocBlock::Chart(spec) => output.push(Block::Chart {
            caption: vec![text(spec.source_note())],
            spec: spec.clone(),
        }),
        DocBlock::Flags(flags) => output.push(Block::Callout {
            kind: CalloutKind::Warning,
            blocks: flags
                .iter()
                .map(|flag| Block::Paragraph {
                    inlines: composed_inlines(&flag.runs),
                    style: ParagraphStyle::default(),
                })
                .collect(),
        }),
        DocBlock::Callout { kind, title, items } => {
            let mut blocks = vec![Block::Paragraph {
                inlines: vec![Inline::Text {
                    text: title.clone(),
                    style: TextStyle {
                        bold: true,
                        ..TextStyle::default()
                    },
                }],
                style: ParagraphStyle::default(),
            }];
            blocks.extend(items.iter().map(|runs| Block::Paragraph {
                inlines: composed_inlines(runs),
                style: ParagraphStyle::default(),
            }));
            output.push(Block::Callout {
                kind: match kind {
                    ComposedCalloutKind::Warning => CalloutKind::Warning,
                    ComposedCalloutKind::DataGap => CalloutKind::DataGap,
                    ComposedCalloutKind::Note | ComposedCalloutKind::Verification => {
                        CalloutKind::Note
                    }
                },
                blocks,
            });
        }
        DocBlock::Quote {
            text: quote,
            locator,
            cite,
        } => output.push(Block::Callout {
            kind: CalloutKind::Note,
            blocks: vec![Block::Paragraph {
                inlines: vec![
                    Inline::Text {
                        text: format!("“{quote}” — {locator}"),
                        style: TextStyle {
                            italic: true,
                            ..TextStyle::default()
                        },
                    },
                    Inline::FootnoteRef { number: *cite },
                ],
                style: ParagraphStyle::default(),
            }],
        }),
        DocBlock::KeyValues(values) => output.push(Block::Table(TableBlock {
            columns: vec![text_column("Item"), text_column("Verified value")],
            header_rows: vec![Row {
                cells: vec!["Item".into(), "Verified value".into()],
                breakable: false,
            }],
            body_rows: values
                .iter()
                .map(|(label, runs)| Row {
                    cells: vec![label.clone(), crate::documents::run_text(runs)],
                    breakable: false,
                })
                .collect(),
            footer_rows: Vec::new(),
            style: TableStyle {
                repeat_header: true,
                keep_header_with_rows: 2,
            },
        })),
        DocBlock::Scorecard(rows) => output.push(Block::Table(TableBlock {
            columns: vec![
                text_column("Area"),
                text_column("Band"),
                text_column("Basis"),
                text_column("Section"),
            ],
            header_rows: vec![Row {
                cells: vec![
                    "Area".into(),
                    "Band".into(),
                    "Basis".into(),
                    "Section".into(),
                ],
                breakable: false,
            }],
            body_rows: rows
                .iter()
                .map(|row| Row {
                    cells: vec![
                        row.area.clone(),
                        format!("{:?}", row.band),
                        crate::documents::run_text(&row.basis),
                        row.section_ref.clone(),
                    ],
                    breakable: false,
                })
                .collect(),
            footer_rows: Vec::new(),
            style: TableStyle {
                repeat_header: true,
                keep_header_with_rows: 2,
            },
        })),
        DocBlock::Stub {
            title,
            would_contain,
            ..
        } => output.push(Block::Callout {
            kind: CalloutKind::DataGap,
            blocks: vec![paragraph(&format!(
                "{title} — evidence needed. {would_contain}"
            ))],
        }),
        DocBlock::PageBreak => output.push(Block::PageBreak),
    }
}

fn composed_inlines(runs: &[ComposedRun]) -> Vec<Inline> {
    runs.iter()
        .flat_map(|run| match run {
            ComposedRun::Text { text, emphasis } => vec![Inline::Text {
                text: text.clone(),
                style: TextStyle {
                    bold: *emphasis == Emphasis::Strong,
                    italic: *emphasis == Emphasis::Italic,
                    monospace: false,
                },
            }],
            ComposedRun::Cite { number } => vec![Inline::FootnoteRef { number: *number }],
            ComposedRun::Value { exact, cite } => {
                let mut inlines = vec![Inline::Text {
                    text: exact.clone(),
                    style: TextStyle::default(),
                }];
                if let Some(number) = cite {
                    inlines.push(Inline::FootnoteRef { number: *number });
                }
                inlines
            }
        })
        .collect()
}

fn text_column(header: &str) -> ColumnSpec {
    ColumnSpec {
        header: header.into(),
        width: ColumnWidth::Auto,
        align: Align::Start,
        unit: None,
        format: NumberFormat {
            unit: None,
            decimals: None,
            preserve_exact: true,
        },
    }
}

pub fn inline_text(inlines: &[Inline], pages: &BTreeMap<String, u32>) -> String {
    let mut output = String::new();
    for inline in inlines {
        match inline {
            Inline::Text { text, .. } => output.push_str(text),
            Inline::FootnoteRef { number } => output.push_str(&format!("[{number}]")),
            Inline::Link { inlines, .. } => output.push_str(&inline_text(inlines, pages)),
            Inline::PageRef { target_id } => output.push_str(
                &pages
                    .get(target_id)
                    .map(u32::to_string)
                    .unwrap_or_else(|| "?".into()),
            ),
            Inline::LineBreak => output.push('\n'),
        }
    }
    output
}

pub fn first_link(inlines: &[Inline]) -> Option<String> {
    inlines.iter().find_map(|inline| match inline {
        Inline::Link { target, .. } => Some(target.clone()),
        _ => None,
    })
}

pub fn footnote_numbers(inlines: &[Inline]) -> Vec<u32> {
    let mut numbers = Vec::new();
    for inline in inlines {
        match inline {
            Inline::FootnoteRef { number } => numbers.push(*number),
            Inline::Link { inlines, .. } => numbers.extend(footnote_numbers(inlines)),
            _ => {}
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

fn heading(level: u8, value: &str, id: &str) -> Block {
    Block::Heading {
        level,
        inlines: vec![text(value)],
        id: id.into(),
    }
}

fn paragraph(value: &str) -> Block {
    Block::Paragraph {
        inlines: vec![text(value)],
        style: ParagraphStyle::default(),
    }
}

fn text(value: impl Into<String>) -> Inline {
    Inline::Text {
        text: value.into(),
        style: TextStyle::default(),
    }
}

fn is_numeric_column(dataset: &SkillDataset, column_index: usize) -> bool {
    let cells = dataset
        .rows
        .iter()
        .filter_map(|row| row.get(column_index))
        .collect::<Vec<_>>();
    cells
        .iter()
        .any(|cell| matches!(cell, CellValue::Exact { .. } | CellValue::Derived { .. }))
        && cells.iter().all(|cell| {
            matches!(
                cell,
                CellValue::Exact { .. } | CellValue::Derived { .. } | CellValue::Missing { .. }
            )
        })
}

fn evidence_link(citation: &crate::contracts::Citation) -> String {
    let mut url =
        url::Url::parse(crate::brand::EVIDENCE_URL).expect("static evidence URL is valid");
    url.query_pairs_mut()
        .append_pair("documentId", &citation.document_id)
        .append_pair("recordId", &citation.backend_record_id)
        .append_pair("page", &citation.page.to_string())
        .append_pair("x1", &citation.bbox.x1.to_string())
        .append_pair("y1", &citation.bbox.y1.to_string())
        .append_pair("x2", &citation.bbox.x2.to_string())
        .append_pair("y2", &citation.bbox.y2.to_string());
    url.into()
}

fn cell_text(cell: &CellValue) -> String {
    match cell {
        CellValue::Exact { value, .. }
        | CellValue::Derived { value, .. }
        | CellValue::Text { value } => value.clone(),
        CellValue::Missing { reason } => reason.clone(),
    }
}
