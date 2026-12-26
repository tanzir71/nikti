use std::path::PathBuf;

use chrono::Utc;
use nikti_lib::{
    contracts::{ArtifactKind, CellValue, ChartSpec, DatasetColumn, SkillDataset},
    skills::render,
};

#[test]
fn generated_renderer_outputs_are_available_to_the_secret_scan() {
    let chart: ChartSpec = serde_json::from_value(serde_json::json!({
        "id": "fixture-chart",
        "supersedes": null,
        "kind": "bar",
        "title": "Verified revenue",
        "subtitle": null,
        "x": { "id": "period", "label": "Period", "unit": null },
        "y": [{ "id": "value", "label": "Revenue", "unit": "SAR" }],
        "series": [{
            "id": "revenue", "label": "Revenue", "kindOverride": null, "axis": 0,
            "points": [
                { "x": "FY2023", "xOrdinal": 2023, "y": "100", "cardId": null },
                { "x": "FY2024", "xOrdinal": 2024, "y": "125", "cardId": null }
            ]
        }],
        "annotations": [],
        "palette": { "name": "default_workspace" },
        "numberFormat": { "unit": "SAR", "decimals": null, "preserveExact": true },
        "sourceNote": "Exact local fixture",
        "cardIds": []
    }))
    .unwrap();
    let dataset = SkillDataset {
        columns: vec![
            DatasetColumn {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            DatasetColumn {
                id: "revenue".into(),
                label: "Revenue".into(),
                unit: Some("SAR".into()),
            },
            DatasetColumn {
                id: "note".into(),
                label: "Finding".into(),
                unit: None,
            },
        ],
        rows: vec![
            vec![
                CellValue::Text {
                    value: "FY2023".into(),
                },
                CellValue::Exact {
                    value: "100".into(),
                    card_id: None,
                },
                CellValue::Text {
                    value: "Refinancing of a facility maturing in the next financial year".into(),
                },
            ],
            vec![
                CellValue::Text {
                    value: "FY2024".into(),
                },
                CellValue::Exact {
                    value: "125".into(),
                    card_id: None,
                },
                CellValue::Text {
                    value: "Al Noor Cement → Gulf Bulk Logistics".into(),
                },
            ],
        ],
        provenance: Vec::new(),
        gaps: Vec::new(),
        charts: vec![chart],
        computed_at: Utc::now(),
        methodology: "Generated locally for the renderer artifact scanning gate.".into(),
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("artifact-fixtures");
    std::fs::create_dir_all(&root).unwrap();
    for (kind, extension) in [
        (ArtifactKind::Docx, "docx"),
        (ArtifactKind::Xlsx, "xlsx"),
        (ArtifactKind::Pdf, "pdf"),
        (ArtifactKind::Png, "png"),
        (ArtifactKind::Svg, "svg"),
        (ArtifactKind::Markdown, "md"),
        (ArtifactKind::Pptx, "pptx"),
    ] {
        let bytes = render::render_dataset(kind, "Renderer scan fixture", &dataset).unwrap();
        assert!(!bytes.is_empty());
        std::fs::write(root.join(format!("renderer.{extension}")), bytes).unwrap();
    }
}
