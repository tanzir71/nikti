use super::*;

#[test]
fn new_comparisons_never_round_or_guess_malformed_numeric_literals() {
    for invalid in [
        "1,00",
        "1_000",
        "1e3",
        "1.00000000000000000000000000001",
        "not numeric",
    ] {
        let compared = exact_numeric(invalid, invalid, Some("SAR"), Some("SAR"), Some(1), Some(1));
        assert_eq!(compared.verdict, Verdict::NotChecked, "{invalid}");
        assert!(compared.note.is_some());
        assert_eq!(
            numeric_within(invalid, "1", Decimal::ZERO).verdict,
            Verdict::NotChecked
        );
    }
    let equal = exact_numeric(
        "1,000.00",
        "1000",
        Some("SAR"),
        Some("SAR"),
        Some(1),
        Some(1),
    );
    assert_eq!(equal.verdict, Verdict::Confirmed);
    assert_eq!(
        equal.note.as_deref(),
        Some("numeric value agrees; source formatting differs")
    );
    let mismatch = exact_numeric("1000", "1000", Some("SAR"), Some("SAR"), Some(1), Some(6));
    assert_eq!(mismatch.verdict, Verdict::Contradicted);
    assert_eq!(
        mismatch.note.as_deref(),
        Some("unit or scale differs; values were not guessed or normalized")
    );
}

#[test]
fn bounded_deltas_preserve_opposite_extremes_and_explicit_tolerance() {
    let maximum = Decimal::MAX.to_string();
    let negative = format!("-{maximum}");
    let comparison = exact_numeric(
        &maximum,
        &negative,
        Some("SAR"),
        Some("SAR"),
        Some(1),
        Some(1),
    );
    assert_eq!(comparison.verdict, Verdict::Contradicted);
    assert_eq!(
        comparison.delta.as_deref(),
        Some("158456325028528675187087900670")
    );
    let tiny = "0.0000000000000000000000000001";
    let comparison = numeric_within("0", tiny, Decimal::ZERO);
    assert_eq!(comparison.verdict, Verdict::Contradicted);
    assert_eq!(comparison.delta, Some(format!("-{tiny}")));
    assert_eq!(
        numeric_within("0", tiny, tiny.parse().unwrap()).verdict,
        Verdict::Confirmed
    );
    assert_eq!(
        numeric_within("0", "0", Decimal::NEGATIVE_ONE).verdict,
        Verdict::NotChecked
    );
    let bounded = numeric_within(&maximum, tiny, Decimal::ZERO);
    assert_eq!(bounded.verdict, Verdict::NotChecked);
    assert!(bounded.note.unwrap().contains("bounds"));
}
