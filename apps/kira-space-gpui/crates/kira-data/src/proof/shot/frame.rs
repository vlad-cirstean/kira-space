//! The picture of the proof pane: the same parts in the same box, stacked as the window stacks
//! them, the shown step's result taking the rest.

use std::ops::Range;
use std::sync::Arc;

use gpui::{FontWeight, Hsla, SvgRenderer, TextSystem};
use kira_i18n::Translator;
use kira_i18n::format::Locale;
use kira_ui::scale::Leading;
use kira_ui::scale::{
    BODY_LINE, CHIP_MAX_W, GUTTER_DIGITS, GUTTER_GAP, HAIRLINE, INSET_PAD_X, PREVIEW_BOX_H,
    TAB_GLYPH,
};
use kira_ui::style::TextSize;
use kira_ui::tokens::{colours, lengths};
use kira_ui::{IconSize, Space};
use kira_wire::proof::{StepDetail, ViewState};

use super::super::step::DocsOpen;
use super::canvas::{Canvas, Font, Rect};
use super::result;
use super::words::{Measure, split_runs};

/// Padding of the read-only editor and the line it draws.
const QUERY_PAD: f32 = lengths::S_4;
const QUERY_LINE: Leading = Leading::L18;

/// The colours of a text by byte range.
pub(super) type Inks = Vec<(Range<usize>, Hsla)>;

pub(super) struct Query {
    /// Tabs already expanded, and no longer than the box can show.
    pub text: String,
    pub inks: Inks,
    pub height: f32,
    pub scroll: f32,
}

/// The value panel under the step, when a cell of it is shown.
pub(super) struct Dock {
    pub height: f32,
    pub target: String,
    pub data_type: String,
    /// The value's size, or what stands for NULL.
    pub status: String,
    pub format: String,
    /// `None` for NULL.
    pub value: Option<String>,
}

pub(super) struct Step {
    pub detail: StepDetail,
    pub saved: ViewState,
    pub query: Option<Query>,
    pub dock: Option<Dock>,
    /// `None` draws every document and field open, as a tab does when it mounts.
    pub docs: Option<DocsOpen>,
}

pub(super) struct Tab {
    pub label: String,
    pub icon: &'static str,
}

/// Everything the picture is drawn from, taken from the window on the main thread.
pub(super) struct Shot {
    pub size: (f32, f32),
    /// The theme's text size.
    pub text_size: f32,
    pub locale: Locale,
    /// The strip that says the proof changed or is gone.
    pub stale: Option<String>,
    pub summary: String,
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// The words of a step that could not be read.
    pub step: Result<Step, String>,
}

/// An icon's side.
pub(super) fn side(size: IconSize) -> f32 {
    f32::from(size.px())
}

/// What drawing a part needs.
pub(super) struct Pen {
    pub canvas: Canvas,
    pub measure: Measure,
    pub words: Translator,
    pub size: f32,
    pub svg: SvgRenderer,
}

impl Pen {
    pub(super) fn font(&self, size: f32) -> Font {
        Font {
            mono: false,
            size,
            weight: FontWeight::NORMAL,
            italic: false,
        }
    }

    pub(super) fn mono(&self, size: f32) -> Font {
        Font {
            mono: true,
            ..self.font(size)
        }
    }

    /// Draws `text` wrapped from `top`, only the lines inside `clip`; returns its whole height.
    pub(super) fn wrapped(
        &mut self,
        clip: Rect,
        (x, top, width): (f32, f32, f32),
        text: &str,
        inks: &[(Range<usize>, Hsla)],
        (font, height, colour): (Font, f32, Hsla),
    ) -> f32 {
        let mut y = top;
        let mut from = 0;
        for source in text.split('\n') {
            // Past the box nothing is measured, so cost follows the box.
            if y >= clip.bottom() {
                break;
            }
            for part in self.measure.wrap(source, font, width) {
                if y + height > clip.y && y < clip.bottom() {
                    let line = from + part.start..from + part.end;
                    let mut at = x;
                    for (run, ink) in split_runs(inks, line, colour) {
                        let shown = &text[run];
                        let base = self.measure.baseline(y, height, font);
                        self.canvas.text(at, base, shown, font, ink);
                        at += self.measure.width(shown, font);
                    }
                }
                y += height;
            }
            from += source.len() + 1;
        }
        y - top
    }

