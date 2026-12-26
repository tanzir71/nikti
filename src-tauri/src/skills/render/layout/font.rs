use std::collections::{BTreeMap, HashMap};

use rustybuzz::{Direction as BuzzDirection, Face, UnicodeBuffer};
use unicode_bidi::BidiInfo;

use super::Fixed;

pub const FONT_BYTES: &[u8] =
    include_bytes!("../../../../assets/fonts/IBMPlexSansArabic-Regular.ttf");
pub const BOLD_FONT_BYTES: &[u8] =
    include_bytes!("../../../../assets/fonts/IBMPlexSansArabic-Bold.ttf");
pub const FALLBACK_FONT_BYTES: &[u8] =
    include_bytes!("../../../../assets/fonts/LiberationSans-Regular.ttf");
pub const FALLBACK_BOLD_FONT_BYTES: &[u8] =
    include_bytes!("../../../../assets/fonts/LiberationSans-Bold.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFace {
    Primary,
    PrimaryBold,
    Fallback,
    FallbackBold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionedGlyph {
    pub glyph_id: u16,
    pub x_advance: Fixed,
    pub x_offset: Fixed,
    pub y_offset: Fixed,
    pub cluster: u32,
    pub extraction_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapedRun {
    pub glyphs: Vec<PositionedGlyph>,
    pub width: Fixed,
    pub direction: Direction,
    pub size_tenths: u16,
    pub source_text: String,
    pub source_start: usize,
    pub visual_offset: Fixed,
    pub face: FontFace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapedLine {
    pub runs: Vec<ShapedRun>,
    pub width: Fixed,
    pub base_direction: Direction,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ShapeKey {
    text: String,
    direction: Direction,
    size_tenths: u16,
    face: FontFace,
}

pub struct FontEngine {
    primary_face: Face<'static>,
    primary_bold_face: Face<'static>,
    fallback_face: Face<'static>,
    fallback_bold_face: Face<'static>,
    primary_units_per_em: i32,
    primary_bold_units_per_em: i32,
    fallback_units_per_em: i32,
    fallback_bold_units_per_em: i32,
    ascender: i16,
    descender: i16,
    line_gap: i16,
    cache: HashMap<ShapeKey, ShapedRun>,
}

impl FontEngine {
    pub fn bundled() -> Result<Self, String> {
        let primary_face = Face::from_slice(FONT_BYTES, 0)
            .ok_or_else(|| "bundled artifact font could not be parsed for shaping".to_owned())?;
        let fallback_face = Face::from_slice(FALLBACK_FONT_BYTES, 0)
            .ok_or_else(|| "bundled fallback font could not be parsed for shaping".to_owned())?;
        let primary_bold_face = Face::from_slice(BOLD_FONT_BYTES, 0).ok_or_else(|| {
            "bundled bold artifact font could not be parsed for shaping".to_owned()
        })?;
        let fallback_bold_face =
            Face::from_slice(FALLBACK_BOLD_FONT_BYTES, 0).ok_or_else(|| {
                "bundled bold fallback font could not be parsed for shaping".to_owned()
            })?;
        let metrics = ttf_parser::Face::parse(FONT_BYTES, 0)
            .map_err(|error| format!("bundled artifact font metrics are invalid: {error:?}"))?;
        let fallback_metrics = ttf_parser::Face::parse(FALLBACK_FONT_BYTES, 0)
            .map_err(|error| format!("bundled fallback font metrics are invalid: {error:?}"))?;
        let primary_bold_metrics =
            ttf_parser::Face::parse(BOLD_FONT_BYTES, 0).map_err(|error| {
                format!("bundled bold artifact font metrics are invalid: {error:?}")
            })?;
        let fallback_bold_metrics =
            ttf_parser::Face::parse(FALLBACK_BOLD_FONT_BYTES, 0).map_err(|error| {
                format!("bundled bold fallback font metrics are invalid: {error:?}")
            })?;
        Ok(Self {
            primary_face,
            primary_bold_face,
            fallback_face,
            fallback_bold_face,
            primary_units_per_em: i32::from(metrics.units_per_em()),
            primary_bold_units_per_em: i32::from(primary_bold_metrics.units_per_em()),
            fallback_units_per_em: i32::from(fallback_metrics.units_per_em()),
            fallback_bold_units_per_em: i32::from(fallback_bold_metrics.units_per_em()),
            ascender: metrics.ascender(),
            descender: metrics.descender(),
            line_gap: metrics.line_gap(),
            cache: HashMap::new(),
        })
    }

    pub fn shape_line(&mut self, text: &str, size_tenths: u16) -> ShapedLine {
        self.shape_line_with_weight(text, size_tenths, false)
    }

    pub fn shape_line_bold(&mut self, text: &str, size_tenths: u16) -> ShapedLine {
        self.shape_line_with_weight(text, size_tenths, true)
    }

    fn shape_line_with_weight(&mut self, text: &str, size_tenths: u16, bold: bool) -> ShapedLine {
        if text.is_empty() {
            return ShapedLine {
                runs: Vec::new(),
                width: Fixed::ZERO,
                base_direction: Direction::Ltr,
            };
        }

        let bidi = BidiInfo::new(text, None);
        let Some(paragraph) = bidi.paragraphs.first() else {
            return ShapedLine {
                runs: Vec::new(),
                width: Fixed::ZERO,
                base_direction: Direction::Ltr,
            };
        };
        let base_direction = if paragraph.level.is_rtl() {
            Direction::Rtl
        } else {
            Direction::Ltr
        };
        let (levels, visual_runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        let mut runs = Vec::with_capacity(visual_runs.len());
        let mut width = Fixed::ZERO;
        for range in visual_runs {
            let direction = if levels[range.start].is_rtl() {
                Direction::Rtl
            } else {
                Direction::Ltr
            };
            let mut spans = self.font_spans(&text[range.clone()], bold);
            if direction == Direction::Rtl {
                spans.reverse();
            }
            for (face, span) in spans {
                let mut run = self.shape_run(
                    &text[range.start + span.start..range.start + span.end],
                    direction,
                    size_tenths,
                    face,
                );
                run.source_start = range.start + span.start;
                run.visual_offset = width;
                width += run.width;
                runs.push(run);
            }
        }
        // Content-stream order remains logical for extraction and accessibility;
        // visual_offset preserves the Unicode bidi algorithm's on-page ordering.
        runs.sort_by_key(|run| run.source_start);
        ShapedLine {
            runs,
            width,
            base_direction,
        }
    }

    pub fn measure(&mut self, text: &str, size_tenths: u16) -> Fixed {
        self.shape_line(text, size_tenths).width
    }

    pub fn line_height(&self, size_tenths: u16) -> Fixed {
        self.font_units(
            i32::from(self.ascender - self.descender + self.line_gap),
            size_tenths,
            FontFace::Primary,
        )
    }

    fn shape_run(
        &mut self,
        text: &str,
        direction: Direction,
        size_tenths: u16,
        face: FontFace,
    ) -> ShapedRun {
        let key = ShapeKey {
            text: text.to_owned(),
            direction,
            size_tenths,
            face,
        };
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }

        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.set_direction(match direction {
            Direction::Ltr => BuzzDirection::LeftToRight,
            Direction::Rtl => BuzzDirection::RightToLeft,
        });
        buffer.guess_segment_properties();
        let glyph_buffer = rustybuzz::shape(
            match face {
                FontFace::Primary => &self.primary_face,
                FontFace::PrimaryBold => &self.primary_bold_face,
                FontFace::Fallback => &self.fallback_face,
                FontFace::FallbackBold => &self.fallback_bold_face,
            },
            &[],
            buffer,
        );
        let cluster_text = cluster_text(text, glyph_buffer.glyph_infos());
        let mut shaped = glyph_buffer
            .glyph_infos()
            .iter()
            .zip(glyph_buffer.glyph_positions())
            .map(|(info, position)| (*info, *position))
            .collect::<Vec<_>>();
        if direction == Direction::Rtl {
            // rustybuzz returns RTL clusters in visual order. PDF content must stay
            // in logical cluster order for copy/paste and text extraction, so reverse
            // the cluster groups while preserving mark order inside each group. Paint
            // later advances these logical groups from the right edge toward the left.
            let mut groups = Vec::<Vec<(rustybuzz::GlyphInfo, rustybuzz::GlyphPosition)>>::new();
            for glyph in shaped {
                if groups
                    .last()
                    .and_then(|group| group.first())
                    .is_some_and(|(info, _)| info.cluster == glyph.0.cluster)
                {
                    groups.last_mut().unwrap().push(glyph);
                } else {
                    groups.push(vec![glyph]);
                }
            }
            groups.reverse();
            shaped = groups.into_iter().flatten().collect();
        }
        let mut emitted_clusters = BTreeMap::<u32, bool>::new();
        let mut width = Fixed::ZERO;
        let glyphs = shaped
            .into_iter()
            .map(|(info, position)| {
                let x_advance = self.font_units(position.x_advance, size_tenths, face).abs();
                width += x_advance;
                let first_for_cluster = emitted_clusters.insert(info.cluster, true).is_none();
                PositionedGlyph {
                    glyph_id: u16::try_from(info.glyph_id).unwrap_or(0),
                    x_advance,
                    x_offset: self.font_units(position.x_offset, size_tenths, face),
                    y_offset: self.font_units(position.y_offset, size_tenths, face),
                    cluster: info.cluster,
                    extraction_text: if first_for_cluster {
                        cluster_text.get(&info.cluster).cloned().unwrap_or_default()
                    } else {
                        String::new()
                    },
                }
            })
            .collect();
        let run = ShapedRun {
            glyphs,
            width,
            direction,
            size_tenths,
            source_text: text.to_owned(),
            source_start: 0,
            visual_offset: Fixed::ZERO,
            face,
        };
        self.cache.insert(key, run.clone());
        run
    }

    fn font_spans(&self, text: &str, bold: bool) -> Vec<(FontFace, std::ops::Range<usize>)> {
        let mut spans = Vec::new();
        let mut start = 0;
        let mut current = None;
        for (index, character) in text.char_indices() {
            let primary = if bold {
                &self.primary_bold_face
            } else {
                &self.primary_face
            };
            let fallback = if bold {
                &self.fallback_bold_face
            } else {
                &self.fallback_face
            };
            let face = if primary.glyph_index(character).is_none()
                && fallback.glyph_index(character).is_some()
            {
                if bold {
                    FontFace::FallbackBold
                } else {
                    FontFace::Fallback
                }
            } else {
                if bold {
                    FontFace::PrimaryBold
                } else {
                    FontFace::Primary
                }
            };
            if current.is_some_and(|current| current != face) {
                spans.push((current.unwrap(), start..index));
                start = index;
            }
            current = Some(face);
        }
        if let Some(face) = current {
            spans.push((face, start..text.len()));
        }
        spans
    }

    fn font_units(&self, value: i32, size_tenths: u16, face: FontFace) -> Fixed {
        // font units * points * 25.4 / 72, evaluated as one rounded integer
        // operation so layout is platform-independent Q16.16 throughout.
        let numerator = i64::from(value) * i64::from(size_tenths) * 254 * i64::from(Fixed::SCALE);
        let units_per_em = match face {
            FontFace::Primary => self.primary_units_per_em,
            FontFace::PrimaryBold => self.primary_bold_units_per_em,
            FontFace::Fallback => self.fallback_units_per_em,
            FontFace::FallbackBold => self.fallback_bold_units_per_em,
        };
        let denominator = i64::from(units_per_em) * 7_200;
        Fixed::from_ratio(numerator, denominator)
    }
}

fn cluster_text(text: &str, infos: &[rustybuzz::GlyphInfo]) -> BTreeMap<u32, String> {
    let mut starts = infos
        .iter()
        .map(|info| info.cluster as usize)
        .filter(|start| *start <= text.len() && text.is_char_boundary(*start))
        .collect::<Vec<_>>();
    starts.sort_unstable();
    starts.dedup();
    let mut result = BTreeMap::new();
    for (index, start) in starts.iter().copied().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        result.insert(start as u32, text[start..end].to_owned());
    }
    result
}

pub fn subset_glyphs(glyphs: &[u16]) -> Result<(Vec<u8>, subsetter::GlyphRemapper), String> {
    let mapper = subsetter::GlyphRemapper::new_from_glyphs_sorted(glyphs);
    let bytes = subsetter::subset(FONT_BYTES, 0, &mapper)
        .map_err(|error| format!("artifact font subsetting failed: {error}"))?;
    Ok((bytes, mapper))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_is_split_into_rtl_runs_and_contextually_shaped() {
        let mut fonts = FontEngine::bundled().unwrap();
        let line = fonts.shape_line("Revenue 100 | الإيرادات 200", 100);
        assert_eq!(line.base_direction, Direction::Ltr);
        assert!(line.runs.iter().any(|run| run.direction == Direction::Rtl));
        assert!(line.runs.iter().any(|run| run.direction == Direction::Ltr));

        let arabic = fonts.shape_line("سلام", 100);
        let rtl = arabic
            .runs
            .iter()
            .find(|run| run.direction == Direction::Rtl)
            .unwrap();
        assert!(rtl.glyphs.iter().all(|glyph| glyph.glyph_id != 0));
        assert!(
            rtl.glyphs
                .windows(2)
                .all(|pair| pair[0].cluster <= pair[1].cluster)
        );
        assert!(rtl.glyphs.len() < "سلام".chars().count());
        assert_eq!(
            rtl.glyphs
                .iter()
                .map(|glyph| glyph.extraction_text.as_str())
                .collect::<String>(),
            "سلام"
        );
    }

    #[test]
    fn shaping_cache_and_measurement_are_deterministic() {
        let mut fonts = FontEngine::bundled().unwrap();
        let first = fonts.shape_line("Net income — صافي الربح", 80);
        let second = fonts.shape_line("Net income — صافي الربح", 80);
        assert_eq!(first, second);
        assert!(first.width > Fixed::ZERO);
        assert!(fonts.line_height(80) > Fixed::ZERO);
    }

    #[test]
    fn missing_primary_glyphs_use_the_bundled_fallback_face() {
        let mut fonts = FontEngine::bundled().unwrap();
        // Plex Arabic contains the arrow. Greek delta needs Liberation Sans.
        assert!(fonts.primary_face.glyph_index('Δ').is_none());
        assert!(fonts.fallback_face.glyph_index('Δ').is_some());
        let line = fonts.shape_line("Revenue → Δ", 100);
        for (symbol, expected) in [('→', FontFace::Primary), ('Δ', FontFace::Fallback)] {
            let run = line
                .runs
                .iter()
                .find(|run| run.source_text.contains(symbol))
                .expect("the symbol must be represented by a shaped run");
            assert_eq!(run.face, expected);
            assert!(run.glyphs.iter().all(|glyph| glyph.glyph_id != 0));
        }
    }

    #[test]
    fn headings_shape_with_the_real_bold_face() {
        let mut fonts = FontEngine::bundled().unwrap();
        let line = fonts.shape_line_bold("Investment Memo", 220);
        assert!(
            line.runs
                .iter()
                .all(|run| run.face == FontFace::PrimaryBold)
        );
        assert!(
            line.runs
                .iter()
                .flat_map(|run| &run.glyphs)
                .all(|glyph| glyph.glyph_id != 0)
        );
    }

    #[test]
    fn font_subsetting_keeps_only_remapped_glyphs_for_pdf_embedding() {
        let mut fonts = FontEngine::bundled().unwrap();
        let glyphs = fonts
            .shape_line("Audit 125", 80)
            .runs
            .into_iter()
            .flat_map(|run| run.glyphs.into_iter().map(|glyph| glyph.glyph_id))
            .collect::<Vec<_>>();
        let (subset, mapper) = subset_glyphs(&glyphs).unwrap();
        assert!(subset.len() < FONT_BYTES.len());
        assert!(glyphs.iter().all(|glyph| mapper.get(*glyph).is_some()));
        assert!(ttf_parser::Face::parse(&subset, 0).is_ok());
    }
}
