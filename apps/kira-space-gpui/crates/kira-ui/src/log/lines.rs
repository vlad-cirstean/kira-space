//! Log lines: ANSI colour, level tint, search highlight, gutter and timestamp, following the tail
//! until the reader scrolls up. A click picks a line, Shift+click a range, and the copy keys copy
//! them.
//!
//! Unwrapped lines are one fixed height over `uniform_list` and scroll sideways; `wrap` draws them
//! over gpui's `list`, which measures each row. gpui-component's virtual list has neither a
//! scroll-to-end nor a scroll mark, so both lists are gpui's.

use crate::ThumbsOf as _;
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClipboardItem, ElementId, Entity, FocusHandle, FontWeight, HighlightStyle,
    Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, ListAlignment,
    ListHorizontalSizingBehavior, ListOffset, ListState, MouseButton, ParentElement as _, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _,
    UniformListScrollHandle, Window, div, list, px, uniform_list,
};

use gpui::FollowMode;
use gpui_component::ActiveTheme as _;

use super::ansi::{AnsiColour, AnsiSegment, LogLevel, log_level_of, parse_ansi};
use super::follow::FollowTail;
use crate::controls::{ButtonVariant, action_button};
use crate::mark::{mark, text};
use crate::scale::RELAXED_LINE;
use crate::style::{KiraStyle as _, TextSize, search_match};
use crate::tokens::{colours, lengths};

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
        let mut text: SharedString = line.into();
        // A chunk ends with its newline; the row is the line without it.
        if let Some(line) = text.strip_suffix('\n') {
            text = line.to_owned().into();
        }
        Self {
            id,
            text,
            stream: stream.to_owned().into(),
            ts: None,
        }
    }
}

/// Past this many lines a wrapped log measures only what it draws.
const MEASURED_LINES: usize = 5_000;

type OnFollow = Rc<dyn Fn(bool, &mut Window, &mut App)>;

struct LogState {
    scroll: UniformListScrollHandle,
    tail: FollowTail,
    focus: FocusHandle,
    /// The picked lines, by id: where the pick began and where it ends.
    picked: Option<(u64, u64)>,
    /// The line the held button went down on: moving over other lines picks up to them.
    dragging: Option<u64>,
    wrapped: Option<Wrapped>,
    /// The widest line of the lines it was found in.
    widest: Option<(Rc<Vec<LogLine>>, usize)>,
}

/// The wrapped list, the lines it holds and whether it measures all of them.
struct Wrapped {
    list: ListState,
    lines: Rc<Vec<LogLine>>,
    measured: bool,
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
    wrap: bool,
    follow: Option<bool>,
    on_follow: Option<OnFollow>,
    line_height: Pixels,
    needle: SharedString,
    flush: bool,
    fit: Option<Pixels>,
}

/// A log of `lines`. `empty` is the line shown without any, `jump_label` the button that returns to
/// the newest line.
///
/// Pass lines as a shared `Rc` that changes only when they do.
pub fn log_lines(
    testid: impl Into<SharedString>,
    lines: impl Into<Rc<Vec<LogLine>>>,
    empty: impl Into<SharedString>,
    jump_label: impl Into<SharedString>,
) -> LogLines {
    LogLines {
        testid: testid.into(),
        lines: lines.into(),
        error: None,
        truncated: None,
        empty: empty.into(),
        jump_label: jump_label.into(),
        show_timestamps: false,
        line_numbers: false,
        levels: false,
        wrap: false,
        follow: None,
        on_follow: None,
        line_height: px(
            (lengths::ROW_HEIGHT - lengths::S_3).max(f32::from(TextSize::Sm.size()) * RELAXED_LINE)
        ),
        needle: SharedString::default(),
        flush: false,
        fit: None,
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

    /// Breaks a long line instead of scrolling sideways to its end.
    #[must_use]
    pub fn wrap(mut self, on: bool) -> Self {
        self.wrap = on;
        self
    }

    /// The host owns whether the log follows its newest line, and hears of a change through
    /// `on_follow_change`.
    #[must_use]
    pub fn follow(mut self, follow: bool) -> Self {
        self.follow = Some(follow);
        self
    }

    #[must_use]
    pub fn on_follow_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_follow = Some(Rc::new(f));
        self
    }

    #[must_use]
    pub fn line_height(mut self, height: Pixels) -> Self {
        self.line_height = height;
        self
    }

    /// Fills its pane: no rounded corners.
    #[must_use]
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    /// As tall as its lines, up to `max`, rather than filling its parent. Wrapped logs only.
    #[must_use]
    pub fn fit(mut self, max: Pixels) -> Self {
        self.fit = Some(max);
        self
    }

    #[must_use]
    pub fn needle(mut self, needle: impl Into<SharedString>) -> Self {
        self.needle = needle.into();
        self
    }
}