    /// Code as the read-only editor shows it: its line numbers, then the wrapped text.
    fn numbered(
        &mut self,
        clip: Rect,
        top: f32,
        text: &str,
        inks: &[(Range<usize>, Hsla)],
        colour: Hsla,
    ) {
        let font = self.mono(self.size);
        // The editor's gutter is five digits wide.
        let edge = GUTTER_DIGITS * self.measure.width("0", font);
        let x = clip.x + edge + GUTTER_GAP;
        let width = clip.right() - x - QUERY_PAD;
        let mut y = top;
        let mut from = 0;
        for (index, source) in text.split('\n').enumerate() {
            if y >= clip.bottom() {
                break;
            }
            if y + f32::from(QUERY_LINE.px()) > clip.y {
                let number = (index + 1).to_string();
                let left = clip.x + edge - self.measure.width(&number, font);
                let ink = colours::FG_MUTED.hsla();
                self.line((left, y, f32::from(QUERY_LINE.px())), &number, font, ink);
            }
            let inks = inks
                .iter()
                .filter(|(range, _)| range.end > from && range.start < from + source.len())
                .map(|(range, ink)| {
                    let start = range.start.saturating_sub(from);
                    (start..(range.end - from).min(source.len()), *ink)
                })
                .collect::<Vec<_>>();
            y += self.wrapped(
                clip,
                (x, y, width),
                source,
                &inks,
                (font, f32::from(QUERY_LINE.px()), colour),
            );
            from += source.len() + 1;
        }
    }

    pub(super) fn line(
        &mut self,
        at: (f32, f32, f32),
        text: &str,
        font: Font,
        colour: Hsla,
    ) -> f32 {
        self.measure
            .line(&mut self.canvas, at, text, font, colour, f32::MAX)
    }

    /// A small pill of words; returns its width.
    pub(super) fn badge(&mut self, x: f32, middle: f32, text: &str, mono: bool) -> f32 {
        let font = Font {
            mono,
            ..self.font(TextSize::Sm.size().into())
        };
        let height = lengths::CONTROL_H_SM;
        let width = self.measure.width(text, font) + 2.0 * lengths::S_2;
        let at = Rect::new(x, middle - height / 2.0, width, height);
        self.canvas
            .round(at, lengths::RADIUS_SM, colours::BG_INPUT.hsla());
        let box_ = (x + lengths::S_2, at.y, height);
        self.line(box_, text, font, colours::FG_MUTED.hsla());
        width
    }

    /// A centred glyph and words, as the window's empty and failed states.
    pub(super) fn state(&mut self, at: Rect, glyph: &str, words: &str) {
        let font = self.font(self.size);
        let middle = at.y + at.h / 2.0;
        let side = side(IconSize::Lg);
        let over = middle - side - lengths::S_2;
        let icon = Rect::new(at.x + (at.w - side) / 2.0, over, side, side);
        self.canvas.icon(icon, glyph, colours::FG_MUTED.hsla());
        let width = self.measure.width(words, font).min(at.w);
        let x = at.x + (at.w - width) / 2.0;
        let height = self.size * BODY_LINE;
        self.line(
            (x, middle + lengths::S_2, height),
            words,
            font,
            colours::FG_MUTED.hsla(),
        );
    }

    fn summary(&mut self, width: f32, top: f32, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let font = self.font(self.size);
        let height = self.size * BODY_LINE;
        let pad = (f32::from(Space::S5.px()), f32::from(Space::S4.px()));
        let inner = width - 2.0 * pad.0;
        let lines: usize = text
            .split('\n')
            .take((PREVIEW_BOX_H / height).ceil() as usize)
            .map(|line| self.measure.wrap(line, font, inner).len())
            .sum();
        let all = (lines as f32 * height + 2.0 * pad.1).min(PREVIEW_BOX_H);
        let clip = Rect::new(0.0, top, width, all);
        let text = super::words::expand_tabs(text);
        self.clipped(clip, |pen| {
            pen.wrapped(
                clip,
                (pad.0, top + pad.1, inner),
                &text,
                &[],
                (font, height, colours::FG.hsla()),
            );
        });
        all
    }

