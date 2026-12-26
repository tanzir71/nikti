use super::*;
use crate::sources::{connector, connector::Connector, connectors::ecb_fx::EcbFx};
use std::collections::BTreeMap;

fn rates() -> Vec<FactClaim> {
    let url = "https://data-api.ecb.europa.eu/service/data/EXR/D.GBP+USD.EUR.SP00.A?startPeriod=2026-04-01&endPeriod=2026-04-08&format=csvdata";
    let raw = connector::fixture(include_bytes!("../../fixtures/public/ecb-history.csv"), url);
    EcbFx.normalise(&raw, raw.fetched_at).unwrap()
}
fn claim(currency: &str, value: &str, source: &str) -> FactClaim {
    let raw = connector::fixture(
        b"synthetic reporting-period amounts",
        "https://example.test/period-amounts",
    );
    connector::claim(
        source,
        "entity".into(),
        "income_statement.revenue",
        "2026-04-01/2026-04-08".into(),
        value.into(),
        currency.into(),
        Some(currency.into()),
        source.into(),
        raw.fetched_at,
        raw.fetched_at,
        &raw,
        BTreeMap::new(),
    )
}

#[test]
fn flow_average_uses_every_published_quote_and_all_original_citations() {
    let rates = rates();
    let left = claim("USD", "4.6393", "local_pdf");
    let right = claim("GBP", "3.48517", "sec_edgar");
    let projected = project(&left, &right, &rates).unwrap();
    assert_eq!(projected.verdict, Verdict::Confirmed);
    assert_eq!(projected.left_eur, "4");
    assert_eq!(projected.right_eur, "4");
    assert_eq!(projected.delta, "0");
    assert_eq!(projected.citations.len(), 10);
    assert!(projected.methodology.contains("1.159825 USD/EUR"));
    assert!(projected.methodology.contains("0.8712925 GBP/EUR"));
    assert!(
        projected
            .methodology
            .contains("all 4 TARGET publication-day quotes")
    );
    let different = claim("GBP", "3.4860412925", "sec_edgar");
    let projected = project(&left, &different, &rates).unwrap();
    assert_eq!(projected.verdict, Verdict::Contradicted);
    assert_eq!(projected.delta, "-0.001");
    assert_eq!(projected.right_eur, "4.001");
    assert_eq!(right.value, "3.48517");
    let euro = claim("EUR", "4", "sec_edgar");
    let projected = project(&left, &euro, &rates).unwrap();
    assert_eq!(projected.verdict, Verdict::Confirmed);
    assert_eq!(projected.citations.len(), 6);
}

#[test]
fn missing_conflicting_or_wrongly_dimensioned_rates_never_form_an_average() {
    let mut rates = rates();
    let left = claim("USD", "4.6393", "local_pdf");
    let right = claim("GBP", "3.48517", "sec_edgar");
    let first = rates.remove(0);
    assert!(
        project(&left, &right, &rates)
            .unwrap_err()
            .contains("2026-04-01")
    );
    rates.push(first.clone());
    let mut conflicting = first;
    conflicting.value = "0.9".into();
    rates.push(conflicting);
    assert!(
        project(&left, &right, &rates)
            .unwrap_err()
            .contains("Conflicting")
    );
    rates.pop();
    for r in &mut rates {
        if r.currency == "GBP" {
            r.scale = Some(6);
        }
    }
    assert!(
        project(&left, &right, &rates)
            .unwrap_err()
            .contains("No cached ECB")
    );
    let riyal = claim("SAR", "4", "sec_edgar");
    assert!(
        project(&left, &riyal, &rates)
            .unwrap_err()
            .contains("SAR/EUR")
    );
}

#[test]
fn closing_stocks_use_the_last_publication_day_without_relabeling_the_report_date() {
    let mut left = claim("USD", "115.25", "local_pdf");
    let mut right = claim("GBP", "87.253", "sec_edgar");
    for c in [&mut left, &mut right] {
        c.model_id = "balance_sheet.total_assets".into();
        c.period = "2026-04-06".into();
    }
    let projected = project(&left, &right, &rates()).unwrap();
    assert_eq!(projected.verdict, Verdict::Confirmed);
    assert_eq!(projected.left_eur, "100");
    assert_eq!(projected.citations.len(), 4);
    assert!(
        projected
            .methodology
            .contains("reporting date 2026-04-06; publication date 2026-04-02")
    );
    left.period = "FY2026".into();
    assert!(project(&left, &right, &rates()).is_err());
    left.extra.insert("end".into(), "2026-04-06".into());
    assert!(project(&left, &right, &rates()).is_ok());
}

#[test]
fn explicit_duration_metadata_can_bridge_labels_but_conflicts_and_scale_changes_are_rejected() {
    let mut left = claim("USD", "4.6393", "local_pdf");
    let right = claim("GBP", "3.48517", "sec_edgar");
    left.period = "stub period".into();
    assert!(
        project(&left, &right, &rates())
            .unwrap_err()
            .contains("period-average")
    );
    left.extra.extend([
        ("start".into(), "2026-04-01".into()),
        ("end".into(), "2026-04-08".into()),
    ]);
    assert_eq!(
        project(&left, &right, &rates()).unwrap().verdict,
        Verdict::Confirmed
    );
    left.period = "2026-04-01/2026-04-09".into();
    assert!(
        project(&left, &right, &rates())
            .unwrap_err()
            .contains("conflicts")
    );
    left.period = right.period.clone();
    left.scale = Some(6);
    left.value = "0.0000046393".into();
    assert_eq!(
        project(&left, &right, &rates()).unwrap().verdict,
        Verdict::Confirmed
    );
    left.scale = None;
    assert!(
        project(&left, &right, &rates())
            .unwrap_err()
            .contains("scales")
    );
}
