//! A picture written as SVG. The only file that writes SVG syntax: every string from data is
//! escaped, and nothing in it can name a file or an address.

use std::fmt::Write as _;

use base64::Engine as _;
use gpui::{FontWeight, Hsla, Rgba, SharedString};
use kira_ui::scale::HAIRLINE;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub(super) fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x,
            y,
            w: w.max(0.0),
            h: h.max(0.0),
        }
    }

    pub(super) fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub(super) fn right(self) -> f32 {
        self.x + self.w
    }

    /// Drops `dx` from the left and the right, `dy` from the top and the bottom.
    pub(super) fn inset(self, dx: f32, dy: f32) -> Self {
        Self::new(
            self.x + dx,
            self.y + dy,
            self.w - 2.0 * dx,
            self.h - 2.0 * dy,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Font {
    pub mono: bool,
    pub size: f32,
    pub weight: FontWeight,
    pub italic: bool,
}

impl Font {
    pub(super) fn family(self) -> SharedString {
        if self.mono {
            kira_ui::controls::DATA_FONT.into()
        } else {
            "Inter".into()
        }
    }
}

/// `fill="#rrggbb"` under `name`, with its opacity when not opaque.
fn paint(out: &mut String, name: &str, colour: Hsla) {
    let rgba = Rgba::from(colour);
    let byte = |v: f32| (v * f32::from(u8::MAX)).round() as u8;
    write!(
        out,
        " {name}=\"#{:02x}{:02x}{:02x}\"",
        byte(rgba.r),
        byte(rgba.g),
        byte(rgba.b)
    )
    .ok();
    if rgba.a < 1.0 {
        write!(out, " {name}-opacity=\"{:.3}\"", rgba.a).ok();
    }
}

/// XML text, without the characters XML forbids.
fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
}

pub(super) struct Canvas {
    out: String,
    width: f32,
    height: f32,
    clips: u32,
}

impl Canvas {
    pub(super) fn new(width: f32, height: f32) -> Self {
        Self {
            out: String::new(),
            width,
            height,
            clips: 0,
        }
    }

    pub(super) fn rect(&mut self, at: Rect, colour: Hsla) {
        self.round(at, 0.0, colour);
    }

    pub(super) fn round(&mut self, at: Rect, radius: f32, colour: Hsla) {
        write!(
            self.out,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{radius}\"",
            at.x, at.y, at.w, at.h
        )
        .ok();
        paint(&mut self.out, "fill", colour);
        self.out.push_str("/>");
    }

    /// A one-pixel outline inside `at`.
    pub(super) fn outline(&mut self, at: Rect, radius: f32, colour: Hsla) {
        let at = at.inset(HAIRLINE / 2.0, HAIRLINE / 2.0);
        write!(
            self.out,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{radius}\" fill=\"none\"",
            at.x, at.y, at.w, at.h
        )
        .ok();
        paint(&mut self.out, "stroke", colour);
        self.out.push_str("/>");
    }

    /// One run of one line, from `x` on `baseline`.
    pub(super) fn text(&mut self, x: f32, baseline: f32, text: &str, font: Font, colour: Hsla) {
        if text.is_empty() {
            return;
        }
        write!(
            self.out,
            "<text xml:space=\"preserve\" x=\"{x}\" y=\"{baseline}\" font-family=\"{}\" \
             font-size=\"{}\" font-weight=\"{}\"",
            font.family(),
            font.size,
            font.weight.0
        )
        .ok();
        if font.italic {
            self.out.push_str(" font-style=\"italic\"");
        }
        paint(&mut self.out, "fill", colour);
        self.out.push('>');
        escape(&mut self.out, text);
        self.out.push_str("</text>");
    }

    /// The bytes of a picture, fitted whole into `at`. They travel inside the document.
    pub(super) fn picture(&mut self, at: Rect, mime: &str, bytes: &[u8]) {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        write!(
            self.out,
            "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"data:",
            at.x, at.y, at.w, at.h
        )
        .ok();
        escape(&mut self.out, mime);
        write!(self.out, ";base64,{data}\"/>").ok();
    }

    /// A codicon in `colour`.
    pub(super) fn icon(&mut self, at: Rect, name: &str, colour: Hsla) {
        let Some(svg) = kira_ui::icon::codicon(name) else {
            return;
        };
        let mut fill = String::new();
        paint(&mut fill, "fill", colour);
        let hex = fill.split('"').nth(1).unwrap_or_default();
        let inked = String::from_utf8_lossy(svg).replace("currentColor", hex);
        self.picture(at, "image/svg+xml", inked.as_bytes());
    }

    /// Cuts what follows to `at`, until `close_clip`.
    pub(super) fn open_clip(&mut self, at: Rect) {
        self.clips += 1;
        let id = self.clips;
        write!(
            self.out,
            "<clipPath id=\"c{id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>\
             <g clip-path=\"url(#c{id})\">",
            at.x, at.y, at.w, at.h
        )
        .ok();
    }

    pub(super) fn close_clip(&mut self) {
        self.out.push_str("</g>");
    }

    pub(super) fn finish(self) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
             viewBox=\"0 0 {w} {h}\">{body}</svg>",
            w = self.width,
            h = self.height,
            body = self.out
        )
    }
}

#[cfg(test)]
mod tests {
    use kira_ui::tokens::colours;

    use super::*;

    #[test]
    fn text_from_data_stays_text() {
        let mut canvas = Canvas::new(10.0, 10.0);
        let font = Font {
            mono: false,
            size: 12.0,
            weight: FontWeight::NORMAL,
            italic: false,
        };
        let hostile = "</text><image href=\"/etc/passwd\"/>\u{0}&";
        canvas.text(0.0, 8.0, hostile, font, colours::FG.hsla());
        canvas.picture(Rect::new(0.0, 0.0, 1.0, 1.0), "image/png\"/><x a=\"", b"p");
        let out = canvas.finish();
        assert_eq!(out.matches("<image").count(), 1);
        assert_eq!(out.matches("</text>").count(), 1);
        assert!(!out.contains("<x "));
        assert!(!out.contains('\u{0}'));
    }
}
