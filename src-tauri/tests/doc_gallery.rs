use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};

use chrono::{TimeZone, Utc};
use nikti_lib::{
    contracts::{
        ArtifactKind, BBox, CellValue, Citation, DataGap, DatasetColumn, DocumentTemplateId,
        EvidenceCard, EvidenceKind, SeriesKey, SkillDataset, SourceKind, canonical_period_ordinal,
    },
    documents::compose::{self, CompositionInput},
    skills::render,
};

const TEMPLATES: [(DocumentTemplateId, &str); 12] = [
    (DocumentTemplateId::IntegrityReview, "integrity-review"),
    (DocumentTemplateId::InvestmentMemo, "investment-memo"),
    (DocumentTemplateId::CreditMemo, "credit-memo"),
    (DocumentTemplateId::IcPaper, "ic-paper"),
    (DocumentTemplateId::CompanyBrief, "company-brief"),
    (DocumentTemplateId::PortfolioOnePager, "portfolio-one-pager"),
    (
        DocumentTemplateId::SurveillanceReport,
        "surveillance-report",
    ),
    (DocumentTemplateId::RedFlagChecklist, "red-flag-checklist"),
    (DocumentTemplateId::CheckReport, "check-report"),
    (DocumentTemplateId::MarketBrief, "market-brief"),
    (DocumentTemplateId::BoardDeck, "board-deck"),
    (DocumentTemplateId::DataAppendix, "data-appendix"),
];

#[test]
#[ignore = "manual document contact-sheet generator"]
fn build_doc_gallery() {
    let root = gallery_root();
    std::fs::create_dir_all(&root).unwrap();
    let dataset = fixture_dataset();
    let mut cards = Vec::new();

    for (template, slug) in TEMPLATES {
        let options = compose::default_options(template);
        let document = compose::compose(
            template,
            options,
            CompositionInput {
                title: "Example Meridian Materials",
                title_ar: Some("مواد ميريديان التجريبية"),
                dataset: &dataset,
                claims: &[],
                unsupported: &[
                    "Drivers of the net income increase are not covered by the cited statements"
                        .into(),
                ],
                model: None,
                composition_notes: Vec::new(),
            },
        );
        let mut links = Vec::new();
        for (kind, extension) in [
            (ArtifactKind::Pdf, "pdf"),
            (ArtifactKind::Docx, "docx"),
            (ArtifactKind::Pptx, "pptx"),
            (ArtifactKind::Xlsx, "xlsx"),
        ] {
            let path = root.join(format!("{slug}.{extension}"));
            let bytes = render::render(kind, &document)
                .unwrap_or_else(|error| panic!("could not render {slug}.{extension}: {error}"));
            std::fs::write(&path, bytes).unwrap();
            links.push(format!(
                "<a href=\"{}\">{}</a>",
                path.file_name().unwrap().to_string_lossy(),
                extension.to_ascii_uppercase()
            ));
        }
        let pdf = std::fs::read(root.join(format!("{slug}.pdf"))).unwrap();
        let thumbnail = render::png::render_pdf_thumbnail(&pdf, 720).unwrap();
        std::fs::write(root.join(format!("{slug}.png")), thumbnail).unwrap();
        cards.push(format!(
            "<article><img src=\"{slug}.png\" alt=\"{slug} first page\"><h2>{}</h2><p>{}</p></article>",
            title(slug),
            links.join(" · ")
        ));
    }

    let office_previews = convert_office_previews(&root);
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{product} document gallery</title><style>{}</style></head><body><header><p>{product}</p><h1>Document gallery</h1><span>Deterministic fixture · {}{}</span></header><main>{}</main></body></html>",
        "body{margin:0;background:#101315;color:#e7ecea;font:14px Inter,system-ui,sans-serif}header{padding:32px 4vw;border-bottom:1px solid #303638}header p{color:#00d991;font-weight:700;text-transform:uppercase;letter-spacing:.12em}header h1{margin:.2rem 0;font-size:32px}header span{color:#9ba6a2}main{display:grid;grid-template-columns:repeat(auto-fit,minmax(320px,1fr));gap:18px;padding:24px 4vw}article{background:#181d1f;border:1px solid #303638;border-radius:10px;padding:14px}img{width:100%;height:430px;object-fit:contain;background:#fff}h2{font-size:16px}a{color:#70e6b8}",
        Utc::now().format("%Y-%m-%d"),
        if office_previews {
            " · Office previews generated"
        } else {
            " · Office files linked (LibreOffice not found)"
        },
        cards.join(""),
        product = nikti_lib::brand::NAME
    );
    std::fs::write(root.join("index.html"), html).unwrap();
    println!("document gallery: {}", root.join("index.html").display());
}

