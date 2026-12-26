#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Challenge {
    UnexpectedHtml,
    BotChallenge,
    RequestRejected,
}

pub fn detect(content_type: &str, body: &[u8], file_expected: bool) -> Option<Challenge> {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    if text.contains("request rejected") {
        return Some(Challenge::RequestRejected);
    }
    if ["tspd", "bobcmn", "please enable scripts"]
        .iter()
        .any(|marker| text.contains(marker))
    {
        return Some(Challenge::BotChallenge);
    }
    if file_expected
        && (content_type.to_ascii_lowercase().contains("text/html")
            || text.trim_start().starts_with("<!doctype html")
            || text.trim_start().starts_with("<html"))
    {
        return Some(Challenge::UnexpectedHtml);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_pages_are_never_treated_as_files() {
        assert_eq!(
            detect("text/html", b"<script src='TSPD'></script>", true),
            Some(Challenge::BotChallenge)
        );
        assert_eq!(
            detect("text/html", b"Request Rejected", true),
            Some(Challenge::RequestRejected)
        );
        assert_eq!(detect("application/xml", b"<Data/>", true), None);
    }
}