/// The sixteen colours the web's ANSI parser names, normal then bright.
const PALETTE: [u32; 16] = [
    0x000000, 0xbb0000, 0x00bb00, 0xbbbb00, 0x0000bb, 0xbb00bb, 0x00bbbb, 0xffffff, 0x555555,
    0xff5555, 0x00ff00, 0xffff55, 0x5555ff, 0xff55ff, 0x55ffff, 0xffffff,
];

fn resolve(colour: AnsiColour) -> Hsla {
    match colour {
        AnsiColour::Palette(i) => gpui::rgb(PALETTE[usize::from(i) % PALETTE.len()]).into(),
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

/// The text of a line without its escapes.
fn plain(line: &LogLine) -> String {
    parse_ansi(line.text.trim_end_matches('\n'))
        .into_iter()
        .map(|segment| segment.text)
        .collect()
}

/// The index of the line that draws widest.
fn widest(lines: &[LogLine]) -> usize {
    let width = |line: &LogLine| {
        let text = if line.text.contains('\u{1b}') {
            plain(line).chars().count()
        } else {
            line.text.chars().count()
        };
        text + line.ts.as_ref().map_or(0, |ts| ts.len())
    };
    (0..lines.len())
        .max_by_key(|&at| width(&lines[at]))
        .unwrap_or(0)
}

/// The rows between the two picked ids, whichever came first.
fn picked_range(lines: &[LogLine], picked: Option<(u64, u64)>) -> Option<Range<usize>> {
    let (from, to) = picked?;
    let at = |id| lines.iter().position(|line| line.id == id);
    let (from, to) = (at(from)?, at(to)?);
    Some(from.min(to)..from.max(to) + 1)
}

/// What one row is drawn from.
#[derive(Clone)]
struct Rows {
    line_id: SharedString,
    lines: Rc<Vec<LogLine>>,
    needle: SharedString,
    stamps: bool,
    numbers: bool,
    levels: bool,
    wrap: bool,
    height: Pixels,
    gutter: Pixels,
    picked: Option<Range<usize>>,
    state: Entity<LogState>,
}

impl Rows {
    fn row(&self, index: usize) -> AnyElement {
        let line = &self.lines[index];
        let body = line.text.trim_end_matches('\n');
        let segments = parse_ansi(body);
        let (shown, styles) = runs(&segments, &self.needle);
        // A line with escapes shows each of its segments, as the web's spans do.
        let mut spans = Vec::new();
        if body.contains('\u{1b}') {
            let mut at = 0;
            for segment in &segments {
                spans.push(at..at + segment.text.len());
                at += segment.text.len();
            }
        }
        let (state, id) = (self.state.clone(), line.id);
        let (down, over) = (self.state.clone(), self.state.clone());
        let (up, out) = (self.state.clone(), self.state.clone());
        let mut row = div()
            .id(("log-row", index))
            .flex()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .text_color(line_colour(line, self.levels))
            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                let start = (!event.modifiers.shift).then_some(id);
                down.update(cx, |s, _| s.dragging = start);
            })
            .on_mouse_move(move |event, window, cx| {
                if !event.dragging() {
                    return;
                }
                over.update(cx, |s, cx| {
                    let Some(from) = s.dragging else { return };
                    if from != id || s.picked.is_some_and(|(at, _)| at == from) {
                        s.picked = Some((from, id));
                        s.focus.focus(window, cx);
                        cx.notify();
                    }
                });
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                up.update(cx, |s, _| s.dragging = None);
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                out.update(cx, |s, _| s.dragging = None);
            })
            .on_click(move |event, window, cx| {
                let extend = event.modifiers().shift;
                state.update(cx, |s, cx| {
                    let anchor = s.picked.filter(|_| extend).map_or(id, |(from, _)| from);
                    s.picked = Some((anchor, id));
                    s.focus.focus(window, cx);
                    cx.notify();
                });
            });
        row = if self.wrap {
            row.w_full().min_h(self.height).items_start()
        } else {
            row.h(self.height).items_center().whitespace_nowrap()
        };
        if self.picked.as_ref().is_some_and(|r| r.contains(&index)) {
            row = row.bg(colours::SELECT.hsla());
        }
        if self.numbers {
            row = row.child(
                div()
                    .w(self.gutter)
                    .flex_none()
                    .text_right()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text((index + 1).to_string())),
            );
        }
        if let (true, Some(ts)) = (self.stamps, &line.ts) {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(ts.clone())),
            );
        }
        // A list shapes rows it does not paint, to size itself.
        #[cfg(feature = "record")]
        {
            crate::mark::record::note(&shown);
            crate::mark::record::note(&(index + 1).to_string());
            if let Some(ts) = &line.ts {
                crate::mark::record::note(ts);
            }
        }
        let hits = styles
            .iter()
            .filter(|(_, style)| style.background_color == Some(search_match()))
            .map(|(range, _)| range.clone())
            .collect();
        let content = text(shown)
            .highlights(styles)
            .mark_ranges("text-mark", hits)
            .mark_ranges("ansi-span", spans);
        row = if self.wrap {
            row.child(div().flex_1().min_w_0().child(content))
        } else {
            row.child(content)
        };
        mark(format!("{}-line", self.line_id), row)
            .data("stream", line.stream.clone())
            .data("index", index.to_string())
            .data("n", (index + 1).to_string())
            .into_any_element()
    }

    /// The clipboard text of the picked rows.
    fn copy_text(&self, range: Range<usize>) -> String {
        let lines: Vec<String> = self.lines[range]
            .iter()
            .map(|line| match (self.stamps, &line.ts) {
                (true, Some(ts)) => format!("{ts} {}", plain(line)),
                _ => plain(line),
            })
            .collect();
        lines.join("\n")
    }
}