    /// Whatever `draw` draws, cut to `at`.
    pub(super) fn clipped(&mut self, at: Rect, draw: impl FnOnce(&mut Self)) {
        self.canvas.open_clip(at);
        draw(self);
        self.canvas.close_clip();
    }

    fn tabs(&mut self, width: f32, top: f32, tabs: &[Tab], active: usize) -> f32 {
        let height = lengths::TABBAR_H;
        let chip = lengths::CONTROL_H_LG;
        self.canvas.rect(
            Rect::new(0.0, top, width, height),
            colours::BG_CHROME.hsla(),
        );
        let font = self.font(TextSize::Md.size().into());
        let y = top + (height - chip) / 2.0;
        let mut x = lengths::S_2;
        self.clipped(Rect::new(0.0, top, width, height), |pen| {
            for (index, tab) in tabs.iter().enumerate() {
                if x >= width {
                    break;
                }
                let frame = 2.0 * (lengths::S_3 + HAIRLINE) + TAB_GLYPH + lengths::S_2;
                let label = pen.measure.width(&tab.label, font).min(CHIP_MAX_W - frame);
                let on = index == active;
                let ink = if on { colours::FG } else { colours::FG_MUTED }.hsla();
                if on {
                    let at = Rect::new(x, y, label + frame, chip);
                    pen.canvas
                        .round(at, lengths::RADIUS_SM, colours::BG_ELEVATED.hsla());
                }
                let left = x + lengths::S_3 + HAIRLINE;
                let glyph = Rect::new(left, y + (chip - TAB_GLYPH) / 2.0, TAB_GLYPH, TAB_GLYPH);
                pen.canvas.icon(glyph, tab.icon, ink);
                let at = (left + TAB_GLYPH + lengths::S_2, y, chip);
                pen.measure.line(
                    &mut pen.canvas,
                    at,
                    &tab.label,
                    font,
                    ink,
                    label + HAIRLINE / 2.0,
                );
                x += label + frame + lengths::S_1;
            }
        });
        height
    }

    /// The step's header and query; returns their height.
    fn head(&mut self, width: f32, top: f32, step: &Step) -> f32 {
        let pad_x = f32::from(Space::S5.px());
        let pad_y = f32::from(Space::S4.px());
        let gap = f32::from(Space::S4.px());
        let line = lengths::CONTROL_H_LG;
        let detail = &step.detail;
        let mark = side(IconSize::Md);
        let icon = Rect::new(pad_x, top + pad_y + (line - mark) / 2.0, mark, mark);
        self.canvas.icon(
            icon,
            super::super::step::step_icon(&detail.view),
            colours::FG_MUTED.hsla(),
        );
        let badge_font = self.font(TextSize::Sm.size().into());
        let badge = self.measure.width(&detail.source, badge_font) + 2.0 * lengths::S_2;
        let x = pad_x + mark + gap;
        let room = width - x - gap - badge - pad_x;
        let title = Font {
            weight: FontWeight::MEDIUM,
            ..self.font(TextSize::Lg.size().into())
        };
        let title_line = title.size * BODY_LINE;
        let lines = self.measure.wrap(&detail.description, title, room).len() as f32;
        let height = (lines * title_line).max(line);
        let clip = Rect::new(x, top, room, pad_y + height);
        self.wrapped(
            clip,
            (x, top + pad_y + (height - lines * title_line) / 2.0, room),
            &detail.description,
            &[],
            (title, title_line, colours::FG.hsla()),
        );
        self.badge(
            width - pad_x - badge,
            top + pad_y + line / 2.0,
            &detail.source,
            false,
        );
        let mut all = height + 2.0 * pad_y;
        if let Some(query) = &step.query {
            let at = Rect::new(0.0, top + all, width, query.height);
            let text_top = at.y + QUERY_PAD - query.scroll;
            self.clipped(at, |pen| {
                pen.numbered(at, text_top, &query.text, &query.inks, colours::FG.hsla());
            });
            all += query.height;
        }
        all
    }

