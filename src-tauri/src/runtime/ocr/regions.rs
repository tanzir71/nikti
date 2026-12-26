//! CPU postprocessing for horizontal DB text regions and CTC lines.
//! The detector's shrunken regions are expanded before recognition. Keep
//! recognizer confidence separate from the detector's segmentation score.
use super::OcrError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rect {
    pub x: usize,
    pub y: usize,
    pub right: usize,
    pub bottom: usize,
}
impl Rect {
    pub fn width(self) -> usize {
        self.right - self.x
    }
    pub fn height(self) -> usize {
        self.bottom - self.y
    }
    pub fn scale(self, sx: f64, sy: f64, w: usize, h: usize) -> Self {
        Self {
            x: ((self.x as f64 * sx).floor() as usize).min(w - 1),
            y: ((self.y as f64 * sy).floor() as usize).min(h - 1),
            right: ((self.right as f64 * sx).ceil() as usize).min(w),
            bottom: ((self.bottom as f64 * sy).ceil() as usize).min(h),
        }
    }
}

fn probabilities(values: &[f32]) -> Result<(), OcrError> {
    if values.iter().any(|x| !(0.0..=1.0).contains(x)) {
        return Err(OcrError::Platform(
            "Expected finite PP-OCR probabilities. Check the model export.".into(),
        ));
    }
    Ok(())
}

pub(super) fn boxes(map: &[f32], w: usize, h: usize) -> Result<Vec<Rect>, OcrError> {
    if w == 0 || h == 0 || w.checked_mul(h) != Some(map.len()) {
        return Err(OcrError::Platform(
            "Invalid text detector dimensions.".into(),
        ));
    }
    probabilities(map)?;
    let mut pending = map.iter().map(|p| *p > 0.3).collect::<Vec<_>>();
    let mut stack = vec![];
    let mut regions = vec![];
    for (index, _) in map.iter().enumerate() {
        if !pending[index] {
            continue;
        }
        let mut r = Rect {
            x: w,
            y: h,
            right: 0,
            bottom: 0,
        };
        pending[index] = false;
        stack.push(index);
        let (mut total, mut count) = (0f64, 0usize);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            r.x = r.x.min(x);
            r.y = r.y.min(y);
            r.right = r.right.max(x + 1);
            r.bottom = r.bottom.max(y + 1);
            total += f64::from(map[i]);
            count += 1;
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let n = ny * w + nx;
                    if pending[n] {
                        pending[n] = false;
                        stack.push(n);
                    }
                }
            }
        }
        if r.width() < 3 || r.height() < 3 || total / (count as f64) < 0.6 {
            continue;
        }
        let expand = (count as f64 * 1.5 / (2 * (r.width() + r.height())) as f64).round() as usize;
        regions.push(Rect {
            x: r.x.saturating_sub(expand),
            y: r.y.saturating_sub(expand),
            right: (r.right + expand).min(w),
            bottom: (r.bottom + expand).min(h),
        });
        if regions.len() > 1000 {
            return Err(OcrError::Platform(
                "The page has too many separate text regions.".into(),
            ));
        }
    }
    // Start at the top. Within a text line, order financial table cells
    // by their left edge rather than by tiny differences in cap height.
    regions.sort_by_key(|r| (r.y, r.x));
    let mut start = 0;
    while start < regions.len() {
        let end_y = regions[start].y + regions[start].height() / 3;
        let end = start + regions[start..].partition_point(|r| r.y <= end_y);
        regions[start..end].sort_by_key(|r| r.x);
        start = end;
    }
    Ok(regions)
}

pub(super) fn decode(
    scores: &[f32],
    classes: usize,
    keys: &[String],
) -> Result<(String, f64), OcrError> {
    // Exports reserve class zero for blank. Some add a final space class
    // instead of including a literal space line in the supplied dictionary.
    if !(keys.len() + 1..=keys.len() + 2).contains(&classes)
        || classes < 2
        || scores.is_empty()
        || !scores.len().is_multiple_of(classes)
    {
        return Err(OcrError::Platform(
            "The PP-OCR vocabulary does not match the recognizer.".into(),
        ));
    }
    probabilities(scores)?;
    let (mut previous, mut total, mut count, mut weakest_number) = (0usize, 0f64, 0usize, 1f64);
    let mut text = String::new();
    for row in scores.chunks_exact(classes) {
        let (id, score) = row
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let repeated = id == previous;
        previous = id;
        if id == 0 || repeated {
            continue;
        }
        let token = keys.get(id - 1).map(String::as_str).unwrap_or(" ");
        text.push_str(token);
        let score = f64::from(score);
        if token
            .chars()
            .any(|c| c.is_numeric() || ".,+-−%()".contains(c))
        {
            weakest_number = weakest_number.min(score);
        }
        count += 1;
        total += score;
    }
    let text = text.trim().to_owned();
    let confidence = if text.is_empty() {
        0.
    } else {
        (total / count as f64).min(weakest_number)
    };
    Ok((text, confidence))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_digits_need_a_blank_and_a_weak_digit_limits_the_line() {
        let keys = vec!["A".into(), "1".into()];
        let values = [
            0., 1., 0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 0.35, 0., 0.65,
        ];
        let (line, confidence) = decode(&values, 3, &keys).unwrap();
        assert_eq!(line, "A11");
        assert!(confidence < super::super::MIN_GROUNDING_CONFIDENCE);
        assert!(decode(&[1., 0.], 2, &keys).is_err());
        assert!(decode(&[f32::NAN, 0., 0.], 3, &keys).is_err());
    }
    #[test]
    fn separates_table_cells_in_reading_order_and_clips_to_page() {
        let mut map = vec![0.0; 24 * 12];
        for y in 1..6 {
            for x in 0..6 {
                map[y * 24 + x + 18] = 0.95;
                map[(y + 1) * 24 + x] = 0.96;
            }
        }
        let regions = boxes(&map, 24, 12).unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].x, 0);
        assert!(regions[0].right < regions[1].x);
        assert_eq!(regions[1].scale(2., 2., 48, 24).right, 48);
        assert!(boxes(&map, 12, 12).is_err());
    }
}