/// Copy, pick all and drop the pick.
fn keys(rows: Rows) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) {
    move |event, _, cx| {
        let stroke = &event.keystroke;
        let picked = rows.state.read(cx).picked;
        match stroke.key.as_str() {
            "c" if stroke.modifiers.secondary(cx) => {
                let Some(range) = picked_range(&rows.lines, picked) else {
                    return;
                };
                cx.write_to_clipboard(ClipboardItem::new_string(rows.copy_text(range)));
            }
            "a" if stroke.modifiers.secondary(cx) => {
                let (Some(first), Some(last)) = (rows.lines.first(), rows.lines.last()) else {
                    return;
                };
                let all = (first.id, last.id);
                rows.state.update(cx, |s, cx| {
                    s.picked = Some(all);
                    cx.notify();
                });
            }
            "escape" if picked.is_some() => rows.state.update(cx, |s, cx| {
                s.picked = None;
                cx.notify();
            }),
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// Brings the wrapped list up to `lines`: rows dropped from the top and added at the end keep the
/// reader's place, anything else starts over.
fn splice(list: &ListState, held: &[LogLine], lines: &[LogLine]) {
    let dropped = lines.first().map_or(held.len(), |first| {
        held.iter()
            .position(|line| line.id == first.id)
            .unwrap_or(held.len())
    });
    let kept = held.len() - dropped;
    let same = kept <= lines.len() && held[dropped..].iter().zip(lines).all(|(a, b)| a.id == b.id);
    if same {
        list.splice(0..dropped, 0);
        list.splice(kept..kept, lines.len() - kept);
    } else {
        list.reset(lines.len());
    }
}

/// A list over `count` lines. Unmeasured lines have no height, so the scroll's end would fall
/// short; past [`MEASURED_LINES`], measuring every line at a new width costs more than that.
fn wrapped_state(count: usize) -> (ListState, bool) {
    let list = ListState::new(0, ListAlignment::Top, px(200.0));
    let measured = count <= MEASURED_LINES;
    let list = match measured {
        true => list.measure_all(),
        false => list,
    };
    list.set_follow_mode(FollowMode::Tail);
    list.splice(0..0, count);
    (list, measured)
}

impl Wrapped {
    /// Takes in new `lines`. A list cannot stop measuring all, so passing the cap starts a new one
    /// at the same place.
    fn update(&mut self, lines: Rc<Vec<LogLine>>) {
        splice(&self.list, &self.lines, &lines);
        if lines.len() <= MEASURED_LINES {
            // Asked again, so the lines just added are measured too.
            let _ = self.list.clone().measure_all();
            self.measured = true;
        } else if self.measured {
            let (list, measured) = wrapped_state(lines.len());
            if !self.list.is_following_tail() {
                list.scroll_to(self.list.logical_scroll_top());
            }
            (self.list, self.measured) = (list, measured);
        }
        self.lines = lines;
    }
}

/// Where the follow rule of an unwrapped log stands before a draw.
struct Tail {
    following: bool,
    /// The first draw of a log that has lines: it opens at its top.
    opening: bool,
}

impl LogLines {
    fn tail(&self, state: &Entity<LogState>, cx: &mut App) -> Tail {
        let count = self.lines.len();
        let follow = self.follow;
        state.update(cx, |s, _| {
            let opening = follow.is_none() && s.tail.unseen() && count > 0;
            match follow {
                Some(on) => s.tail.set(on, count),
                None => s.tail.observe(count, s.scroll.is_scrolled_to_end()),
            }
            let following = s.tail.following();
            if following && count > 0 && !opening {
                s.scroll.scroll_to_bottom();
            }
            Tail { following, opening }
        })
    }

    fn wrapped_list(&self, state: &Entity<LogState>, cx: &mut App) -> ListState {
        let (lines, follow) = (self.lines.clone(), self.follow);
        let list = state.update(cx, |s, _| match &mut s.wrapped {
            Some(held) => {
                if !Rc::ptr_eq(&held.lines, &lines) {
                    held.update(lines);
                }
                held.list.clone()
            }
            None => {
                let (list, measured) = wrapped_state(lines.len());
                if follow.is_none() && !lines.is_empty() {
                    list.scroll_to(ListOffset::default());
                }
                s.wrapped = Some(Wrapped {
                    list: list.clone(),
                    lines,
                    measured,
                });
                list
            }
        });
        match follow {
            Some(true) if !list.is_following_tail() => list.set_follow_mode(FollowMode::Tail),
            Some(false) => list.pause_following_tail(),
            _ => {}
        }
        list
    }
}

impl RenderOnce for LogLines {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(self.testid.clone());
        let state = window.use_keyed_state(id.clone(), cx, |_, cx| LogState {
            scroll: UniformListScrollHandle::new(),
            tail: FollowTail::default(),
            focus: cx.focus_handle().tab_stop(true),
            picked: None,
            dragging: None,
            wrapped: None,
            widest: None,
        });
        let count = self.lines.len();
        let testid = self.testid.clone();
        let drawn = self.error.is_none() && count > 0;
        let wrapped = (self.wrap && drawn).then(|| self.wrapped_list(&state, cx));
        let following = match &wrapped {
            Some(list) => list.is_following_tail(),
            None => {
                let tail = self.tail(&state, cx);
                if tail.opening {
                    let again = state.clone();
                    window.on_next_frame(move |_, cx| again.update(cx, |_, cx| cx.notify()));
                }
                tail.following
            }
        };
        let (scroll, focus, picked) = {
            let s = state.read(cx);
            (s.scroll.clone(), s.focus.clone(), s.picked)
        };
        let digits = count.to_string().len();
        let rows = Rows {
            line_id: testid.clone(),
            lines: self.lines.clone(),
            needle: self.needle.clone(),
            stamps: self.show_timestamps,
            numbers: self.line_numbers,
            levels: self.levels,
            wrap: self.wrap,
            height: self.line_height,
            gutter: px(digits as f32 * f32::from(TextSize::Sm.size()) * 0.62),
            picked: picked_range(&self.lines, picked),
            state: state.clone(),
        };
        let frame = div()
            .id(id)
            .track_focus(&focus)
            .on_key_down(keys(rows.clone()))
            .relative()
            .flex()
            .flex_col()
            .map(|el| match self.fit {
                Some(max) => el.w_full().max_h(max),
                None => el.size_full(),
            })
            .overflow_hidden()
            .font_family(cx.theme().mono_font_family.clone())
            .text_scale(TextSize::Sm)
            .bg(colours::BG_INPUT.hsla())
            .when(!self.flush, |el| el.radius_sm());
        let base = scroll.0.borrow().base_handle.clone();
        let body = if let Some(message) = self.error.clone() {
            div()
                .px(px(10.0))
                .py(px(lengths::S_4))
                .text_color(colours::ERROR.hsla())
                .child(mark(format!("{testid}-error"), text(message)))
                .into_any_element()
        } else if count == 0 {
            div()
                .px(px(10.0))
                .py(px(lengths::S_4))
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(self.empty.clone()))
                .into_any_element()
        } else if let Some(wrapped) = &wrapped {
            // Weak: the list is held by the state its handler repaints.
            let (notify, again) = (self.on_follow.clone(), state.downgrade());
            let was = following;
            wrapped.set_scroll_handler(move |event, window, cx| {
                again.update(cx, |_, cx| cx.notify()).ok();
                if event.is_following_tail != was
                    && let Some(f) = &notify
                {
                    f(event.is_following_tail, window, cx);
                }
            });
            let sizing = match self.fit {
                Some(_) => gpui::ListSizingBehavior::Infer,
                None => gpui::ListSizingBehavior::Auto,
            };
            list(wrapped.clone(), move |index, _, _| rows.row(index))
                .with_sizing_behavior(sizing)
                .map(|el| match self.fit {
                    Some(_) => el.min_h_0(),
                    None => el.flex_1(),
                })
                .thumbs_of(wrapped)
                .into_any_element()
        } else {
            let lines = self.lines.clone();
            let longest = state.update(cx, |s, _| match &s.widest {
                Some((held, at)) if Rc::ptr_eq(held, &lines) => *at,
                _ => {
                    let at = widest(&lines);
                    s.widest = Some((lines, at));
                    at
                }
            });
            let mut list = uniform_list(
                ElementId::Name(format!("{testid}-rows").into()),
                count,
                move |range, _, _| range.map(|index| rows.row(index)).collect(),
            )
            .track_scroll(&scroll)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .with_width_from_item(Some(longest))
            .flex_1();
            // It scrolls both ways, and has no method that holds a gesture to one axis.
            list.interactivity().base_style.restrict_scroll_to_axis = Some(true);
            list.thumbs_of(&scroll).into_any_element()
        };
        let mut frame = frame;
        if let Some(message) = self.truncated.clone() {
            frame = frame.child(
                div()
                    .px(px(lengths::S_3))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(mark(format!("{testid}-truncated"), text(message))),
            );
        }
        frame = frame.child(body);
        if !following && drawn {
            let (resume, notify) = (state.clone(), self.on_follow.clone());
            let wrapped = wrapped.clone();
            frame = frame.child(
                div()
                    .absolute()
                    .bottom(px(lengths::S_4))
                    .right(px(lengths::S_4))
                    .radius_sm()
                    .bg(colours::BG_ELEVATED.hsla())
                    .child(
                        action_button(format!("{testid}-jump"))
                            .label(self.jump_label.clone())
                            .variant(ButtonVariant::Dialog)
                            .on_press(move |window, cx| {
                                resume.update(cx, |s, cx| {
                                    s.tail.resume();
                                    s.scroll.scroll_to_bottom();
                                    cx.notify();
                                });
                                if let Some(list) = &wrapped {
                                    list.set_follow_mode(FollowMode::Tail);
                                }
                                if let Some(f) = &notify {
                                    f(true, window, cx);
                                }
                            }),
                    ),
            );
        }
        let (watch, notify, follow) = (state.clone(), self.on_follow, self.follow);
        let wraps = wrapped.is_some();
        let frame = frame.on_scroll(move |_, window, cx| {
            if wraps {
                return;
            }
            let changed = watch.update(cx, |s, cx| {
                cx.notify();
                let at_end = s.scroll.is_scrolled_to_end();
                match follow {
                    Some(on) => (on && at_end == Some(false)).then_some(false),
                    None => {
                        let was = s.tail.following();
                        s.tail.observe(count, at_end);
                        (was != s.tail.following()).then_some(s.tail.following())
                    }
                }
            });
            if let (Some(on), Some(f)) = (changed, &notify) {
                f(on, window, cx);
            }
        });
        let marked = mark(self.testid, frame)
            .focus(&focus)
            .flag("following", following);
        // A wrapped list keeps its own offset.
        match wrapped {
            Some(list) => {
                let view = list.viewport_bounds().size;
                let top = -list.scroll_px_offset_for_scrollbar().y;
                let height = view.height + list.max_offset_for_scrollbar().y;
                marked.scroll_at(
                    0.0,
                    f64::from(top),
                    f64::from(view.width),
                    f64::from(height),
                )
            }
            None => marked.scroll(&base),
        }
    }
}
