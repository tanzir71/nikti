use super::transform::*;
use crate::{
    contracts::{BBox, Citation},
    runtime::terminal::{self, TerminalOutput},
};
use std::collections::BTreeMap;

fn data(values: &[&str]) -> TerminalOutput {
    TerminalOutput {
        export_block_reason: None,
        column_labels: Default::default(),
        column_provenance: BTreeMap::new(),
        column_units: BTreeMap::new(),
        chart: None,
        chart_note: None,
        columns: vec!["region".into(), "value".into(), "date".into()],
        rows: values
            .iter()
            .map(|value| {
                BTreeMap::from([
                    ("region".into(), "North".into()),
                    ("value".into(), (*value).into()),
                    ("date".into(), "2026-01-15T01:30:00+05:30".into()),
                ])
            })
            .collect(),
        row_citations: values
            .iter()
            .enumerate()
            .map(|(i, _)| {
                vec![Citation {
                    document_id: format!("doc-{i}"),
                    backend_record_id: format!("record-{i}"),
                    record_as_of: chrono::DateTime::from_timestamp(0, 0).unwrap(),
                    page: 1,
                    bbox: BBox {
                        x1: 0.,
                        y1: 0.,
                        x2: 1.,
                        y2: 1.,
                    },
                }]
            })
            .collect(),
        message: String::new(),
        reason: None,
        next_action: None,
    }
}

#[test]
fn group_unions_input_citations_and_marks_derived() {
    let mut output = data(&["10", "30", "20"]);
    let parsed=terminal::parse("ACME FA | group region sum value as total avg value as mean min value as low max value as high count value as count | sort total desc | select total,mean,low,high,count | limit 1").unwrap();
    terminal::apply_pipeline(&mut output, &parsed.pipeline).unwrap();
    assert_eq!(output.rows[0]["total"], "60");
    assert_eq!(output.rows[0]["mean"], "20");
    assert_eq!(output.rows[0]["low"], "10");
    assert_eq!(output.rows[0]["high"], "30");
    assert_eq!(output.rows[0]["count"], "3");
    assert_eq!(output.rows[0]["provenance"], "derived");
    assert_eq!(output.row_citations[0].len(), 3);
}

#[test]
fn exact_percentages_and_zero_have_no_rounding_or_fabricated_zero() {
    let mut output = data(&["1", "2", "3"]);
    derive(&mut output, "value", DerivedOp::PercentOfTotal, "share").unwrap();
    assert_eq!(output.rows[0]["share"], "50/3");
    assert_eq!(output.rows[1]["share"], "100/3");
    assert_eq!(output.rows[2]["share"], "50");
    assert!(output.row_citations.iter().all(|c| c.len() == 3));
    let mut output = data(&["0", "0"]);
    derive(&mut output, "value", DerivedOp::PercentOfTotal, "share").unwrap();
    assert_eq!(output.rows[0]["share"], "");
    assert!(output.reason.unwrap().contains("undefined"));
}

#[test]
fn mixed_numeric_and_categorical_sort_is_transitive_and_keeps_citations() {
    let mut output = data(&["2", "1a", "10", "-1/3", "FY2024", "0.5", ""]);
    let command = terminal::parse("ACME FA | sort value asc").unwrap();
    terminal::apply_pipeline(&mut output, &command.pipeline).unwrap();
    assert_eq!(
        output
            .rows
            .iter()
            .map(|r| r["value"].as_str())
            .collect::<Vec<_>>(),
        ["-1/3", "0.5", "2", "10", "", "1a", "FY2024"]
    );
    assert_eq!(
        output
            .row_citations
            .iter()
            .map(|c| c[0].document_id.as_str())
            .collect::<Vec<_>>(),
        [
            "doc-3", "doc-5", "doc-0", "doc-2", "doc-6", "doc-1", "doc-4"
        ]
    );
    // Re-sorting a result must preserve its order, including category boundaries.
    let sorted = output.clone();
    terminal::apply_pipeline(&mut output, &command.pipeline).unwrap();
    assert_eq!(output, sorted);
}

#[test]
fn fractions_chain_through_aggregation_filter_sort_and_chart_with_citations() {
    let mut output = data(&["0", "0", "1"]);
    let pipeline=terminal::parse("ACME FA | group region avg value as mean | derive mean percent_of_total as share | select mean,share | chart").unwrap();
    terminal::apply_pipeline(&mut output, &pipeline.pipeline).unwrap();
    assert_eq!(output.rows[0]["mean"], "1/3");
    assert_eq!(output.rows[0]["share"], "100");
    assert_eq!(output.row_citations[0].len(), 3);
    let chart = output.chart.as_ref().unwrap();
    assert_eq!(chart.draft().data[0]["mean"].as_deref(), Some("1/3"));
    assert_eq!(chart.plot().calculation_version, Some(2));
    let mut output = data(&["1/2", "2/3", "1/3", "-1/4"]);
    output
        .column_provenance
        .insert("value".into(), crate::contracts::ProvenanceClass::Derived);
    let pipeline = terminal::parse("ACME FA | where value < 0.5 | sort value asc").unwrap();
    terminal::apply_pipeline(&mut output, &pipeline.pipeline).unwrap();
    assert_eq!(
        output
            .rows
            .iter()
            .map(|r| r["value"].as_str())
            .collect::<Vec<_>>(),
        ["-1/4", "1/3"]
    );
    assert_eq!(output.row_citations[0][0].document_id, "doc-3");
    assert_eq!(output.row_citations[1][0].document_id, "doc-2");
}

