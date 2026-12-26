pub fn normalize(value: &str) -> String {
    crate::runtime::router::normalize(value)
        .replace(|character: char| !character.is_alphanumeric(), " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn contains_phrase(haystack: &str, needle: &str) -> bool {
    let haystack = format!(" {} ", normalize(haystack));
    let needle = normalize(needle);
    !needle.is_empty() && haystack.contains(&format!(" {needle} "))
}

pub fn is_arabic(value: &str) -> bool {
    value
        .chars()
        .any(|character| matches!(character, '\u{0600}'..='\u{06ff}'))
}
