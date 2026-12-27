//! The production text system, noting every string it shapes: a string no mark records is text
//! a spec could never see.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout,
    MissingGlyphSink, Pixels, PlatformTextSystem, RenderGlyphParams, Size, TextRenderingMode,
};
use kira_ui::mark::record;

/// gpui-component's text area shapes every printable ASCII character once to measure advances;
/// nothing of it is drawn.
const ADVANCE_PROBE: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

/// Strings shaped since the last take, each reported once per app context.
#[derive(Default)]
pub(crate) struct Shaped {
    new: Vec<String>,
    seen: HashSet<String>,
}

pub(crate) type Log = Arc<Mutex<Shaped>>;

impl Shaped {
    /// New strings `known` does not list. Those it does stay forgotten.
    pub(crate) fn unrecorded(log: &Log, known: impl Fn(&str) -> bool) -> Vec<String> {
        let mut shaped = log.lock().unwrap_or_else(PoisonError::into_inner);
        let new = std::mem::take(&mut shaped.new);
        // The wrapper's monospace check also shapes every printable character alone.
        let checking = new.iter().any(|t| t.len() == TABLE_CHARS && zeros(t));
        let unknown: Vec<&String> = new
            .iter()
            .filter(|text| {
                *text != ADVANCE_PROBE
                    && !known(text)
                    && !width_probe(text)
                    && !wrap_probe(text)
                    && !cut_probe(text)
                    && !(checking && text.len() == 1 && text.is_ascii())
            })
            .collect();
        // Every string shaped takes part: a row start is found through the recorded ones too.
        let rows = record::wrapped_rows(&new.iter().map(String::as_str).collect::<Vec<_>>());
        unknown
            .into_iter()
            .filter(|text| !rows.contains(text.as_str()))
            .cloned()
            .collect()
    }
}

/// The soft wrapper checks that a font is monospace by shaping runs of zeros, the printable
/// ASCII characters over and over, each character beside every other, and ligature samples.
const TABLE_CHARS: usize = 4096;

const LIGATURE_SAMPLES: [&str; 3] = [
    "-> => <- <= >= != == === !== <> :: ::: ... .. // /* */ /// <!-- --> && || ++ -- ** |> <|",
    "fi fl ffi ffl www 0x 0o 0b 1x #{ ${ #[ ]# ;; ?? ?. .= := =: =~ !~ ~> <~ ~~ ## ### __ <<= >>=",
    "{\"key\": [1, -2.5e-3, true, null], 'x': \"https://example.com/a?b=c&d=e#f\"}",
];

fn zeros(text: &str) -> bool {
    text.bytes().all(|b| b == b'0')
}

fn wrap_probe(text: &str) -> bool {
    let printable = |i: usize| ADVANCE_PROBE.as_bytes()[i % ADVANCE_PROBE.len()];
    let bytes = text.as_bytes();
    let run = bytes.len() >= 8 && zeros(text);
    let cycle = bytes.len() >= 8 && bytes.iter().enumerate().all(|(i, &b)| b == printable(i));
    let pairs = bytes.len() == 2 * ADVANCE_PROBE.len()
        && bytes
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .all(|(i, pair)| pair[0] == bytes[0] && pair[1] == printable(i));
    run || cycle || pairs || LIGATURE_SAMPLES.contains(&text)
}

/// A text clamped over several lines is cut anew at each width its box is sized at, and only the
/// cut of the final width is painted. The others start a recorded line and end in the ellipsis.
fn cut_probe(text: &str) -> bool {
    text.strip_suffix('\u{2026}')
        .is_some_and(|head| !head.is_empty() && record::begins(head))
}

/// gpui's line wrapper cuts a truncated text by measuring its characters one by one, and the
/// ellipsis. A character of a recorded line is such a probe; so is the ellipsis.
fn width_probe(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some('\u{2026}'), None) => true,
        (Some(c), None) => record::shows(c),
        _ => false,
    }
}

pub(crate) struct Recording {
    inner: Arc<dyn PlatformTextSystem>,
    log: Log,
}

impl Recording {
    pub(crate) fn new(inner: Arc<dyn PlatformTextSystem>, log: Log) -> Self {
        Self { inner, log }
    }
}

impl PlatformTextSystem for Recording {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> anyhow::Result<()> {
        self.inner.add_fonts(fonts)
    }

    fn set_missing_glyph_sink(&self, sink: Option<Arc<dyn MissingGlyphSink>>) {
        self.inner.set_missing_glyph_sink(sink);
    }

    fn all_font_names(&self) -> Vec<String> {
        self.inner.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> anyhow::Result<FontId> {
        self.inner.font_id(descriptor)
    }

    fn prewarm_fonts(&self, font_ids: &[FontId]) {
        self.inner.prewarm_fonts(font_ids);
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.inner.font_metrics(font_id)
    }

    fn typographic_bounds(
        &self,
        font_id: FontId,
        glyph_id: GlyphId,
    ) -> anyhow::Result<Bounds<f32>> {
        self.inner.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> anyhow::Result<Size<f32>> {
        self.inner.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.inner.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> anyhow::Result<Bounds<DevicePixels>> {
        self.inner.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> anyhow::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.inner.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        if !text.trim().is_empty() {
            let mut shaped = self.log.lock().unwrap_or_else(PoisonError::into_inner);
            if shaped.seen.insert(text.to_owned()) {
                shaped.new.push(text.to_owned());
            }
        }
        self.inner.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.inner.recommended_rendering_mode(font_id, font_size)
    }

    fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
        self.inner.glyph_dilation_for_color(color)
    }
}