    fn dock(&mut self, at: Rect, dock: &Dock) {
        let row = lengths::ROW_HEIGHT;
        self.canvas.rect(at, colours::BG.hsla());
        self.canvas.rect(
            Rect::new(at.x, at.y, at.w, HAIRLINE),
            colours::BORDER.hsla(),
        );
        let pad = f32::from(Space::S4.px());
        let font = self.font(self.size);
        let middle = at.y + row / 2.0;
        let mark = side(IconSize::Md);
        let glyph = Rect::new(at.x + pad, middle - mark / 2.0, mark, mark);
        self.canvas.icon(glyph, "symbol-string", colours::FG.hsla());
        let gap = f32::from(Space::S3.px());
        let mut x = glyph.right() + gap;
        x += self.line((x, at.y, row), &dock.target, font, colours::FG.hsla()) + gap;
        x += self.badge(x, middle, &dock.data_type, true) + gap;
        x += self.badge(x, middle, &dock.status, false) + gap;
        let words = self.measure.width(&dock.format, font);
        let field = Rect::new(
            x,
            middle - lengths::CONTROL_H_SM / 2.0 - HAIRLINE,
            words + 2.0 * pad + mark,
            lengths::CONTROL_H_SM + 2.0 * HAIRLINE,
        );
        self.canvas
            .outline(field, lengths::RADIUS_SM, colours::BORDER.hsla());
        self.line(
            (x + pad, field.y, field.h),
            &dock.format,
            font,
            colours::FG.hsla(),
        );
        let small = side(IconSize::Xs);
        let chevron = Rect::new(x + pad + words + gap, middle - small / 2.0, small, small);
        self.canvas
            .icon(chevron, "chevron-down", colours::FG.hsla());
        for (from_right, name) in ["close", "search"].into_iter().enumerate() {
            let left = at.right() - (from_right + 1) as f32 * lengths::CONTROL_H_LG;
            let icon = Rect::new(left + lengths::S_2, middle - mark / 2.0, mark, mark);
            self.canvas.icon(icon, name, colours::FG_MUTED.hsla());
        }
        let body = Rect::new(at.x, at.y + row, at.w, at.h - row);
        let (text, ink) = match &dock.value {
            Some(value) => (super::words::expand_tabs(value), colours::FG),
            None => ("NULL".to_owned(), colours::FG_SUBTLE),
        };
        self.clipped(body, |pen| {
            pen.numbered(body, body.y + pad, &text, &[], ink.hsla());
        });
    }
}

/// The picture of the pane as SVG, in the window's logical pixels.
pub(super) fn draw(shot: &Shot, system: Arc<TextSystem>, svg: SvgRenderer) -> String {
    let (width, height) = shot.size;
    let mut pen = Pen {
        canvas: Canvas::new(width, height),
        measure: Measure::new(system),
        words: Translator::new(shot.locale.clone()),
        size: shot.text_size,
        svg,
    };
    pen.canvas
        .rect(Rect::new(0.0, 0.0, width, height), colours::BG.hsla());
    let mut y = 0.0;
    if let Some(stale) = &shot.stale {
        let pad = f32::from(Space::S4.px());
        let strip = shot.text_size * BODY_LINE + 2.0 * pad;
        let mut fill = colours::WARN.hsla();
        fill.a *= kira_ui::controls::TINT;
        pen.canvas.rect(Rect::new(0.0, y, width, strip), fill);
        let font = pen.font(shot.text_size);
        let mark = side(IconSize::Md);
        let glyph = Rect::new(INSET_PAD_X, y + (strip - mark) / 2.0, mark, mark);
        pen.canvas.icon(glyph, "warning", colours::WARN.hsla());
        let at = (glyph.right() + pad, y, strip);
        pen.line(at, stale, font, colours::WARN_TEXT.hsla());
        y += strip;
    }
    y += pen.summary(width, y, &shot.summary);
    y += pen.tabs(width, y, &shot.tabs, shot.active);
    match &shot.step {
        Err(words) => pen.state(Rect::new(0.0, y, width, height - y), "warning", words),
        Ok(step) => {
            y += pen.head(width, y, step);
            let docked = step.dock.as_ref().map_or(0.0, |d| d.height);
            let at = Rect::new(0.0, y, width, height - y - docked);
            pen.clipped(at, |pen| result::draw(pen, at, step));
            if let Some(dock) = &step.dock {
                pen.dock(Rect::new(0.0, at.bottom(), width, docked), dock);
            }
        }
    }
    pen.canvas.finish()
}

