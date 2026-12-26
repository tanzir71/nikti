use super::{Fixed, font::FontEngine};

pub const INFINITY: i32 = i32::MAX / 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Box {
        width: Fixed,
        text: String,
    },
    Glue {
        width: Fixed,
        stretch: Fixed,
        shrink: Fixed,
    },
    Penalty {
        width: Fixed,
        cost: i32,
        flagged: bool,
        text: String,
    },
}

pub fn paragraph(text: &str, size_tenths: u16, fonts: &mut FontEngine) -> Vec<Item> {
    let space = fonts.measure(" ", size_tenths);
    let mut items = Vec::new();
    let mut word = String::new();
    let mut pending_space = false;

    let mut flush_word = |items: &mut Vec<Item>, word: &mut String, pending_space: &mut bool| {
        if word.is_empty() {
            return;
        }
        if *pending_space && !items.is_empty() {
            items.push(Item::Glue {
                width: space,
                stretch: space.half(),
                shrink: space.third(),
            });
        }
        let value = std::mem::take(word);
        let syllables = if value.len() >= 6
            && value
                .chars()
                .all(|character| character.is_ascii_alphabetic())
        {
            hypher::hyphenate(&value, hypher::Lang::English).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if syllables.len() > 1 {
            for (index, syllable) in syllables.iter().enumerate() {
                items.push(Item::Box {
                    width: fonts.measure(syllable, size_tenths),
                    text: (*syllable).into(),
                });
                if index + 1 < syllables.len() {
                    items.push(Item::Penalty {
                        width: fonts.measure("-", size_tenths),
                        cost: 50,
                        flagged: true,
                        text: "-".into(),
                    });
                }
            }
        } else {
            items.push(Item::Box {
                width: fonts.measure(&value, size_tenths),
                text: value,
            });
        }
        *pending_space = false;
    };

    for character in text.chars() {
        match character {
            '\n' => {
                flush_word(&mut items, &mut word, &mut pending_space);
                items.push(Item::Penalty {
                    width: Fixed::ZERO,
                    cost: -INFINITY,
                    flagged: false,
                    text: String::new(),
                });
            }
            // A non-breaking space is part of its surrounding unbreakable box.
            '\u{00a0}' => word.push(' '),
            value if value.is_whitespace() => {
                flush_word(&mut items, &mut word, &mut pending_space);
                pending_space = true;
            }
            value => word.push(value),
        }
    }
    flush_word(&mut items, &mut word, &mut pending_space);
    items.push(Item::Penalty {
        width: Fixed::ZERO,
        cost: -INFINITY,
        flagged: true,
        text: String::new(),
    });
    items
}

pub fn line_text(items: &[Item]) -> String {
    let mut text = String::new();
    for (index, item) in items.iter().enumerate() {
        match item {
            Item::Box { text: value, .. } => text.push_str(value),
            Item::Penalty { text: value, .. } if index + 1 == items.len() => text.push_str(value),
            Item::Penalty { .. } => {}
            Item::Glue { .. } if !text.ends_with(' ') => text.push(' '),
            Item::Glue { .. } => {}
        }
    }
    text.trim().to_owned()
}
