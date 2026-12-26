use super::{
    Fixed,
    items::{INFINITY, Item, line_text},
};

const LINE_PENALTY: i64 = 10;
const FLAGGED_DEMERIT: i64 = 3_000;
const FITNESS_DEMERIT: i64 = 3_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenParagraph {
    pub lines: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct Breakpoint {
    line_end: usize,
    next_start: usize,
    penalty: i32,
    flagged: bool,
    forced: bool,
}

#[derive(Debug, Clone)]
struct Node {
    breakpoint: usize,
    fitness: u8,
    total_demerits: i64,
    previous: Option<usize>,
    flagged: bool,
}

pub fn total_fit(items: &[Item], line_width: Fixed) -> BrokenParagraph {
    for tolerance in [1_000_i64, 5_000, 10_000] {
        if let Some(lines) = solve(items, line_width, tolerance) {
            return BrokenParagraph {
                lines,
                warnings: if tolerance == 1_000 {
                    Vec::new()
                } else {
                    vec![format!(
                        "paragraph required relaxed line-breaking tolerance {tolerance}"
                    )]
                },
            };
        }
    }
    BrokenParagraph {
        lines: greedy(items, line_width),
        warnings: vec!["paragraph used greedy overflow fallback".into()],
    }
}

fn solve(items: &[Item], line_width: Fixed, tolerance: i64) -> Option<Vec<String>> {
    let breaks = breakpoints(items);
    let mut nodes = vec![Node {
        breakpoint: 0,
        fitness: 1,
        total_demerits: 0,
        previous: None,
        flagged: false,
    }];
    let mut states = vec![vec![0_usize]];

    for candidate_index in 1..breaks.len() {
        let candidate = breaks[candidate_index];
        let mut best = [None::<(i64, usize, bool)>; 4];
        for prior_indices in &states[..candidate_index] {
            for &node_index in prior_indices {
                let prior = &nodes[node_index];
                let start = breaks[prior.breakpoint].next_start;
                if start > candidate.line_end {
                    continue;
                }
                if breaks[prior.breakpoint + 1..candidate_index]
                    .iter()
                    .any(|breakpoint| breakpoint.forced)
                {
                    continue;
                }
                let (natural, stretch, shrink) = dimensions(&items[start..candidate.line_end]);
                let ragged_line = candidate.forced;
                let Some(ratio) =
                    adjustment_ratio(line_width, natural, stretch, shrink, ragged_line)
                else {
                    continue;
                };
                if ratio < -1_000 || ratio > tolerance {
                    continue;
                }
                let fitness = fitness_class(ratio);
                let badness = 100_i64.saturating_mul(ratio.abs().saturating_pow(3)) / 1_000_000_000;
                let mut demerits = (LINE_PENALTY + badness).saturating_pow(2);
                if candidate.penalty >= 0 {
                    demerits = demerits.saturating_add(i64::from(candidate.penalty).pow(2));
                } else if candidate.penalty > -INFINITY {
                    demerits = demerits.saturating_sub(i64::from(candidate.penalty).pow(2));
                }
                if prior.flagged && candidate.flagged {
                    demerits = demerits.saturating_add(FLAGGED_DEMERIT);
                }
                if prior.fitness.abs_diff(fitness) > 1 {
                    demerits = demerits.saturating_add(FITNESS_DEMERIT);
                }
                let total = prior.total_demerits.saturating_add(demerits);
                if best[usize::from(fitness)].is_none_or(|entry| total < entry.0) {
                    best[usize::from(fitness)] = Some((total, node_index, candidate.flagged));
                }
            }
        }

        let mut candidate_states = Vec::new();
        for (fitness, entry) in best.into_iter().enumerate() {
            if let Some((total_demerits, previous, flagged)) = entry {
                nodes.push(Node {
                    breakpoint: candidate_index,
                    fitness: fitness as u8,
                    total_demerits,
                    previous: Some(previous),
                    flagged,
                });
                candidate_states.push(nodes.len() - 1);
            }
        }
        states.push(candidate_states);
    }

    let final_node = states
        .last()?
        .iter()
        .copied()
        .min_by_key(|index| nodes[*index].total_demerits)?;
    let mut chain = Vec::new();
    let mut cursor = final_node;
    while let Some(previous) = nodes[cursor].previous {
        chain.push(nodes[cursor].breakpoint);
        cursor = previous;
    }
    chain.reverse();
    let mut lines = Vec::new();
    let mut previous_break = 0;
    for breakpoint_index in chain {
        let start = breaks[previous_break].next_start;
        let end = breaks[breakpoint_index].line_end;
        lines.push(line_text(&items[start..end]));
        previous_break = breakpoint_index;
    }
    (!lines.is_empty()).then_some(lines)
}

fn breakpoints(items: &[Item]) -> Vec<Breakpoint> {
    let mut breaks = vec![Breakpoint {
        line_end: 0,
        next_start: 0,
        penalty: 0,
        flagged: false,
        forced: false,
    }];
    for (index, item) in items.iter().enumerate() {
        match item {
            Item::Glue { .. } => breaks.push(Breakpoint {
                line_end: index,
                next_start: index + 1,
                penalty: 0,
                flagged: false,
                forced: false,
            }),
            Item::Penalty { cost, flagged, .. } if *cost < INFINITY => breaks.push(Breakpoint {
                line_end: index + 1,
                next_start: index + 1,
                penalty: *cost,
                flagged: *flagged,
                forced: *cost <= -INFINITY,
            }),
            Item::Box { .. } | Item::Penalty { .. } => {}
        }
    }
    breaks
}

fn dimensions(items: &[Item]) -> (Fixed, Fixed, Fixed) {
    items.iter().enumerate().fold(
        (Fixed::ZERO, Fixed::ZERO, Fixed::ZERO),
        |(width, stretch, shrink), (index, item)| match item {
            Item::Box {
                width: item_width, ..
            } => (width + *item_width, stretch, shrink),
            Item::Penalty {
                width: item_width, ..
            } if index + 1 == items.len() => (width + *item_width, stretch, shrink),
            Item::Penalty { .. } => (width, stretch, shrink),
            Item::Glue {
                width: item_width,
                stretch: item_stretch,
                shrink: item_shrink,
            } => (
                width + *item_width,
                stretch + *item_stretch,
                shrink + *item_shrink,
            ),
        },
    )
}

fn adjustment_ratio(
    target: Fixed,
    natural: Fixed,
    stretch: Fixed,
    shrink: Fixed,
    last_line: bool,
) -> Option<i64> {
    if last_line && natural <= target {
        return Some(0);
    }
    if natural < target {
        (stretch.raw() > 0)
            .then(|| i64::from((target - natural).raw()) * 1_000 / i64::from(stretch.raw()))
    } else if natural > target {
        (shrink.raw() > 0)
            .then(|| -(i64::from((natural - target).raw()) * 1_000 / i64::from(shrink.raw())))
    } else {
        Some(0)
    }
}

fn fitness_class(ratio: i64) -> u8 {
    if ratio < -500 {
        0
    } else if ratio < 500 {
        1
    } else if ratio < 1_000 {
        2
    } else {
        3
    }
}

fn greedy(items: &[Item], line_width: Fixed) -> Vec<String> {
    let mut lines = Vec::new();
    let mut start = 0;
    let breaks = breakpoints(items);
    for window in breaks.windows(2) {
        let candidate = window[1];
        let (width, _, _) = dimensions(&items[start..candidate.line_end]);
        if width > line_width && candidate.line_end > start {
            let previous = window[0];
            if previous.line_end > start {
                lines.push(line_text(&items[start..previous.line_end]));
                start = previous.next_start;
            }
        }
        if candidate.forced {
            lines.push(line_text(&items[start..candidate.line_end]));
            start = candidate.next_start;
        }
    }
    lines.retain(|line| !line.is_empty());
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
mod tests {
    use crate::skills::render::layout::{font::FontEngine, items};

    use super::*;

    #[test]
    fn total_fit_breaks_by_measured_width_and_is_deterministic() {
        let mut fonts = FontEngine::bundled().unwrap();
        let items = items::paragraph(
            "Deterministic financial analysis preserves every exact numeric value",
            80,
            &mut fonts,
        );
        let first = total_fit(&items, Fixed::from_mm(45));
        let second = total_fit(&items, Fixed::from_mm(45));
        assert_eq!(first, second);
        assert_eq!(
            first.lines,
            [
                "Deterministic financial analysis pre-",
                "serves every exact numeric value",
            ]
        );
    }

    #[test]
    fn non_breaking_space_stays_inside_one_box() {
        let mut fonts = FontEngine::bundled().unwrap();
        let items = items::paragraph("SAR\u{00a0}1,234.50 remains exact", 80, &mut fonts);
        assert!(
            items
                .iter()
                .any(|item| matches!(item, Item::Box { text, .. } if text == "SAR 1,234.50"))
        );
    }

    #[test]
    fn explicit_newlines_are_forced_breaks() {
        let mut fonts = FontEngine::bundled().unwrap();
        let items = items::paragraph("First line\nSecond line", 80, &mut fonts);
        let broken = total_fit(&items, Fixed::from_mm(100));
        assert_eq!(broken.lines, ["First line", "Second line"]);
    }
}
