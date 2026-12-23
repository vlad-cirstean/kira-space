//! The view: a snapshot of the model per frame, drawn by one canvas element, and input turned into
//! bytes. With the hook on, invisible boxes per row carry the same snapshot for specs.

use std::ops::DerefMut;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::{Dimensions as _, Scroll};
use alacritty_terminal::index::{Column, Direction, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::{RegexIter, RegexSearch};
use alacritty_terminal::term::{self, TermMode, point_to_viewport, viewport_to_point};
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, Bounds, Context, FocusHandle, FontStyle, FontWeight, InteractiveElement as _, IntoElement,
    KeyBinding, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    NoAction, ParentElement as _, Pixels, Point, Render, Rgba, ScrollEvent, ShapedLine,
    SharedString, StrikethroughStyle, Styled as _, TextAlign, TextRun, UnderlineStyle, Window,
    canvas, div, fill, font, point, px, size,
};
use harness::{
    Tokens,
    hook::{self, Node},
};

use crate::keys;
use crate::palette::{self, Theme};
use crate::session::{Proxy, Session};
use crate::source::Source;

const FONT: &str = "JetBrains Mono";
const PAD: f32 = 4.0;
const PROBE: Duration = Duration::from_millis(10);
/// The web renderer's paste filter: an embedded bracketed-paste end marker would run the rest.
fn is_pasted_control(c: char) -> bool {
    matches!(c, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\x7f')
}

pub(crate) fn bind_keys(cx: &mut App) {
    // The window root moves focus on Tab; a terminal needs the key.
    cx.bind_keys([
        KeyBinding::new("tab", NoAction {}, Some("Terminal")),
        KeyBinding::new("shift-tab", NoAction {}, Some("Terminal")),
    ]);
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    color: Rgba,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

struct Cell {
    text: String,
    style: Style,
    background: Option<Rgba>,
    wide: bool,
    spacer: bool,
    inverse: bool,
    selected: bool,
}

struct Frame {
    rows: Vec<Vec<Cell>>,
    cursor: Option<(usize, usize)>,
}

pub(crate) struct TerminalView {
    session: Session,
    focus: FocusHandle,
    theme: Theme,
    font_size: Pixels,
    cell: (Pixels, Pixels),
    grid: (usize, usize),
    /// Window position of the first cell, from the last layout.
    origin: Point<Pixels>,
    selecting: bool,
    scrolled: f32,
    link: String,
    max_gap: Duration,
    start_rss: u64,
}

/// Resident set in KiB; 0 where `/proc` is absent.
fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            let line = s.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
            line.split_whitespace().next()?.parse().ok()
        })
        .unwrap_or(0)
}

