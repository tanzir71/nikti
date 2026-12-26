use crate::documents::{
    blueprints::SlotPurpose,
    insights::{Insight, InsightKind},
};

pub const TREND: [&str; 3] = [
    "{Metric} {verb} from {V1} to {V2} in {P2}.",
    "In {P2}, {Metric} {verb} to {V2}, against {V1} in {P1}.",
    "{Metric} moved from {V1} in {P1} to {V2} in {P2}.",
];
pub const DIVERGENCE: [&str; 3] = [
    "{A} grew {gA} in {P}, {gap} percentage points faster than {B}.",
    "The growth gap between {A} and {B} was {gap} percentage points in {P}.",
    "In {P}, {A} changed by {gA}, against {gB} for {B}.",
];
pub const THRESHOLD: [&str; 3] = [
    "{Measure} of {V} {verdict} the {limit} rule, leaving headroom of {headroom}.",
    "Against the {limit} rule, {Measure} was {V} with {headroom} headroom.",
    "{Measure} was {V}; the applicable rule was {limit} and headroom was {headroom}.",
];
pub const COMPOSITION: [&str; 3] = [
    "{Part} accounts for {share} of the {change} change.",
    "Of the {change} change, {share} is attributable by identity to {Part}.",
    "{Part} represents {share} of the reconciled {change} movement.",
];
pub const GAP: [&str; 3] = [
    "{Item} could not be assessed. {Unlock}.",
    "The available evidence does not support an assessment of {Item}. {Unlock}.",
    "{Item} remains open in this review. {Unlock}.",
];
pub const GENERIC: [&str; 3] = [
    "{Metric} was assessed at {V} for {P}.",
    "For {P}, the verified {Metric} value was {V}.",
    "The evidence records {Metric} at {V} in {P}.",
];

pub fn for_insight(insight: &Insight, _purpose: SlotPurpose) -> (&'static [&'static str; 3], bool) {
    match insight.kind {
        InsightKind::Trend | InsightKind::Inflection => (&TREND, false),
        InsightKind::Divergence => (&DIVERGENCE, false),
        InsightKind::Threshold => (&THRESHOLD, false),
        InsightKind::Composition | InsightKind::Reconciliation => (&COMPOSITION, true),
        InsightKind::Gap => (&GAP, false),
        _ => (&GENERIC, false),
    }
}
