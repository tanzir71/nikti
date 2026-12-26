use regex::Regex;

pub fn normalize_digits(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '٠' => '0',
            '١' => '1',
            '٢' => '2',
            '٣' => '3',
            '٤' => '4',
            '٥' => '5',
            '٦' => '6',
            '٧' => '7',
            '٨' => '8',
            '٩' => '9',
            other => other,
        })
        .collect()
}

pub fn canonical(value: &str) -> Option<String> {
    let value = normalize_digits(value.trim());
    let already = Regex::new(r"^20\d{2}(?:-(?:H[12]|Q[1-4]|(?:0[1-9]|1[0-2])|W\d{2}|(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01])))?$").ok()?;
    if already.is_match(&value) {
        return Some(value);
    }
    if value.len() == 6 && value.chars().all(|character| character.is_ascii_digit()) {
        let month = &value[4..];
        if ("01"..="12").contains(&month) {
            return Some(format!("{}-{month}", &value[..4]));
        }
    }
    if value.len() == 5 && value.chars().all(|character| character.is_ascii_digit()) {
        let quarter = &value[4..];
        if ("1"..="4").contains(&quarter) {
            return Some(format!("{}-Q{quarter}", &value[..4]));
        }
    }
    let lower = value.to_lowercase();
    let year = Regex::new(r"(20\d{2})")
        .ok()?
        .captures(&lower)
        .and_then(|captures| captures.get(1))?
        .as_str();
    let quarter_words = [
        ("first quarter", "Q1"),
        ("second quarter", "Q2"),
        ("third quarter", "Q3"),
        ("fourth quarter", "Q4"),
        ("الربع الاول", "Q1"),
        ("الربع الأول", "Q1"),
        ("الربع الثاني", "Q2"),
        ("الربع الثالث", "Q3"),
        ("الربع الرابع", "Q4"),
    ];
    for (needle, suffix) in quarter_words {
        if lower.contains(needle) {
            return Some(format!("{year}-{suffix}"));
        }
    }
    let half_words = [
        ("first half", "H1"),
        ("second half", "H2"),
        ("النصف الاول", "H1"),
        ("النصف الأول", "H1"),
        ("النصف الثاني", "H2"),
    ];
    for (needle, suffix) in half_words {
        if lower.contains(needle) {
            return Some(format!("{year}-{suffix}"));
        }
    }
    None
}

pub fn ordinal(period: &str) -> Option<i64> {
    let period = canonical(period)?;
    let year = period.get(..4)?.parse::<i64>().ok()?;
    match period.get(4..) {
        Some("") => Some(year * 10_000),
        Some(suffix) if suffix.starts_with("-H") => suffix
            .get(2..)?
            .parse::<i64>()
            .ok()
            .map(|half| year * 10_000 + half * 5_000),
        Some(suffix) if suffix.starts_with("-Q") => suffix
            .get(2..)?
            .parse::<i64>()
            .ok()
            .map(|quarter| year * 10_000 + quarter * 2_500),
        Some(suffix) if suffix.len() == 3 => suffix
            .get(1..)?
            .parse::<i64>()
            .ok()
            .map(|month| year * 10_000 + month * 800),
        Some(suffix) if suffix.len() == 6 => {
            let month = suffix.get(1..3)?.parse::<i64>().ok()?;
            let day = suffix.get(4..6)?.parse::<i64>().ok()?;
            Some(year * 10_000 + month * 800 + day)
        }
        _ => None,
    }
}

pub fn year_earlier(period: &str) -> Option<String> {
    let canonical = canonical(period)?;
    let year = canonical.get(..4)?.parse::<i32>().ok()?;
    Some(format!("{}{}", year - 1, canonical.get(4..).unwrap_or("")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalises_source_periods() {
        assert_eq!(canonical("202608").as_deref(), Some("2026-08"));
        assert_eq!(canonical("20262").as_deref(), Some("2026-Q2"));
        assert_eq!(canonical("Third quarter 2015").as_deref(), Some("2015-Q3"));
        assert_eq!(
            canonical("الربع الثالث عام ٢٠١٥م").as_deref(),
            Some("2015-Q3")
        );
        assert_eq!(canonical("First half 2013").as_deref(), Some("2013-H1"));
    }
}