#[test]
fn exact_sums_keep_tiny_terms_and_source_columns_keep_their_provenance() {
    use crate::contracts::ProvenanceClass;
    let tiny = "0.0000000000000000000000000001";
    let mut output = data(&["1000000000", tiny]);
    group(
        &mut output,
        &[],
        &[Aggregate {
            field: "value".into(),
            op: AggregateOp::Sum,
            as_field: "total".into(),
        }],
    )
    .unwrap();
    assert_eq!(
        output.rows[0]["total"],
        "1000000000.0000000000000000000000000001"
    );
    let maximum = rust_decimal::Decimal::MAX.to_string();
    let mut output = data(&[&maximum, &maximum]);
    group(
        &mut output,
        &[],
        &[Aggregate {
            field: "value".into(),
            op: AggregateOp::Sum,
            as_field: "total".into(),
        }],
    )
    .unwrap();
    assert_eq!(output.rows[0]["total"], "158456325028528675187087900670");
    let mut output = data(&["1.00", "2.00", "3.00"]);
    derive(
        &mut output,
        "value",
        DerivedOp::PercentOfTotal,
        "custom_ratio",
    )
    .unwrap();
    assert_eq!(output.rows[0]["value"], "1.00");
    assert_eq!(
        output.cell_provenance(&output.rows[0], "value"),
        ProvenanceClass::Sourced
    );
    assert_eq!(
        output.cell_provenance(&output.rows[0], "custom_ratio"),
        ProvenanceClass::Derived
    );
    bucket(&mut output, "date", DateUnit::Month, "month").unwrap();
    assert_eq!(
        output.cell_provenance(&output.rows[0], "value"),
        ProvenanceClass::Sourced
    );
    assert_eq!(
        output.cell_provenance(&output.rows[0], "month"),
        ProvenanceClass::Derived
    );
}

#[test]
fn invalid_source_literals_and_failed_later_stages_never_publish_partial_results() {
    for value in [
        "1,00",
        "1_000",
        "1e3",
        "1/3",
        "1.00000000000000000000000000001",
    ] {
        let mut output = data(&[value]);
        assert!(
            derive(&mut output, "value", DerivedOp::PercentOfTotal, "share").is_err(),
            "{value}"
        );
    }
    let mut output = data(&["1", "2", "3"]);
    let original = output.clone();
    let pipeline = terminal::parse(
        "ACME FA | derive value percent_of_total as share | group region sum date as total",
    )
    .unwrap();
    assert!(terminal::apply_pipeline(&mut output, &pipeline.pipeline).is_err());
    assert_eq!(output, original);
    let mut output = data(&["-10", "-5", "-10"]);
    derive(&mut output, "value", DerivedOp::PercentChange, "change").unwrap();
    assert_eq!(
        output
            .rows
            .iter()
            .map(|r| r["change"].as_str())
            .collect::<Vec<_>>(),
        ["", "-50", "100"]
    );
}

#[test]
fn change_tracks_both_rows_and_dates_are_utc() {
    let mut output = data(&["10", "20", "0", "5", "", "10"]);
    derive(&mut output, "value", DerivedOp::PercentChange, "change").unwrap();
    assert_eq!(
        output
            .rows
            .iter()
            .map(|r| r["change"].as_str())
            .collect::<Vec<_>>(),
        ["", "100", "-100", "", "", ""]
    );
    assert_eq!(output.row_citations[1].len(), 2);
    for (unit, expected) in [
        (DateUnit::Day, "2026-01-14"),
        (DateUnit::Week, "2026-01-12"),
        (DateUnit::Month, "2026-01-01"),
        (DateUnit::Quarter, "2026-01-01"),
        (DateUnit::Year, "2026-01-01"),
    ] {
        let mut output = data(&["10"]);
        bucket(&mut output, "date", unit, "period").unwrap();
        assert_eq!(output.rows[0]["period"], expected);
        assert_eq!(output.row_citations[0][0].document_id, "doc-0");
    }
}

#[test]
fn closed_operators_and_metadata_reject_invalid_stages() {
    for command in [
        "group region sum value*2 as total",
        "group region eval value as total",
        "derive value percent_change+1 as change",
        "derive value percent_change as __proto__",
        "bucket date format as period",
        "bucket date month as date+1",
    ] {
        assert!(
            terminal::parse(&format!("ACME FA | {command}")).is_err(),
            "{command}"
        );
    }
    for pipeline in [
        "select region | derive value percent_change as change",
        "group region sum missing as total",
        "derive value percent_change as region",
        "bucket value month as period",
    ] {
        let parsed = terminal::parse(&format!("ACME FA | {pipeline}")).unwrap();
        assert!(
            terminal::apply_pipeline(&mut data(&["1"]), &parsed.pipeline).is_err(),
            "{pipeline}"
        );
    }
}