fn gallery_root() -> PathBuf {
    std::env::var_os(nikti_lib::setting_name!("DOC_GALLERY"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join("target")
                .join("doc-gallery")
        })
}

fn title(slug: &str) -> String {
    slug.split('-')
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn convert_office_previews(root: &Path) -> bool {
    let available = Command::new("soffice").arg("--version").output().is_ok();
    if !available {
        return false;
    }
    let preview_root = root.join(".office-preview");
    if std::fs::create_dir_all(&preview_root).is_err() {
        return false;
    }
    for (_, slug) in TEMPLATES {
        for extension in ["docx", "pptx"] {
            let source = root.join(format!("{slug}.{extension}"));
            let preview_source = preview_root.join(format!("{slug}-{extension}.{extension}"));
            if std::fs::copy(&source, &preview_source).is_err() {
                continue;
            }
            let status = Command::new("soffice")
                .args(["--headless", "--convert-to", "pdf", "--outdir"])
                .arg(&preview_root)
                .arg(&preview_source)
                .status();
            if !status.is_ok_and(|status| status.success()) {
                continue;
            }
            let converted = preview_root.join(format!("{slug}-{extension}.pdf"));
            if let Ok(bytes) = std::fs::read(&converted)
                && let Ok(png) = render::png::render_pdf_thumbnail(&bytes, 720)
            {
                let _ = std::fs::write(root.join(format!("{slug}-{extension}.png")), png);
            }
        }
    }
    let _ = std::fs::remove_dir_all(preview_root);
    true
}

fn fixture_dataset() -> SkillDataset {
    let as_of = Utc.with_ymd_and_hms(2026, 10, 4, 0, 0, 0).unwrap();
    let mut provenance = [
        (
            "net-income-FY2022",
            "Net income · FY2022",
            "net_income",
            "FY2022",
            2022,
            "118402",
            41,
        ),
        (
            "net-income-FY2023",
            "Net income · FY2023",
            "net_income",
            "FY2023",
            2023,
            "131950",
            42,
        ),
        (
            "net-income-FY2024",
            "Net income · FY2024",
            "net_income",
            "FY2024",
            2024,
            "149317",
            42,
        ),
        (
            "revenue-FY2024",
            "Revenue · FY2024",
            "revenue",
            "FY2024",
            2024,
            "1284660",
            40,
        ),
        (
            "borrowings-FY2024",
            "Total borrowings · FY2024",
            "borrowings",
            "FY2024",
            2024,
            "412000",
            55,
        ),
    ]
    .into_iter()
    .map(
        |(id, label, metric, period, _ordinal, value, page)| EvidenceCard {
            id: id.into(),
            kind: EvidenceKind::Fact,
            label: label.into(),
            summary: format!("{label} was {value} SAR thousand."),
            values: BTreeMap::from([("V1".into(), value.into())]),
            series_key: Some(SeriesKey {
                entity_id: "sample-meridian-materials".into(),
                entity_name: "Example Meridian Materials".into(),
                metric: metric.into(),
                period: period.into(),
                period_ordinal: canonical_period_ordinal(period)
                    .expect("fixture period is canonical"),
                unit: Some("SAR thousand".into()),
            }),
            citation: Some(Citation {
                document_id: "annual-report-2024".into(),
                backend_record_id: id.into(),
                page,
                bbox: BBox {
                    x1: 0.1,
                    y1: 0.1,
                    x2: 0.9,
                    y2: 0.2,
                },
                record_as_of: as_of,
            }),
            source_kind: SourceKind::LocalDocument,
            as_of,
            confidence: 1.0,
            used_by: Vec::new(),
        },
    )
    .collect::<Vec<_>>();
    provenance.extend([
        EvidenceCard {
            id: "refinancing-finding".into(),
            kind: EvidenceKind::Finding,
            label: "Facility refinancing".into(),
            summary: "A facility maturing next fiscal year is under refinancing discussion with lenders.".into(),
            values: BTreeMap::from([
                ("severity".into(), "medium".into()),
                ("quote".into(), "The company is in discussion with lenders regarding the refinancing of a facility maturing in the next fiscal year.".into()),
            ]),
            series_key: None,
            citation: Some(Citation {
                document_id: "annual-report-2024".into(),
                backend_record_id: "refinancing-finding".into(),
                page: 63,
                bbox: BBox { x1: 0.1, y1: 0.1, x2: 0.9, y2: 0.2 },
                record_as_of: as_of,
            }),
            source_kind: SourceKind::LocalDocument,
            as_of,
            confidence: 1.0,
            used_by: Vec::new(),
        },
        EvidenceCard {
            id: "related-party-finding".into(),
            kind: EvidenceKind::Finding,
            label: "Related-party concentration".into(),
            summary: "Sales to an affiliated distributor exceeded the related-party concentration threshold.".into(),
            values: BTreeMap::from([
                ("severity".into(), "high".into()),
                ("quote".into(), "Sales to an affiliated distributor exceed the concentration threshold.".into()),
            ]),
            series_key: None,
            citation: Some(Citation {
                document_id: "annual-report-2024".into(),
                backend_record_id: "related-party-finding".into(),
                page: 71,
                bbox: BBox { x1: 0.1, y1: 0.1, x2: 0.9, y2: 0.2 },
                record_as_of: as_of,
            }),
            source_kind: SourceKind::Derived,
            as_of,
            confidence: 1.0,
            used_by: Vec::new(),
        },
        EvidenceCard {
            id: "supplier-relationship".into(),
            kind: EvidenceKind::Edge,
            label: "Supplier relationship".into(),
            summary: "Example Meridian Materials uses Gulf Bulk Logistics as a disclosed related-party supplier.".into(),
            values: BTreeMap::from([
                ("from".into(), "Example Meridian Materials".into()),
                ("to".into(), "Gulf Bulk Logistics".into()),
                ("relationship".into(), "Supplier, disclosed in the related-party note".into()),
            ]),
            series_key: None,
            citation: Some(Citation {
                document_id: "annual-report-2024".into(),
                backend_record_id: "supplier-relationship".into(),
                page: 71,
                bbox: BBox { x1: 0.1, y1: 0.1, x2: 0.9, y2: 0.2 },
                record_as_of: as_of,
            }),
            source_kind: SourceKind::LocalDocument,
            as_of,
            confidence: 1.0,
            used_by: Vec::new(),
        },
    ]);
    let rows = vec![
        vec![
            CellValue::Text {
                value: "FY2022".into(),
            },
            CellValue::Missing {
                reason: "Not available".into(),
            },
            CellValue::Exact {
                value: "118402".into(),
                card_id: Some("net-income-FY2022".into()),
            },
            CellValue::Missing {
                reason: "Not available".into(),
            },
        ],
        vec![
            CellValue::Text {
                value: "FY2023".into(),
            },
            CellValue::Missing {
                reason: "Not available".into(),
            },
            CellValue::Exact {
                value: "131950".into(),
                card_id: Some("net-income-FY2023".into()),
            },
            CellValue::Missing {
                reason: "Not available".into(),
            },
        ],
        vec![
            CellValue::Text {
                value: "FY2024".into(),
            },
            CellValue::Exact {
                value: "1284660".into(),
                card_id: Some("revenue-FY2024".into()),
            },
            CellValue::Exact {
                value: "149317".into(),
                card_id: Some("net-income-FY2024".into()),
            },
            CellValue::Exact {
                value: "412000".into(),
                card_id: Some("borrowings-FY2024".into()),
            },
        ],
    ];
    SkillDataset {
        columns: vec![
            DatasetColumn {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            DatasetColumn {
                id: "revenue".into(),
                label: "Revenue".into(),
                unit: Some("SAR thousand".into()),
            },
            DatasetColumn {
                id: "net_income".into(),
                label: "Net income".into(),
                unit: Some("SAR thousand".into()),
            },
            DatasetColumn {
                id: "borrowings".into(),
                label: "Total borrowings".into(),
                unit: Some("SAR thousand".into()),
            },
        ],
        rows,
        provenance,
        gaps: vec![
            DataGap {
                key: "Revenue FY2022 and FY2023".into(),
                reason: "Not present in the attached annual report extract".into(),
            },
            DataGap {
                key: "Total borrowings FY2022 and FY2023".into(),
                reason: "Not present in the attached annual report extract".into(),
            },
        ],
        charts: Vec::new(),
        computed_at: as_of,
        methodology: "Deterministic fictional fixture for the document gallery.".into(),
    }
}
