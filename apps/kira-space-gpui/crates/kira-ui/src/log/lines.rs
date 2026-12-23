//! Log lines: one fixed-height row each over `uniform_list`, ANSI colour, level tint, search
//! highlight, gutter and timestamp, following the tail until the reader scrolls up.
//!
//! Gap against the web viewer: a line never wraps, since `uniform_list` needs one row height.
//! gpui-component's virtual list has no scroll-to-end or scroll mark either, so the list is gpui's.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, HighlightStyle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, SharedString, Styled as _, UniformListScrollHandle,
    Window, div, px, uniform_list,
};

use gpui_component::ActiveTheme as _;

use super::ansi::{AnsiColour, AnsiSegment, LogLevel, log_level_of, parse_ansi};
use super::follow::FollowTail;
use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};
use crate::widgets::button;

#[derive(Clone, Debug)]
pub struct LogLine {
    pub id: u64,
    pub text: SharedString,
    /// `stdout`, `stderr` or `event`.
    pub stream: SharedString,
    pub ts: Option<SharedString>,
}

impl LogLine {
    pub fn new(id: u64, stream: &str, line: impl Into<SharedString>) -> Self {
        Self {
            id,
            text: line.into(),
            stream: stream.to_owned().into(),
            ts: None,
        }
    }
}

struct LogState {
    scroll: UniformListScrollHandle,
    tail: FollowTail,
}

#[derive(IntoElement)]
pub struct LogLines {
    testid: SharedString,
    lines: Rc<Vec<LogLine>>,
    error: Option<SharedString>,
    truncated: Option<SharedString>,
    empty: SharedString,
    jump_label: SharedString,
    show_timestamps: bool,
    line_numbers: bool,
    levels: bool,
    line_height: Pixels,
    needle: SharedString,
}

/// A log of `lines`. `empty` is the line shown without any.
pub fn log_lines(
    testid: impl Into<SharedString>,
    lines: Vec<LogLine>,
    empty: impl Into<SharedString>,
) -> LogLines {
    LogLines {
        testid: testid.into(),
        lines: Rc::new(lines),
        error: None,
        truncated: None,
        empty: empty.into(),
        jump_label: "Jump to latest".into(),
        show_timestamps: false,
        line_numbers: false,
        levels: false,
        line_height: px(lengths::ROW_HEIGHT - lengths::S_3),
        needle: SharedString::default(),
    }
}

impl LogLines {
    /// The load error shown in place of the lines.
    #[must_use]
    pub fn error(mut self, message: impl Into<SharedString>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// The status line over the lines of a log whose older part was dropped.
    #[must_use]
    pub fn truncated(mut self, message: impl Into<SharedString>) -> Self {
        self.truncated = Some(message.into());
        self
    }

    #[must_use]
    pub fn jump_label(mut self, label: impl Into<SharedString>) -> Self {
        self.jump_label = label.into();
        self
    }

    #[must_use]
    pub fn timestamps(mut self, on: bool) -> Self {
        self.show_timestamps = on;
        self
    }

    #[must_use]
    pub fn line_numbers(mut self, on: bool) -> Self {
        self.line_numbers = on;
        self
    }

    /// Tints a line by the severity it states.
    #[must_use]
    pub fn levels(mut self, on: bool) -> Self {
        self.levels = on;
        self
    }

    #[must_use]
    pub fn line_height(mut self, height: Pixels) -> Self {
        self.line_height = height;
        self
    }

    #[must_use]
    pub fn needle(mut self, needle: impl Into<SharedString>) -> Self {
        self.needle = needle.into();
        self
    }
}

/// `--kira-search-match` is a colour-mix the token generator skips: the warn colour at 25%.
fn search_match() -> Hsla {
    Hsla {
        a: 0.25,
        ..colours::WARN.hsla()
    }
}

fn palette(index: u8) -> Hsla {
    match index {
        0 => colours::FG_SUBTLE,
        1 | 9 => colours::ERROR,
        2 | 10 => colours::OK,
        3 | 11 => colours::WARN,
        4 | 12 => colours::INFO,
        5 | 13 => colours::HUE_MAGENTA,
        6 | 14 => colours::HUE_TEAL,
        _ => colours::FG,
    }
    .hsla()
}

fn resolve(colour: AnsiColour) -> Hsla {
    match colour {
        AnsiColour::Palette(i) => palette(i),
        AnsiColour::Rgb(r, g, b) => {
            gpui::rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
        }
    }
}

fn line_colour(line: &LogLine, levels: bool) -> Hsla {
    let level = if levels {
        log_level_of(&line.text)
    } else {
        None
    };
    match (level, line.stream.as_ref()) {
        (Some(LogLevel::Error), _) | (None, "stderr") => colours::ERROR,
        (Some(LogLevel::Warn), _) => colours::WARN,
        (None, "event") => colours::FG_MUTED,
        _ => colours::FG,
    }
    .hsla()
}

/// Display string of `segments` with a style run per segment, cut again at each match of
/// `needle` (case-insensitive) so the match gets the search colour.
pub(crate) fn runs(
    segments: &[AnsiSegment],
    needle: &str,
) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let shown: String = segments.iter().map(|s| s.text.as_str()).collect();
    let mut cuts: Vec<Range<usize>> = Vec::new();
    if !needle.is_empty() {
        let (hay, pin) = (shown.to_lowercase(), needle.to_lowercase());
        // Lowercasing can change byte lengths; skip matching then rather than mis-slice.
        if hay.len() == shown.len() {
            cuts = hay
                .match_indices(&pin)
                .map(|(at, m)| at..at + m.len())
                .collect();
        }
    }
    let mut out = Vec::new();
    let mut at = 0;
    for seg in segments {
        let range = at..at + seg.text.len();
        at = range.end;
        let base = HighlightStyle {
            color: seg.fg.map(resolve),
            background_color: seg.bg.map(resolve),
            font_weight: seg.bold.then_some(FontWeight::BOLD),
            fade_out: seg.faint.then_some(0.4),
            ..HighlightStyle::default()
        };
        let mut from = range.start;
        let hits = cuts
            .iter()
            .filter(|c| c.start < range.end && c.end > range.start);
        for hit in hits {
            let (a, b) = (hit.start.max(range.start), hit.end.min(range.end));
            if a > from {
                out.push((from..a, base));
            }
            out.push((
                a..b,
                HighlightStyle {
                    background_color: Some(search_match()),
                    ..base
                },
            ));
            from = b;
        }
        if from < range.end {
            out.push((from..range.end, base));
        }
    }
    (shown, out)
}

