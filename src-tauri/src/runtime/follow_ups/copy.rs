pub(super) fn bounded(value: &str, limit: usize) -> String {
    let value = value.trim();
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut bounded = value
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>();
    while bounded.ends_with(char::is_whitespace) {
        bounded.pop();
    }
    bounded.push('…');
    bounded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_is_trimmed_without_breaking_unicode() {
        let result = bounded(
            "  Explore شركة الإسمنت and every source available right now  ",
            24,
        );
        assert!(result.chars().count() <= 24);
        assert!(result.ends_with('…'));
    }
}
