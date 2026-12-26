//! Test only explicit limits. The caller must match the unit, scale, currency,
//! reporting basis and period before comparing values.
use rust_decimal::Decimal;

pub(crate) fn compare(
    value: Decimal,
    operator: &str,
    threshold: Decimal,
) -> Option<(bool, Decimal, String)> {
    let (within, headroom, expression) = match operator {
        "<" | "<=" => (
            value < threshold || (operator == "<=" && value == threshold),
            threshold.checked_sub(value)?,
            format!("{threshold}-{value}"),
        ),
        ">" | ">=" => (
            value > threshold || (operator == ">=" && value == threshold),
            value.checked_sub(threshold)?,
            format!("{value}-{threshold}"),
        ),
        "=" => (
            value == threshold,
            -value.checked_sub(threshold)?.abs(),
            format!("-abs({value}-{threshold})"),
        ),
        _ => return None,
    };
    Some((within, headroom, expression))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equality_obeys_the_selected_operator_even_when_headroom_is_zero() {
        let limit = Decimal::new(275, 2);
        for op in ["<=", ">=", "="] {
            assert!(compare(limit, op, limit).unwrap().0);
        }
        for op in ["<", ">"] {
            assert!(!compare(limit, op, limit).unwrap().0);
        }
        assert_eq!(
            compare(Decimal::new(280, 2), "<=", limit).unwrap().1,
            Decimal::new(-5, 2)
        );
        assert!(compare(Decimal::MAX, ">=", Decimal::MIN).is_none());
    }
}