impl RenderOnce for LogLines {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(self.testid.clone());
        let state = window.use_keyed_state(id.clone(), cx, |_, _| LogState {
            scroll: UniformListScrollHandle::new(),
            tail: FollowTail::default(),
        });
        let count = self.lines.len();
        // A log opens at its top, as on the web; the first layout then decides whether it follows.
        let (scroll, following, opening) = state.update(cx, |s, _| {
            let opening = s.tail.unseen() && count > 0;
            s.tail.observe(count, s.scroll.is_scrolled_to_end());
            if s.tail.following() && count > 0 && !opening {
                s.scroll.scroll_to_bottom();
            }
            (s.scroll.clone(), s.tail.following(), opening)
        });
        if opening {
            let again = state.clone();
            window.on_next_frame(move |_, cx| again.update(cx, |_, cx| cx.notify()));
        }
        let frame = div()
            .id(id)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .font_family(cx.theme().mono_font_family.clone())
            .text_scale(TextSize::Sm)
            .bg(colours::BG.hsla())
            .border_1()
            .edge()
            .radius_sm();
        let base = scroll.0.borrow().base_handle.clone();
        let testid = self.testid.clone();
        let body = if let Some(message) = self.error {
            div()
                .p(px(lengths::S_3))
                .text_color(colours::ERROR.hsla())
                .child(mark(format!("{testid}-error"), text(message)))
                .into_any_element()
        } else if count == 0 {
            div()
                .p(px(lengths::S_3))
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(self.empty))
                .into_any_element()
        } else {
            let (lines, needle) = (self.lines.clone(), self.needle.clone());
            let (stamps, numbers, levels) = (self.show_timestamps, self.line_numbers, self.levels);
            let (height, digits) = (self.line_height, count.to_string().len());
            let gutter = px(digits as f32 * lengths::T_SM * 0.62);
            let line_id = testid.clone();
            uniform_list(
                ElementId::Name(format!("{testid}-rows").into()),
                count,
                move |range, _, _| {
                    range
                        .map(|index| {
                            let line = &lines[index];
                            let plain = line.text.trim_end_matches('\n');
                            let (shown, styles) = runs(&parse_ansi(plain), &needle);
                            let mut row = div()
                                .h(height)
                                .flex()
                                .items_center()
                                .gap(px(lengths::S_3))
                                .px(px(lengths::S_3))
                                .whitespace_nowrap()
                                .text_color(line_colour(line, levels));
                            if numbers {
                                row = row.child(
                                    div()
                                        .w(gutter)
                                        .flex_none()
                                        .text_right()
                                        .text_color(colours::FG_SUBTLE.hsla())
                                        .child(text((index + 1).to_string())),
                                );
                            }
                            if let (true, Some(ts)) = (stamps, &line.ts) {
                                row = row.child(
                                    div()
                                        .flex_none()
                                        .text_color(colours::FG_MUTED.hsla())
                                        .child(text(ts.clone())),
                                );
                            }
                            mark(
                                format!("{line_id}-line"),
                                row.child(text(shown).highlights(styles)),
                            )
                            .data("stream", line.stream.clone())
                            .data("n", (index + 1).to_string())
                        })
                        .collect()
                },
            )
            .track_scroll(&scroll)
            .flex_1()
            .into_any_element()
        };
        let mut frame = frame;
        if let Some(message) = self.truncated {
            frame = frame.child(
                div()
                    .px(px(lengths::S_3))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(mark(format!("{testid}-truncated"), text(message))),
            );
        }
        frame = frame.child(body);
        if !following && count > 0 {
            let resume = state.clone();
            frame = frame.child(
                div()
                    .absolute()
                    .bottom(px(lengths::S_4))
                    .right(px(lengths::S_4))
                    .child(button(format!("{testid}-jump"), self.jump_label).on_click(
                        move |_, _, cx| {
                            resume.update(cx, |s, cx| {
                                s.tail.resume();
                                s.scroll.scroll_to_bottom();
                                cx.notify();
                            });
                        },
                    )),
            );
        }
        let watch = state.clone();
        mark(
            self.testid,
            frame.on_scroll(move |_, _, cx| {
                watch.update(cx, |s, cx| {
                    s.tail.observe(count, s.scroll.is_scrolled_to_end());
                    cx.notify();
                });
            }),
        )
        .scroll(&base)
        .flag("following", following)
    }
}
