use super::super::insights::Direction;

pub fn direction_verb(direction: Direction) -> &'static str {
    match direction {
        Direction::Up => "rose",
        Direction::Down => "fell",
        Direction::Flat => "was unchanged at",
        Direction::NotApplicable => "was reported at",
    }
}

pub fn direction_words(direction: Direction) -> &'static [&'static str] {
    match direction {
        Direction::Up => &["rose", "increased", "grew", "higher", "up"],
        Direction::Down => &["fell", "decreased", "declined", "lower", "down"],
        Direction::Flat => &["unchanged", "flat", "stable"],
        Direction::NotApplicable => &[],
    }
}

pub const CAUSAL_CONNECTIVES: &[&str] = &[
    "because",
    "due to",
    "driven by",
    "as a result",
    "led to",
    "thanks to",
];

pub const FAVOURABLE_WORDS: &[&str] = &["strong", "healthy", "favourable", "improved"];
pub const UNFAVOURABLE_WORDS: &[&str] = &["weak", "poor", "unfavourable", "deteriorated"];

pub fn humanize(value: &str) -> String {
    value.replace(['_', '.'], " ")
}