// The copied screenshot is drawn again from the window's state, not read off the screen, so what
// it shows is asserted on the drawing.
#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use kira_i18n::format::system_locale;
    use serde_json::{Value, json};

    use super::*;

    fn step(view: &str, data: Value, saved: Value, dock: Option<Dock>) -> Step {
        let detail = json!({
            "ordinal": 1, "id": "s1", "description": "Orders before", "language": "sql",
            "source": "postgres", "view": view, "bytes": 1, "diff": "", "originOrdinal": null,
            "query": "", "data": data,
        });
        Step {
            detail: serde_json::from_value(detail).expect("step"),
            saved: serde_json::from_value(saved).expect("view state"),
            query: None,
            dock,
            docs: None,
        }
    }

    fn table() -> Value {
        let columns: Vec<Value> = (0..12)
            .map(|c| json!({ "name": format!("column_{c}"), "type": "text" }))
            .collect();
        let rows: Vec<Vec<String>> = (1..=160)
            .map(|r| (0..12).map(|c| format!("value {r}.{c}")).collect())
            .collect();
        json!({ "columns": columns, "rows": rows })
    }

    fn state(top: f64, left: f64, selection: Value) -> Value {
        json!({
            "queryScrollTop": 0.0, "resultScrollTop": top, "resultScrollLeft": left,
            "selection": selection, "selectedRow": null, "expanded": [], "columnWidths": {},
        })
    }

    fn drawn(step: Step, cx: &mut TestAppContext) -> String {
        let (system, svg) = cx.update(|cx| (cx.text_system().clone(), cx.svg_renderer()));
        let shot = Shot {
            size: (900.0, 600.0),
            text_size: 13.0,
            locale: system_locale(),
            stale: None,
            summary: String::new(),
            tabs: vec![Tab {
                label: "#1 Orders before".into(),
                icon: "table",
            }],
            active: 0,
            step: Ok(step),
        };
        draw(&shot, system, svg)
    }

    fn fill(colour: Hsla) -> String {
        let mut probe = Canvas::new(1.0, 1.0);
        probe.rect(Rect::new(0.0, 0.0, 1.0, 1.0), colour);
        let svg = probe.finish();
        let from = svg.find("rx=\"0\"").expect("rect") + "rx=\"0\"".len();
        svg[from..from + svg[from..].find("/>").expect("end")].to_owned()
    }

    #[gpui::test]
    fn the_scroll_and_the_selected_cell_are_drawn(cx: &mut TestAppContext) {
        let selection = json!({ "kind": "cell", "row": 40, "col": 3 });
        let svg = drawn(
            step("table", table(), state(900.0, 220.0, selection), None),
            cx,
        );
        assert!(svg.contains(">value 41.3<"));
        assert!(
            !svg.contains(">value 1.3<"),
            "the rows above are scrolled off"
        );
        assert!(
            !svg.contains(">value 41.0<"),
            "the first column is scrolled off"
        );
        assert_eq!(svg.matches(&fill(colours::SELECT.hsla())).count(), 1);
    }

    #[gpui::test]
    fn an_open_cell_editor_is_drawn_under_the_result(cx: &mut TestAppContext) {
        let dock = Dock {
            height: 160.0,
            target: ".column_1, row 1".into(),
            data_type: "text".into(),
            status: "9 B".into(),
            format: "Text".into(),
            value: Some("docked value".into()),
        };
        let svg = drawn(
            step("table", table(), state(0.0, 0.0, Value::Null), Some(dock)),
            cx,
        );
        assert!(svg.contains(">.column_1, row 1<"));
        assert!(svg.contains(">docked value<"));
        assert!(svg.contains(">value 1.1<"));
    }

    #[gpui::test]
    fn a_markdown_step_is_drawn_with_its_table(cx: &mut TestAppContext) {
        let data = json!({ "text": "# Queue\n\n| name |\n| --- |\n| worker |\n" });
        let svg = drawn(
            step("markdown", data, state(0.0, 0.0, Value::Null), None),
            cx,
        );
        assert!(svg.contains(">Queue<"));
        assert!(svg.contains(">name<"));
        assert!(svg.contains(">worker<"));
    }
}
