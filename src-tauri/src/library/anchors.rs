use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub kind: String,
    pub label: String,
    pub ordinal: u32,
    pub page: u32,
}

pub fn detect(text: &str, page: u32) -> Option<Anchor> {
    static EN_ARTICLE: OnceLock<Regex> = OnceLock::new();
    static EN_ARTICLE_ANY: OnceLock<Regex> = OnceLock::new();
    static EN_CHAPTER: OnceLock<Regex> = OnceLock::new();
    static AR_ARTICLE: OnceLock<Regex> = OnceLock::new();
    static AR_ARTICLE_ANY: OnceLock<Regex> = OnceLock::new();
    static AR_CHAPTER: OnceLock<Regex> = OnceLock::new();
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    if let Some(captures) = EN_ARTICLE
        .get_or_init(|| Regex::new(r"(?i)^Article\s+\(?(\d{1,3})\)?").unwrap())
        .captures(line)
    {
        let ordinal = captures.get(1)?.as_str().parse().ok()?;
        return Some(Anchor {
            kind: "article".into(),
            label: format!("Article {ordinal}"),
            ordinal,
            page,
        });
    }
    if let Some(captures) = EN_CHAPTER
        .get_or_init(|| Regex::new(r"(?i)^Chapter\s+\(?(\d{1,3})\)?").unwrap())
        .captures(line)
    {
        let ordinal = captures.get(1)?.as_str().parse().ok()?;
        return Some(Anchor {
            kind: "chapter".into(),
            label: format!("Chapter {ordinal}"),
            ordinal,
            page,
        });
    }
    if let Some(captures) = AR_ARTICLE
        .get_or_init(|| Regex::new(r"^المادة\s+(.+?)(?:\s*[:：]|$)").unwrap())
        .captures(line)
    {
        let words = captures.get(1)?.as_str().trim();
        let ordinal = arabic_ordinal_number(words)?;
        return Some(Anchor {
            kind: "article".into(),
            label: format!("المادة {words}"),
            ordinal,
            page,
        });
    }
    if let Some(captures) = AR_CHAPTER
        .get_or_init(|| Regex::new(r"^الفصل\s+(.+?)(?:\s*[:：]|$)").unwrap())
        .captures(line)
    {
        let words = captures.get(1)?.as_str().trim();
        let ordinal = arabic_ordinal_number(words)?;
        return Some(Anchor {
            kind: "chapter".into(),
            label: format!("الفصل {words}"),
            ordinal,
            page,
        });
    }
    // PDF.js page extraction can flatten line breaks. Recover the first
    // explicit numbered heading without treating ordinary prose as an anchor.
    if let Some(captures) = EN_ARTICLE_ANY
        .get_or_init(|| Regex::new(r"(?i)(?:^|\s)Article\s+\(?(\d{1,3})\)?").unwrap())
        .captures(text)
    {
        let ordinal = captures.get(1)?.as_str().parse().ok()?;
        return Some(Anchor {
            kind: "article".into(),
            label: format!("Article {ordinal}"),
            ordinal,
            page,
        });
    }
    if let Some(captures) = AR_ARTICLE_ANY
        .get_or_init(|| Regex::new(r"(?:^|\s)المادة\s+(.+?)\s*[:：]").unwrap())
        .captures(text)
    {
        let words = captures.get(1)?.as_str().trim();
        let ordinal = arabic_ordinal_number(words)?;
        return Some(Anchor {
            kind: "article".into(),
            label: format!("المادة {words}"),
            ordinal,
            page,
        });
    }
    None
}

/// Parses the compositional Arabic ordinal wording used in Saudi laws. The
/// vocabulary covers units, teens, tens and hundreds, yielding 1..=400.
pub fn arabic_ordinal_number(words: &str) -> Option<u32> {
    let normalized =
        crate::concepts::lexicon::normalize(words).replace(['(', ')', ':', '،', '-'], " ");
    if let Ok(number) = normalized.trim().parse::<u32>() {
        return (1..=400).contains(&number).then_some(number);
    }
    let mut total = 0u32;
    for raw in normalized.split_whitespace() {
        if raw == "بعد" || raw == "من" || raw == "و" {
            continue;
        }
        let mut token = raw.trim();
        if token.starts_with('و') && token.chars().count() > 1 {
            token = &token['و'.len_utf8()..];
        }
        total += match token {
            "الاولى" | "الاول" | "الحادي" | "الحادية" | "الحاديه" => {
                1
            }
            "الثاني" | "الثانية" | "الثانيه" => 2,
            "الثالث" | "الثالثة" | "الثالثه" => 3,
            "الرابع" | "الرابعة" | "الرابعه" => 4,
            "الخامس" | "الخامسة" | "الخامسه" => 5,
            "السادس" | "السادسة" | "السادسه" => 6,
            "السابع" | "السابعة" | "السابعه" => 7,
            "الثامن" | "الثامنة" | "الثامنه" => 8,
            "التاسع" | "التاسعة" | "التاسعه" => 9,
            "العاشر" | "العاشرة" | "العاشره" | "عشر" | "عشرة" | "عشره" => {
                10
            }
            "العشرون" | "العشرين" => 20,
            "الثلاثون" | "الثلاثين" => 30,
            "الاربعون" | "الاربعين" => 40,
            "الخمسون" | "الخمسين" => 50,
            "الستون" | "الستين" => 60,
            "السبعون" | "السبعين" => 70,
            "الثمانون" | "الثمانين" => 80,
            "التسعون" | "التسعين" => 90,
            "المائة" | "المائه" | "المئة" | "المئه" | "مائة" | "مائه" | "مئة" | "مئه" => {
                100
            }
            "المائتان" | "المئتان" | "مائتان" | "مئتان" => 200,
            "الثلاثمائة"
            | "الثلاثمائه"
            | "الثلاثمئة"
            | "الثلاثمئه"
            | "ثلاثمائة"
            | "ثلاثمائه"
            | "ثلاثمئة"
            | "ثلاثمئه" => 300,
            "الاربعمائة"
            | "الاربعمائه"
            | "الاربعمئة"
            | "الاربعمئه"
            | "اربعمائة"
            | "اربعمائه"
            | "اربعمئة"
            | "اربعمئه" => 400,
            _ => return None,
        };
    }
    (1..=400).contains(&total).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_english_and_arabic_article_anchors() {
        assert_eq!(
            detect("Article (71): Related parties", 34).unwrap().ordinal,
            71
        );
        let anchor = detect("المادة الحادية والسبعون: التعاملات", 34).unwrap();
        assert_eq!(
            (anchor.kind.as_str(), anchor.ordinal, anchor.page),
            ("article", 71, 34)
        );
        assert_eq!(arabic_ordinal_number("الثانية عشرة"), Some(12));
        assert_eq!(arabic_ordinal_number("الحادية عشرة بعد المائة"), Some(111));
        assert_eq!(arabic_ordinal_number("الأربعمائة"), Some(400));
        assert_eq!(
            detect(
                "Companies Law — English translation Article (71): Related parties",
                34
            )
            .unwrap()
            .ordinal,
            71
        );
        assert_eq!(
            detect("نظام الشركات ترجمة المادة الحادية والسبعون: التعاملات", 34)
                .unwrap()
                .ordinal,
            71
        );
    }
}
