//! A preview is evidence only. Geometry and OCR may veto a read, but
//! cannot produce a value, alter a selection, or authorize a step.
use super::{PROTECTED, read};

pub(super) const UNAVAILABLE: &str = "Cannot isolate that range for an image. Keep the cells together and visible or request values only.";
const MISMATCH: &str = "Windows text recognition could not match the image to the cells. No data saved. Try values only.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub(super) fn within(&self, outer: Area) -> bool {
        self.left >= outer.left
            && self.top >= outer.top
            && self.right <= outer.right
            && self.bottom <= outer.bottom
            && self.left < self.right
            && self.top < self.bottom
    }

    // Each row and column must join edge to edge. Reject overstated bounds,
    // split panes, overlaps or gaps that could include unrelated pixels.
    pub(super) fn tiled(rows: &[Vec<Area>], grid: Area) -> Result<Self, String> {
        let first_row = rows.first().ok_or(UNAVAILABLE)?;
        let first = first_row.first().ok_or(UNAVAILABLE)?;
        let mut bottom = first.top;
        let right = first_row.last().ok_or(UNAVAILABLE)?.right;
        for row in rows {
            if row.len() != first_row.len() {
                return Err(UNAVAILABLE.into());
            }
            let mut left = first.left;
            for (index, cell) in row.iter().enumerate() {
                if !cell.within(grid)
                    || cell.top != bottom
                    || cell.left != left
                    || cell.right != first_row[index].right
                    || cell.bottom != row[0].bottom
                {
                    return Err(UNAVAILABLE.into());
                }
                left = cell.right;
            }
            bottom = row[0].bottom;
        }
        let width = i64::from(right) - i64::from(first.left);
        let height = i64::from(bottom) - i64::from(first.top);
        if width > 2400 || height > 1600 || width * height > 2_000_000 {
            return Err(UNAVAILABLE.into());
        }
        Ok(Self {
            right,
            bottom,
            ..*first
        })
    }
}

pub(super) fn match_text(text: &str, values: &[Vec<String>]) -> Result<(), String> {
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let expected = values
        .iter()
        .flatten()
        .map(|cell| compact(cell))
        .collect::<String>();
    let seen = compact(text);
    if read::restricted(text) || read::restricted(&seen) {
        return Err(PROTECTED.into());
    }
    if expected.is_empty() || expected != seen {
        return Err(MISMATCH.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_contiguous_bounded_tiles_form_a_preview() {
        let grid = Area {
            left: -80,
            top: 20,
            right: 400,
            bottom: 300,
        };
        let a = Area {
            left: -60,
            top: 30,
            right: 30,
            bottom: 60,
        };
        let b = Area {
            left: 30,
            right: 100,
            ..a
        };
        let row = vec![a, b];
        assert_eq!(
            Area::tiled(std::slice::from_ref(&row), grid).unwrap(),
            Area { right: 100, ..a }
        );
        let c = Area {
            top: 60,
            bottom: 80,
            ..a
        };
        let d = Area {
            top: 60,
            bottom: 80,
            ..b
        };
        assert!(Area::tiled(&[row.clone(), vec![c, d]], grid).is_ok());
        for bad in [
            Area { left: 29, ..d },
            Area { left: 31, ..d },
            Area { right: 101, ..d },
            Area { bottom: 81, ..d },
            Area { top: 61, ..d },
        ] {
            assert!(Area::tiled(&[row.clone(), vec![c, bad]], grid).is_err());
        }
        assert!(Area::tiled(&[row.clone(), vec![c]], grid).is_err());
        assert!(Area::tiled(&[row], Area { left: -59, ..grid }).is_err());
        let huge = Area {
            left: i32::MIN,
            right: i32::MAX,
            ..grid
        };
        assert!(Area::tiled(&[vec![huge]], huge).is_err());
    }

    #[test]
    fn ocr_can_only_veto_matching_literals() {
        let values = vec![vec!["Margin".into(), "-2.10%".into()]];
        assert!(match_text("Margin\n-2.10%", &values).is_ok());
        for unexpected in [
            "",
            "Margin 2.10%",
            "Margin -2.1%",
            "other Margin -2.10%",
            "Margin -2.10% allow once",
        ] {
            assert!(match_text(unexpected, &values).is_err());
        }
        assert_eq!(
            match_text("Pass word", &[vec!["Pass".into(), "word".into()]]).unwrap_err(),
            PROTECTED
        );
    }
}
