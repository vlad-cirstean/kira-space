//! Text measured, wrapped and cut as the window's fonts draw it, and the runs inside a line.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui::{FontStyle, IndentAdjustment, LineFragment, TextSystem, font, px};

use super::canvas::{Canvas, Font};

const TAB: &str = "    ";

pub(super) fn expand_tabs(text: &str) -> String {
    text.replace('\t', TAB)
}

/// The parts of `runs` that fall inside `line`, gaps filled with `rest`; ranges are of the text
/// that holds them all.
pub(super) fn split_runs<T: Copy>(
    runs: &[(Range<usize>, T)],
    line: Range<usize>,
    rest: T,
) -> Vec<(Range<usize>, T)> {
    let mut out = Vec::new();
    let mut at = line.start;
    for (range, style) in runs {
        let (start, end) = (range.start.max(at), range.end.min(line.end));
        if start >= end {
            continue;
        }
        if start > at {
            out.push((at..start, rest));
        }
        out.push((start..end, *style));
        at = end;
    }
    if at < line.end {
        out.push((at..line.end, rest));
    }
    out
}

/// The line ranges of `text` when it breaks after each of `ends`.
pub(super) fn broken(text: &str, ends: impl IntoIterator<Item = usize>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    for end in ends {
        if end > from && end < text.len() && text.is_char_boundary(end) {
            out.push(from..end);
            from = end;
        }
    }
    out.push(from..text.len());
    out
}

/// One face at one size, with the widths it has measured.
pub(super) struct Measure {
    system: Arc<TextSystem>,
    widths: HashMap<(bool, u32, bool, u32, char), f32>,
}

fn face(of: Font) -> gpui::Font {
    let mut face = font(of.family());
    face.weight = of.weight;
    if of.italic {
        face.style = FontStyle::Italic;
    }
    face
}

impl Measure {
    pub(super) fn new(system: Arc<TextSystem>) -> Self {
        Self {
            system,
            widths: HashMap::new(),
        }
    }

    pub(super) fn width(&mut self, text: &str, of: Font) -> f32 {
        let id = self.system.resolve_font(&face(of));
        let system = &self.system;
        text.chars()
            .map(|c| {
                let weight = of.weight.0.to_bits();
                let key = (of.mono, weight, of.italic, of.size.to_bits(), c);
                *self
                    .widths
                    .entry(key)
                    .or_insert_with(|| f32::from(system.layout_width(id, px(of.size), c)))
            })
            .sum()
    }

    /// Where a line in a box of `height` puts its baseline, as the window's text does.
    pub(super) fn baseline(&self, top: f32, height: f32, of: Font) -> f32 {
        let id = self.system.resolve_font(&face(of));
        let ascent = f32::from(self.system.ascent(id, px(of.size)));
        let descent = f32::from(self.system.descent(id, px(of.size))).abs();
        top + (height - ascent - descent) / 2.0 + ascent
    }

    /// The drawn lines of one source line, as the window's soft wrap breaks them.
    pub(super) fn wrap(&mut self, line: &str, of: Font, width: f32) -> Vec<Range<usize>> {
        let mut wrapper = self.system.line_wrapper(face(of), px(of.size));
        let fragments = [LineFragment::text(line)];
        let ends: Vec<usize> = wrapper
            .wrap_line(&fragments, px(width.max(1.0)), IndentAdjustment::default())
            .map(|boundary| boundary.ix)
            .collect();
        broken(line, ends)
    }

    /// `text` on one line of `width`, ending in an ellipsis when it does not fit.
    pub(super) fn cut(&mut self, text: &str, of: Font, width: f32) -> String {
        let text = text.replace(['\n', '\r'], " ");
        if self.width(&text, of) <= width {
            return text;
        }
        let room = width - self.width("…", of);
        let mut used = 0.0;
        let mut out = String::new();
        for c in text.chars() {
            used += self.width(c.encode_utf8(&mut [0; 4]), of);
            if used > room {
                break;
            }
            out.push(c);
        }
        out.push('…');
        out
    }

    /// Draws `text` cut to `width` and returns the width it took.
    pub(super) fn line(
        &mut self,
        canvas: &mut Canvas,
        (x, top, height): (f32, f32, f32),
        text: &str,
        of: Font,
        colour: gpui::Hsla,
        width: f32,
    ) -> f32 {
        let shown = self.cut(text, of, width);
        let base = self.baseline(top, height, of);
        canvas.text(x, base, &shown, of, colour);
        self.width(&shown, of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_follow_a_wrap() {
        let runs = [(0..4, 'a'), (5..9, 'b')];
        assert_eq!(
            split_runs(&runs, 2..7, '-'),
            [(2..4, 'a'), (4..5, '-'), (5..7, 'b')]
        );
        assert_eq!(split_runs(&runs, 9..11, '-'), [(9..11, '-')]);
    }

    #[test]
    fn a_line_breaks_only_between_characters() {
        // 7 is inside the two bytes of "é".
        let text = "ab cd é";
        assert_eq!(broken(text, [3, 7, 99]), [0..3, 3..text.len()]);
        assert_eq!(broken("", []), [std::ops::Range { start: 0, end: 0 }]);
    }

    #[test]
    fn tabs_take_their_columns() {
        assert_eq!(expand_tabs("a\tb"), "a    b");
    }
}
