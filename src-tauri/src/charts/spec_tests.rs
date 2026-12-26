use super::{plan::plan, spec::*};
use crate::{contracts::ProvenanceClass, runtime::terminal::TerminalOutput};
use std::collections::BTreeMap;

fn draft() -> ChartDraft {
    ChartDraft {
        version: 1,
        title: "Revenue".into(),
        columns: vec!["date".into(), "value".into()],
        data: vec![BTreeMap::from([
            ("date".into(), Some("2026-01-01".into())),
            ("value".into(), Some("9,007,199,254,740,993.001".into())),
        ])],
        row_citations: vec![vec![]],
        series: vec![Series {
            key: "value".into(),
            label: "Revenue".into(),
            provenance: ProvenanceClass::Analyst,
            stack_id: None,
        }],
        kind: ChartKind::Kpi {
            value_key: "value".into(),
        },
    }
}
#[test]
fn constructor_validates_keys_decimals_citations_and_bounds() {
    let d = draft();
    let spec = ChartSpecV1::new(d.clone()).unwrap();
    assert_eq!(
        spec.draft().data[0]["value"].as_deref(),
        Some("9,007,199,254,740,993.001")
    );
    assert_eq!(spec.plot().rows[0]["value"], Some(10000));
    let mut invalid = d.clone();
    invalid.series[0].key = "missing".into();
    assert!(ChartSpecV1::new(invalid).is_err());
    let mut invalid = d.clone();
    invalid.data[0].insert("value".into(), Some("not a number".into()));
    assert!(ChartSpecV1::new(invalid).is_err());
    let mut invalid = d.clone();
    invalid.row_citations.clear();
    assert!(ChartSpecV1::new(invalid).is_err());
    let mut invalid = d.clone();
    invalid.series[0].provenance = ProvenanceClass::Sourced;
    assert!(ChartSpecV1::new(invalid).unwrap_err().contains("uncited"));
    let mut invalid = d.clone();
    invalid.data = vec![d.data[0].clone(); 1001];
    invalid.row_citations = vec![vec![]; 1001];
    assert!(ChartSpecV1::new(invalid).is_err());
    let mut invalid = d.clone();
    invalid.data[0].insert("undeclared".into(), None);
    assert!(ChartSpecV1::new(invalid).is_err());
    let mut wire = serde_json::to_value(spec).unwrap();
    wire["plot"]["rows"][0]["value"] = 0.into();
    assert!(serde_json::from_value::<ChartSpecV1>(wire).is_err());
}

#[test]
fn exact_geometry_preserves_fractions_tiny_values_and_large_stacks() {
    let mut d = draft();
    d.series[0].provenance = ProvenanceClass::Derived;
    d.data[0].insert("value".into(), Some("1/3".into()));
    let chart = ChartSpecV1::new(d.clone()).unwrap();
    assert_eq!(chart.plot().calculation_version, Some(2));
    assert_eq!(chart.plot().rows[0]["value"], Some(10000));
    assert_eq!(chart.plot().ticks[1].label, "1/12");
    assert_eq!(chart.plot().ticks[4].label, "1/3");
    let wire = serde_json::to_value(&chart).unwrap();
    assert_eq!(serde_json::from_value::<ChartSpecV1>(wire).unwrap(), chart);
    d.series[0].provenance = ProvenanceClass::Analyst;
    assert!(ChartSpecV1::new(d.clone()).is_err());
    d.data[0].insert(
        "value".into(),
        Some("0.0000000000000000000000000001".into()),
    );
    let tiny = ChartSpecV1::new(d.clone()).unwrap();
    assert_eq!(tiny.plot().rows[0]["value"], Some(10000));
    assert_eq!(tiny.plot().ticks[4].label, "0.0000000000000000000000000001");
    d.kind = ChartKind::Bar {
        x_key: "date".into(),
    };
    let mut huge = d.data[0].clone();
    huge.insert("value".into(), Some("79228162514264337593543950335".into()));
    d.data.push(huge);
    d.row_citations.push(vec![]);
    let mixed = ChartSpecV1::new(d.clone()).unwrap();
    assert_eq!(mixed.plot().rows[0]["value"], Some(0));
    assert_eq!(mixed.plot().rows[1]["value"], Some(10000));
    assert_eq!(mixed.draft().data, d.data);
    d.kind = ChartKind::StackedBar {
        x_key: "date".into(),
    };
    d.columns.push("second".into());
    d.series[0].stack_id = Some("total".into());
    let mut second = d.series[0].clone();
    second.key = "second".into();
    d.series.push(second);
    for row in &mut d.data {
        row.insert("second".into(), row["value"].clone());
    }
    let stacked = ChartSpecV1::new(d).unwrap();
    assert_eq!(stacked.plot().rows[1]["value"], Some(5000));
    assert_eq!(
        stacked.plot().ticks[4].label,
        "158456325028528675187087900670"
    );
}

