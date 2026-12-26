use chrono::{DateTime, Utc};

use super::{
    Fixed, TextAlign,
    paginate::{FragmentKind, PlacedFragment, PlacedPage},
};

pub struct Chrome<'a> {
    pub title: &'a str,
    pub context: &'a str,
    pub generated_at: DateTime<Utc>,
    pub classification: &'a str,
    pub run_label: Option<&'a str>,
}

pub fn apply(pages: &mut [PlacedPage], chrome: &Chrome<'_>) {
    let total = pages.len();
    let mut current_section = chrome.title.to_owned();
    for page in pages {
        if let Some(heading) = page
            .fragments
            .iter()
            .find(|fragment| fragment.kind == FragmentKind::Heading && fragment.block_id != "cover")
        {
            current_section = heading.text.clone();
        }
        if page.number > 1 {
            page.fragments.insert(
                0,
                fragment(
                    page.number,
                    16,
                    288,
                    89,
                    FragmentKind::Header,
                    &current_section,
                    TextAlign::Start,
                ),
            );
            page.fragments.insert(
                1,
                fragment(
                    page.number,
                    105,
                    288,
                    89,
                    FragmentKind::Header,
                    chrome.context,
                    TextAlign::End,
                ),
            );
        }
        page.fragments.push(fragment(
            page.number,
            16,
            10,
            45,
            FragmentKind::Footer,
            chrome.classification,
            TextAlign::Start,
        ));
        page.fragments.push(fragment(
            page.number,
            88,
            10,
            34,
            FragmentKind::Footer,
            &format!("Page {} of {total}", page.number),
            TextAlign::Center,
        ));
        page.fragments.push(fragment(
            page.number,
            123,
            10,
            71,
            FragmentKind::Footer,
            &format!(
                concat!("Generated {} · ", crate::brand::product_name!(), " {}{}"),
                chrome.generated_at.format("%Y-%m-%d %H:%M UTC"),
                env!("CARGO_PKG_VERSION"),
                chrome
                    .run_label
                    .map(|run| format!(" · run {run}"))
                    .unwrap_or_default()
            ),
            TextAlign::End,
        ));
    }
}

fn fragment(
    page: u32,
    x_mm: i32,
    y_mm: i32,
    width_mm: i32,
    kind: FragmentKind,
    text: &str,
    align: TextAlign,
) -> PlacedFragment {
    PlacedFragment {
        block_id: format!("chrome-{kind:?}-{page}-{x_mm}"),
        page,
        x: Fixed::from_mm(x_mm),
        y: Fixed::from_mm(y_mm),
        width: Fixed::from_mm(width_mm),
        height: Fixed::from_mm(4),
        kind,
        text: text.to_owned(),
        size_tenths: 65,
        align,
        link: None,
        chart: None,
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn running_heads_are_suppressed_on_cover_and_footers_resolve_total_pages() {
        let mut pages = vec![
            PlacedPage {
                number: 1,
                fragments: Vec::new(),
            },
            PlacedPage {
                number: 2,
                fragments: Vec::new(),
            },
        ];
        apply(
            &mut pages,
            &Chrome {
                title: "Audit report",
                context: "Alpha · FY2024",
                generated_at: Utc.with_ymd_and_hms(2026, 8, 11, 12, 0, 0).unwrap(),
                classification: "INTERNAL",
                run_label: Some("8f3a2c"),
            },
        );
        assert!(
            !pages[0]
                .fragments
                .iter()
                .any(|fragment| fragment.kind == FragmentKind::Header)
        );
        assert!(
            pages[1]
                .fragments
                .iter()
                .any(|fragment| fragment.kind == FragmentKind::Header)
        );
        assert!(
            pages[1]
                .fragments
                .iter()
                .any(|fragment| fragment.text == "Page 2 of 2")
        );
        assert!(pages[0].fragments.iter().any(|fragment| {
            fragment.text
                == concat!(
                    "Generated 2026-08-11 12:00 UTC · ",
                    crate::brand::product_name!(),
                    " 0.1.0 · run 8f3a2c"
                )
        }));
    }
}