impl TerminalView {
    pub(crate) fn new(
        source: Source,
        scrollback: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (wake, woken) = async_channel::bounded(1);
        let session = Session::start(source, scrollback, wake);
        cx.spawn(async move |this, cx| {
            while woken.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
        .detach();
        // The longest the foreground thread went without running a 10 ms timer.
        cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(PROBE).await;
                let gap = last.elapsed();
                last = Instant::now();
                let alive = this.update(cx, |view: &mut Self, _| {
                    view.max_gap = view.max_gap.max(gap);
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();

        let tokens = cx.global::<Tokens>();
        let theme = Theme {
            foreground: tokens.color("fg"),
            background: tokens.color("bg-chrome"),
            selection: tokens.color("select-text"),
        };
        let font_size = px(tokens.px("font-size"));
        let text = window.text_system();
        let line = text.shape_line(
            "M".into(),
            font_size,
            &[TextRun {
                len: 1,
                font: font(FONT),
                color: theme.foreground.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        // Whole device pixels, as xterm.js does, so adjacent block glyphs leave no seam.
        let scale = window.scale_factor();
        let cell = (
            px((f32::from(line.width) * scale).floor() / scale),
            px(f32::from(line.ascent + line.descent).ceil()),
        );
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            session,
            focus,
            theme,
            font_size,
            cell,
            grid: (0, 0),
            origin: Point::default(),
            selecting: false,
            scrolled: 0.0,
            link: String::new(),
            max_gap: Duration::ZERO,
            start_rss: rss_kb(),
        }
    }

    fn snapshot(&self) -> Frame {
        let term = self.session.term.lock();
        let (columns, lines) = (term.columns(), term.screen_lines());
        let content = term.renderable_content();
        let offset = content.display_offset;
        let mut rows: Vec<Vec<Cell>> = (0..lines).map(|_| Vec::with_capacity(columns)).collect();
        for indexed in content.display_iter {
            let Some(at) = point_to_viewport(offset, indexed.point) else {
                continue;
            };
            let Some(row) = rows.get_mut(at.line) else {
                continue;
            };
            let c = indexed.cell;
            let (color, background) =
                palette::cell(c.fg, c.bg, c.flags, content.colors, &self.theme);
            let mut text = String::from(if c.c == '\t' { ' ' } else { c.c });
            text.extend(c.zerowidth().into_iter().flatten());
            row.push(Cell {
                text,
                style: Style {
                    color,
                    bold: c.flags.contains(Flags::BOLD),
                    italic: c.flags.contains(Flags::ITALIC),
                    underline: c.flags.intersects(Flags::ALL_UNDERLINES) || c.hyperlink().is_some(),
                    strike: c.flags.contains(Flags::STRIKEOUT),
                },
                background,
                wide: c.flags.contains(Flags::WIDE_CHAR),
                spacer: c
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER),
                inverse: c.flags.contains(Flags::INVERSE),
                selected: content.selection.is_some_and(|s| s.contains(indexed.point)),
            });
        }
        let cursor = (content.cursor.shape != CursorShape::Hidden)
            .then(|| point_to_viewport(offset, content.cursor.point))
            .flatten()
            .map(|p| (p.column.0, p.line));
        Frame { rows, cursor }
    }

    /// The locked term with the grid point and cell side under `position`.
    fn locked_cell(
        &self,
        position: Point<Pixels>,
    ) -> (
        impl DerefMut<Target = term::Term<Proxy>> + '_,
        GridPoint,
        Side,
    ) {
        let (column, row, side) = self.cell_at(position);
        let term = self.session.term.lock();
        let at = grid_point(&term, row, column);
        (term, at, side)
    }

    /// The viewport cell under a window position, clamped to the grid, and the half that was hit.
    fn cell_at(&self, position: Point<Pixels>) -> (usize, usize, Side) {
        let x = f32::from(position.x - self.origin.x) / f32::from(self.cell.0);
        let y = f32::from(position.y - self.origin.y) / f32::from(self.cell.1);
        let column = (x.max(0.0) as usize).min(self.grid.0.saturating_sub(1));
        let row = (y.max(0.0) as usize).min(self.grid.1.saturating_sub(1));
        let side = if x.fract() > 0.5 {
            Side::Right
        } else {
            Side::Left
        };
        (column, row, side)
    }

    fn mode(&self) -> TermMode {
        *self.session.term.lock().mode()
    }

    fn send(&self, bytes: Vec<u8>) {
        // The writer thread ends with the child; nothing is left to tell then.
        self.session.input.send(bytes).ok();
    }

    /// Typing drops the selection and returns to the live screen.
    fn send_input(&self, bytes: Vec<u8>) {
        let mut term = self.session.term.lock();
        term.selection = None;
        term.scroll_display(Scroll::Bottom);
        drop(term);
        self.send(bytes);
    }

    fn paste(&self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        let clean: String = text.chars().filter(|&c| !is_pasted_control(c)).collect();
        let lines = clean.replace("\r\n", "\r").replace('\n', "\r");
        let bytes = if self.mode().contains(TermMode::BRACKETED_PASTE) {
            format!("\x1b[200~{lines}\x1b[201~")
        } else {
            lines
        };
        self.send_input(bytes.into_bytes());
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let m = key.modifiers;
        let mac = cx.platform_info().is_mac();
        let clipboard = if mac {
            m.platform
        } else {
            m.control && m.shift
        };
        match key.key.as_str() {
            "c" if clipboard => {
                if let Some(text) = self.session.term.lock().selection_to_string() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
            }
            "v" if clipboard => self.paste(cx),
            "pageup" if m.shift => self.session.term.lock().scroll_display(Scroll::PageUp),
            "pagedown" if m.shift => self.session.term.lock().scroll_display(Scroll::PageDown),
            // Spike only: restarts the foreground-gap and memory probe.
            "f9" if m.control => {
                self.max_gap = Duration::ZERO;
                self.start_rss = rss_kb();
            }
            _ => {
                let Some(bytes) = keys::encode(key, self.mode()) else {
                    return;
                };
                self.send_input(bytes);
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    /// Reports a mouse event in SGR form, when the program asked for the mouse.
    fn report(&self, button: u8, position: Point<Pixels>, m: Modifiers, released: bool) -> bool {
        let mode = self.mode();
        if m.shift || !mode.intersects(TermMode::MOUSE_MODE) || !mode.contains(TermMode::SGR_MOUSE)
        {
            return false;
        }
        let (column, row, _) = self.cell_at(position);
        let code = button + 8 * u8::from(m.alt) + 16 * u8::from(m.control);
        let end = if released { 'm' } else { 'M' };
        self.send(format!("\x1b[<{code};{};{}{end}", column + 1, row + 1).into_bytes());
        true
    }

    /// The web link at a cell: an OSC 8 hyperlink, else a plain http(s) URL in its logical line.
    fn link_at(&self, term: &term::Term<Proxy>, at: GridPoint) -> Option<String> {
        let web = |uri: &str| uri.starts_with("http://") || uri.starts_with("https://");
        if let Some(link) = term.grid()[at].hyperlink() {
            return web(link.uri()).then(|| link.uri().to_owned());
        }
        let mut regex = RegexSearch::new("https?://[^\\s\"'<>`]+").ok()?;
        let (start, end) = (term.line_search_left(at), term.line_search_right(at));
        let found = RegexIter::new(start, end, Direction::Right, term, &mut regex)
            .find(|m| m.contains(&at))?;
        let text = term.bounds_to_string(*found.start(), *found.end());
        let trimmed = text.trim_end_matches(['.', ',', ';', ':', ')', ']', '\n']);
        Some(trimmed.to_owned())
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if self.report(0, event.position, event.modifiers, false) {
            return;
        }
        let (mut term, at, side) = self.locked_cell(event.position);
        let primary = if cx.platform_info().is_mac() {
            event.modifiers.platform
        } else {
            event.modifiers.control
        };
        if primary && let Some(uri) = self.link_at(&term, at) {
            // The spike records the target and opens nothing.
            drop(term);
            self.link = uri;
        } else {
            let kind = match event.click_count {
                2 => SelectionType::Semantic,
                3 => SelectionType::Lines,
                _ => SelectionType::Simple,
            };
            term.selection = Some(Selection::new(kind, at, side));
            drop(term);
            self.selecting = true;
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let (mut term, at, side) = self.locked_cell(event.position);
        if let Some(selection) = term.selection.as_mut() {
            selection.update(at, side);
        }
        drop(term);
        cx.notify();
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if !self.selecting {
            self.report(0, event.position, event.modifiers, true);
        }
        self.selecting = false;
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.scrolled += f32::from(event.delta.pixel_delta(self.cell.1).y);
        let lines = (self.scrolled / f32::from(self.cell.1)) as i32;
        if lines == 0 {
            return;
        }
        self.scrolled -= lines as f32 * f32::from(self.cell.1);
        let up = lines > 0;
        let count = lines.unsigned_abs();
        let mode = self.mode();
        if !event.modifiers.shift && mode.intersects(TermMode::MOUSE_MODE) {
            for _ in 0..count {
                self.report(
                    if up { 64 } else { 65 },
                    event.position,
                    event.modifiers,
                    false,
                );
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let arrow: &[u8] = match (mode.contains(TermMode::APP_CURSOR), up) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1bOB",
                (false, true) => b"\x1b[A",
                (false, false) => b"\x1b[B",
            };
            self.send(arrow.repeat(count as usize));
        } else {
            self.session
                .term
                .lock()
                .scroll_display(Scroll::Delta(lines));
        }
        cx.notify();
    }

    /// Fits the model and the source to the area the canvas got.
    fn layout(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.origin = bounds.origin + point(px(PAD), px(PAD));
        let (cw, ch) = self.cell;
        let columns = ((f32::from(bounds.size.width) - 2.0 * PAD) / f32::from(cw)) as usize;
        let lines = ((f32::from(bounds.size.height) - 2.0 * PAD) / f32::from(ch)) as usize;
        let grid = (columns.max(2), lines.max(1));
        if grid != self.grid {
            self.grid = grid;
            self.session.resize(WindowSize {
                num_cols: grid.0 as u16,
                num_lines: grid.1 as u16,
                cell_width: f32::from(cw).round() as u16,
                cell_height: f32::from(ch) as u16,
            });
            cx.notify();
        }
    }

    fn marks(&self, frame: &Frame) -> Vec<impl IntoElement + use<>> {
        let (cw, ch) = self.cell;
        let term = self.session.term.lock();
        let mode = *term.mode();
        let selection = term.selection_to_string().unwrap_or_default();
        let (history, offset) = (term.history_size(), term.grid().display_offset());
        drop(term);
        let attr = |k: &'static str, v: String| (SharedString::from(k), SharedString::from(v));
        let flag = |k: &'static str, v: bool| attr(k, v.to_string());
        let box_at = |x: f32, y: f32, w: Pixels| {
            div()
                .absolute()
                .left(px(PAD + x))
                .top(px(PAD + y))
                .w(w)
                .h(ch)
        };

        let mut boxes = Vec::with_capacity(frame.rows.len() + 1);
        let state = Node {
            text: selection.into(),
            attrs: vec![
                attr("cols", self.grid.0.to_string()),
                attr("rows", self.grid.1.to_string()),
                attr("cellW", f32::from(cw).to_string()),
                attr("cellH", f32::from(ch).to_string()),
                attr("history", history.to_string()),
                attr("offset", offset.to_string()),
                attr(
                    "cursor",
                    frame
                        .cursor
                        .map(|(c, r)| format!("{c},{r}"))
                        .unwrap_or_default(),
                ),
                flag("altScreen", mode.contains(TermMode::ALT_SCREEN)),
                flag("bracketed", mode.contains(TermMode::BRACKETED_PASTE)),
                attr("link", self.link.clone()),
                attr(
                    "parsed",
                    self.session.parsed.load(Ordering::Relaxed).to_string(),
                ),
                flag("ended", self.session.ended.load(Ordering::Relaxed)),
                attr("maxGapMs", self.max_gap.as_millis().to_string()),
                attr("rssKb", rss_kb().to_string()),
                attr("startRssKb", self.start_rss.to_string()),
            ],
            ..Default::default()
        };
        boxes.push(hook::mark(
            box_at(0.0, 0.0, cw * self.grid.0 as f32),
            "terminal",
            state,
        ));
        for (i, row) in frame.rows.iter().enumerate() {
            let text: String = row.iter().filter(|c| !c.spacer).map(|c| &*c.text).collect();
            let first = row.first();
            let style = first.map(|c| c.style);
            let node = Node {
                text: text.trim_end().to_owned().into(),
                color: style.map(|s| s.color).unwrap_or_default(),
                background: first.and_then(|c| c.background),
                font_size: self.font_size,
                selected: row.iter().any(|c| c.selected),
                attrs: vec![
                    flag("bold", style.is_some_and(|s| s.bold)),
                    flag("italic", style.is_some_and(|s| s.italic)),
                    flag("underline", style.is_some_and(|s| s.underline)),
                    flag("inverse", first.is_some_and(|c| c.inverse)),
                    attr(
                        "wide",
                        row.iter()
                            .enumerate()
                            .filter(|(_, c)| c.wide)
                            .map(|(col, _)| col.to_string())
                            .collect::<Vec<_>>()
                            .join(","),
                    ),
                ],
            };
            // `mark` makes its own child fill this box.
            boxes.push(hook::mark(
                box_at(0.0, i as f32 * f32::from(ch), cw * row.len() as f32),
                format!("terminal-row:{i}"),
                node,
            ));
        }
        boxes
    }
}

/// Shapes and paints `text` at a cell position. `advance` forces one cell per glyph.
#[allow(clippy::too_many_arguments)]
fn paint_text(
    text: String,
    style: Style,
    at: Point<Pixels>,
    advance: Option<Pixels>,
    font_size: Pixels,
    line_height: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    let mut face = font(FONT);
    if style.bold {
        face.weight = FontWeight::BOLD;
    }
    if style.italic {
        face.style = FontStyle::Italic;
    }
    let run = TextRun {
        len: text.len(),
        font: face,
        color: style.color.into(),
        background_color: None,
        underline: style.underline.then(|| UnderlineStyle {
            thickness: px(1.0),
            color: Some(style.color.into()),
            wavy: false,
        }),
        strikethrough: style.strike.then(|| StrikethroughStyle {
            thickness: px(1.0),
            color: Some(style.color.into()),
        }),
    };
    let line: ShapedLine = window
        .text_system()
        .shape_line(text.into(), font_size, &[run], advance);
    if let Err(e) = line.paint(at, line_height, TextAlign::Left, None, window, cx) {
        eprintln!("terminal: paint text: {e:#}");
    }
}

fn paint(
    frame: &Frame,
    origin: Point<Pixels>,
    (cw, ch): (Pixels, Pixels),
    theme: Theme,
    font_size: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    let at = |column: usize, row: usize| origin + point(cw * column as f32, ch * row as f32);
    let cells = |columns: usize| size(cw * columns as f32, ch);
    for (y, row) in frame.rows.iter().enumerate() {
        // Backgrounds first, merged over equal neighbours.
        let color_of = |c: &Cell| {
            if c.selected {
                Some(theme.selection)
            } else {
                c.background
            }
        };
        let mut start = 0;
        while start < row.len() {
            let color = color_of(&row[start]);
            let end = start
                + row[start..]
                    .iter()
                    .take_while(|c| color_of(c) == color)
                    .count();
            if let Some(color) = color {
                window.paint_quad(fill(Bounds::new(at(start, y), cells(end - start)), color));
            }
            start = end;
        }
        let cursor = frame.cursor.filter(|&(_, r)| r == y).map(|(c, _)| c);
        if let Some(x) = cursor.filter(|&x| x < row.len()) {
            let width = if row[x].wide { 2 } else { 1 };
            window.paint_quad(fill(Bounds::new(at(x, y), cells(width)), theme.foreground));
        }

        // Then text: plain ASCII of one style as one run, everything else cell by cell, so a
        // fallback glyph of another width cannot shift the cells after it.
        let style_of = |x: usize, c: &Cell| {
            let mut style = c.style;
            if cursor == Some(x) {
                style.color = theme.background;
            }
            style
        };
        let plain = |c: &Cell| !c.wide && !c.spacer && c.text.len() == 1 && c.text.is_ascii();
        let mut x = 0;
        while x < row.len() {
            let style = style_of(x, &row[x]);
            if plain(&row[x]) {
                let mut text = String::new();
                let from = x;
                while x < row.len() && plain(&row[x]) && style_of(x, &row[x]) == style {
                    text.push_str(&row[x].text);
                    x += 1;
                }
                if !text.trim().is_empty() || style.underline || style.strike {
                    paint_text(
                        text,
                        style,
                        at(from, y),
                        Some(cw),
                        font_size,
                        ch,
                        window,
                        cx,
                    );
                }
            } else {
                if !row[x].spacer {
                    let text = row[x].text.clone();
                    paint_text(text, style, at(x, y), None, font_size, ch, window, cx);
                }
                x += 1;
            }
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.snapshot();
        let marks = if hook::enabled() {
            self.marks(&frame)
        } else {
            Vec::new()
        };
        let (cell, theme, font_size) = (self.cell, self.theme, self.font_size);
        let view = cx.entity();
        let area = canvas(
            move |bounds, _, cx| view.update(cx, |this, cx| this.layout(bounds, cx)),
            move |bounds, (), window, cx| {
                let origin = bounds.origin + point(px(PAD), px(PAD));
                paint(&frame, origin, cell, theme, font_size, window, cx);
            },
        )
        .size_full();
        hook::frame(div())
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme.background)
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::wheel))
            .child(area)
            .children(marks)
    }
}

fn grid_point(term: &term::Term<Proxy>, row: usize, column: usize) -> GridPoint {
    viewport_to_point(
        term.grid().display_offset(),
        GridPoint::new(row, Column(column)),
    )
}
