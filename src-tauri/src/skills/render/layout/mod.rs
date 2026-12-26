pub mod chart_scene;
mod chrome;
pub mod doc;
mod flow;
pub mod font;
mod items;
mod linebreak;
mod paginate;
pub mod paint;
mod passes;
mod table;

pub use paginate::{FragmentKind, PlacedFragment, PlacedPage};

use crate::contracts::SkillDataset;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Fixed(i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum TextAlign {
    Start,
    Center,
    End,
}

impl Fixed {
    pub const SCALE: i32 = 65_536;
    pub const ZERO: Self = Self(0);

    pub const fn from_mm(value: i32) -> Self {
        Self(value.saturating_mul(Self::SCALE))
    }

    pub fn from_mm_f32(value: f32) -> Self {
        Self((value * Self::SCALE as f32).round() as i32)
    }

    pub fn as_mm_f32(self) -> f32 {
        self.0 as f32 / Self::SCALE as f32
    }

    pub fn from_ratio(numerator: i64, denominator: i64) -> Self {
        debug_assert_ne!(denominator, 0);
        let adjustment = denominator.abs() / 2;
        let rounded = if numerator >= 0 {
            (numerator + adjustment) / denominator
        } else {
            (numerator - adjustment) / denominator
        };
        Self(rounded.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }

    pub fn abs(self) -> Self {
        Self(self.0.saturating_abs())
    }

    pub const fn raw(self) -> i32 {
        self.0
    }

    pub const fn from_raw(value: i32) -> Self {
        Self(value)
    }

    pub fn half(self) -> Self {
        Self(self.0 / 2)
    }

    pub fn third(self) -> Self {
        Self(self.0 / 3)
    }
}

impl std::ops::Add for Fixed {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl std::ops::AddAssign for Fixed {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl std::ops::Sub for Fixed {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_sub(rhs.0))
    }
}

pub fn layout(title: &str, dataset: &SkillDataset) -> Result<Vec<PlacedPage>, String> {
    let mut fonts = font::FontEngine::bundled()?;
    Ok(layout_with_fonts(title, dataset, &mut fonts))
}

pub fn layout_with_fonts(
    title: &str,
    dataset: &SkillDataset,
    fonts: &mut font::FontEngine,
) -> Vec<PlacedPage> {
    let document = doc::Document::from_dataset(title, dataset);
    passes::resolve(&document, dataset, fonts)
}

pub fn layout_document_with_fonts(
    document: &doc::Document,
    dataset: &SkillDataset,
    fonts: &mut font::FontEngine,
) -> Vec<PlacedPage> {
    passes::resolve(document, dataset, fonts)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde::{Deserialize, Serialize};
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::contracts::{CellValue, DatasetColumn, SkillDataset};

    fn long_dataset() -> SkillDataset {
        SkillDataset {
            columns: vec![
                DatasetColumn {
                    id: "metric".into(),
                    label: "Metric".into(),
                    unit: None,
                },
                DatasetColumn {
                    id: "value".into(),
                    label: "Exact value".into(),
                    unit: None,
                },
            ],
            rows: (0..90)
                .map(|index| {
                    vec![
                        CellValue::Text {
                            value: format!("metric {index}"),
                        },
                        CellValue::Exact {
                            value: format!("1234567890.{index:02}"),
                            card_id: None,
                        },
                    ]
                })
                .collect(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "Deterministic fixture".into(),
        }
    }

    #[test]
    fn placement_is_deterministic_bounded_and_repeats_table_headers() {
        let first = layout("Fixture", &long_dataset()).unwrap();
        let second = layout("Fixture", &long_dataset()).unwrap();
        assert_eq!(first, second);
        assert!(first.len() > 1);
        for page in &first {
            let mut previous_bottom = Fixed::from_mm(290);
            for fragment in &page.fragments {
                assert!(fragment.y <= previous_bottom);
                if fragment.kind == FragmentKind::Footer {
                    assert!(fragment.y >= Fixed::from_mm(8));
                } else {
                    assert!(fragment.y >= Fixed::from_mm(14));
                }
                previous_bottom = fragment.y;
            }
        }
        for page in &first {
            if page
                .fragments
                .iter()
                .any(|fragment| fragment.kind == FragmentKind::TableRow)
            {
                assert!(page.fragments.iter().any(|fragment| {
                    fragment.kind == FragmentKind::TableHeader && fragment.text.contains("Metric")
                }));
            }
        }
        assert!(
            first[0]
                .fragments
                .iter()
                .any(|fragment| fragment.text == "Resolved data")
        );
        assert!(
            first[0]
                .fragments
                .iter()
                .any(|fragment| fragment.kind == FragmentKind::TableRow)
        );
        assert!(
            !first
                .iter()
                .flat_map(|page| &page.fragments)
                .any(|fragment| fragment.text == "Contents")
        );
    }

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct GoldenSnapshot {
        name: String,
        pages: usize,
        fragments: usize,
        sha256: String,
    }

    #[test]
    fn ten_golden_documents_match_their_fragment_tree_snapshots() {
        let actual = (0..10)
            .map(|scenario| {
                let dataset = golden_dataset(scenario);
                let pages = layout(&format!("Golden {scenario}"), &dataset).unwrap();
                let json = serde_json::to_vec(&pages).unwrap();
                // Save the exact input to each digest for layout review before updating snapshots.
                let review =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/layout-review");
                std::fs::create_dir_all(&review).unwrap();
                std::fs::write(review.join(format!("scenario-{scenario}.json")), &json).unwrap();
                GoldenSnapshot {
                    name: format!("scenario-{scenario}"),
                    pages: pages.len(),
                    fragments: pages.iter().map(|page| page.fragments.len()).sum(),
                    sha256: hex::encode(Sha256::digest(json)),
                }
            })
            .collect::<Vec<_>>();
        let expected: Vec<GoldenSnapshot> =
            serde_json::from_str(include_str!("goldens/fragment_trees.json")).unwrap();
        assert_eq!(
            actual, expected,
            "replace the golden JSON only after visually reviewing the placed fragment tree"
        );
    }

    #[test]
    fn fragment_properties_hold_for_a_hundred_page_financial_table() {
        let mut dataset = long_dataset();
        dataset.rows = (0..5_000)
            .map(|index| {
                vec![
                    CellValue::Text {
                        value: format!("metric {index}"),
                    },
                    CellValue::Exact {
                        value: format!("1234567890.{index:04}"),
                        card_id: None,
                    },
                ]
            })
            .collect();
        let started = std::time::Instant::now();
        let pages = layout("Property fixture", &dataset).unwrap();
        assert!(pages.len() >= 100);
        if started.elapsed() >= std::time::Duration::from_secs(2) {
            eprintln!(
                "layout performance warning: 100-page fixture took {:?}",
                started.elapsed()
            );
        }
        for page in &pages {
            for fragment in &page.fragments {
                assert!(fragment.x >= Fixed::from_mm(0));
                assert!(fragment.x + fragment.width <= Fixed::from_mm(210));
                assert!(fragment.y >= Fixed::from_mm(0));
                assert!(fragment.y + fragment.height <= Fixed::from_mm(297));
            }
            let table_rows = page
                .fragments
                .iter()
                .filter(|fragment| fragment.kind == FragmentKind::TableRow)
                .count();
            if table_rows > 0 {
                assert!(
                    page.fragments
                        .iter()
                        .any(|fragment| fragment.kind == FragmentKind::TableHeader)
                );
                let later_table_page_exists =
                    pages.iter().skip(page.number as usize).any(|later| {
                        later
                            .fragments
                            .iter()
                            .any(|fragment| fragment.kind == FragmentKind::TableRow)
                    });
                assert!(table_rows >= 2 || !later_table_page_exists);
            }
            for (index, left) in page.fragments.iter().enumerate() {
                if matches!(left.kind, FragmentKind::Header | FragmentKind::Footer) {
                    continue;
                }
                for right in page.fragments.iter().skip(index + 1) {
                    if matches!(right.kind, FragmentKind::Header | FragmentKind::Footer) {
                        continue;
                    }
                    let same_row = left.y == right.y
                        && matches!(
                            left.kind,
                            FragmentKind::TableHeader
                                | FragmentKind::TableRow
                                | FragmentKind::TableFooter
                        );
                    let overlap = left.x < right.x + right.width
                        && right.x < left.x + left.width
                        && left.y < right.y + right.height
                        && right.y < left.y + left.height;
                    assert!(
                        !overlap || same_row,
                        "fragments overlap on page {}: {:?} and {:?}",
                        page.number,
                        left,
                        right
                    );
                }
            }
        }
    }

    fn golden_dataset(scenario: usize) -> SkillDataset {
        let columns = match scenario {
            6 => vec!["Entity", "Metric", "Period", "Exact value"],
            _ => vec!["Metric", "Exact value"],
        };
        let count = [0, 1, 12, 45, 90, 4, 28, 70, 3, 120][scenario];
        let rows = (0..count)
            .map(|index| {
                columns
                    .iter()
                    .enumerate()
                    .map(|(column, _)| {
                        if scenario == 5 && index == 2 && column + 1 == columns.len() {
                            CellValue::Missing {
                                reason: "Source filing unavailable".into(),
                            }
                        } else if column + 1 == columns.len() {
                            CellValue::Exact {
                                value: format!("{},{}.{}", scenario + 1, index, column),
                                card_id: None,
                            }
                        } else {
                            let prefix = if scenario == 4 {
                                "البند"
                            } else {
                                "metric"
                            };
                            CellValue::Text {
                                value: format!("{prefix} {index} column {column}"),
                            }
                        }
                    })
                    .collect()
            })
            .collect();
        SkillDataset {
            columns: columns
                .into_iter()
                .enumerate()
                .map(|(index, label)| DatasetColumn {
                    id: format!("c{index}"),
                    label: label.into(),
                    unit: None,
                })
                .collect(),
            rows,
            provenance: Vec::new(),
            gaps: if scenario == 9 {
                vec![crate::contracts::DataGap {
                    key: "unavailable-peer".into(),
                    reason: "No verified filing".into(),
                }]
            } else {
                Vec::new()
            },
            charts: Vec::new(),
            computed_at: chrono::DateTime::<Utc>::UNIX_EPOCH,
            methodology: if scenario == 3 {
                "A long deterministic methodology paragraph exercises total-fit line breaking, hyphenation opportunities, widow penalties, and repeatable pagination without permitting model-authored figures.".repeat(6)
            } else {
                format!("Deterministic golden layout scenario {scenario}")
            },
        }
    }
}