#[test]
fn historical_geometry_reopens_unchanged_and_versioned_geometry_rejects_tampering() {
    let mut d = draft();
    d.data[0].insert("value".into(), Some("0.1".into()));
    let chart = ChartSpecV1::new(d).unwrap();
    let mut historical = serde_json::to_value(&chart).unwrap();
    historical["plot"] = serde_json::json!({
        "rows": [{"value": 1000}], "domain": [0, 10000],
        "ticks": [
            {"position": 0, "label": "0"},
            {"position": 2500, "label": "0.25"},
            {"position": 5000, "label": "0.5"},
            {"position": 7500, "label": "0.75"},
            {"position": 10000, "label": "1"}
        ]
    });
    let reopened: ChartSpecV1 = serde_json::from_value(historical.clone()).unwrap();
    assert_eq!(reopened.plot().calculation_version, None);
    assert_eq!(serde_json::to_value(reopened).unwrap(), historical);
    for version in [None, Some(1), Some(3)] {
        let mut wire = serde_json::to_value(&chart).unwrap();
        if let Some(version) = version {
            wire["plot"]["calculationVersion"] = version.into();
        } else {
            wire["plot"]
                .as_object_mut()
                .unwrap()
                .remove("calculationVersion");
        }
        assert!(serde_json::from_value::<ChartSpecV1>(wire).is_err());
    }
    let mut wire = serde_json::to_value(chart).unwrap();
    wire["plot"]["ticks"][4]["label"] = "0.1001".into();
    assert!(serde_json::from_value::<ChartSpecV1>(wire).is_err());
}
#[test]
fn financial_terminal_dimensions_produce_exact_category_charts() {
    for dimension in ["company", "metric"] {
        let output = TerminalOutput {
            columns: vec![dimension.into(), "value".into(), "provenance".into()],
            rows: [
                ("First", "9007199254740993.001"),
                ("Second", "9007199254740993.002"),
            ]
            .into_iter()
            .map(|(label, value)| {
                BTreeMap::from([
                    (dimension.into(), label.into()),
                    ("value".into(), value.into()),
                    ("provenance".into(), "analyst".into()),
                ])
            })
            .collect(),
            row_citations: vec![vec![], vec![]],
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::from([("value".into(), "USD".into())]),
            chart: None,
            chart_note: None,
            export_block_reason: None,
            message: String::new(),
            reason: None,
            next_action: None,
        };
        let chart = plan(&output, "Financial categories", None)
            .unwrap()
            .chart
            .unwrap();
        assert_eq!(
            chart.draft().kind,
            ChartKind::Bar {
                x_key: dimension.into()
            }
        );
        for (row, original) in chart.draft().data.iter().zip(&output.rows) {
            assert_eq!(row["value"].as_deref(), Some(original["value"].as_str()));
        }
    }
}

#[test]
fn planner_overrides_bad_suggestions_and_sorts_dates_with_their_citations() {
    let mut output = TerminalOutput {
        export_block_reason: None,
        column_labels: Default::default(),
        column_provenance: BTreeMap::new(),
        column_units: BTreeMap::new(),
        chart: None,
        chart_note: None,
        columns: vec!["date".into(), "value".into(), "provenance".into()],
        rows: vec![],
        row_citations: vec![vec![], vec![]],
        message: String::new(),
        reason: None,
        next_action: None,
    };
    for (date, value) in [("2026-02-01", "2"), ("2026-01-01", "1")] {
        output.rows.push(BTreeMap::from([
            ("date".into(), date.into()),
            ("value".into(), value.into()),
            ("provenance".into(), "analyst".into()),
        ]));
    }
    let result = plan(
        &output,
        "Values",
        Some(&ChartKind::Kpi {
            value_key: "value".into(),
        }),
    )
    .unwrap();
    assert!(result.reason.contains("overridden"));
    let chart = result.chart.unwrap();
    assert!(matches!(chart.draft().kind, ChartKind::Line { .. }));
    assert_eq!(chart.draft().data[0]["value"].as_deref(), Some("1"));
    output.rows[1].insert("date".into(), "2026-02-01".into());
    assert!(matches!(
        plan(&output, "Repeated dates", None)
            .unwrap()
            .chart
            .unwrap()
            .draft()
            .kind,
        ChartKind::Table
    ));
}
