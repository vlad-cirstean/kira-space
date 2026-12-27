//! The view of one tab's terminal: a snapshot of the model per frame drawn by one canvas, input
//! turned into bytes, links with their hint and menu, and the footer of an ended process.

use std::time::Duration;

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::{Dimensions as _, Scroll};
use alacritty_terminal::index::{Column, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{TermMode, point_to_viewport, viewport_to_point};
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, AppContext as _, BorderStyle, Bounds, ClipboardItem, Context, Entity, FocusHandle,
    FontStyle, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, KeyDownEvent,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, Point, Render, Rgba, ScrollEvent, SharedString, StatefulInteractiveElement as _,
    StrikethroughStyle, Styled as _, Subscription, TextAlign, TextRun, UnderlineStyle, Window,
    canvas, div, fill, font, outline, point, px, size,
};
use gpui_component::input::{Copy, Paste};
use kira_core::settings::SettingsStore;
use kira_core::terminals::{Launch, Status, TerminalStore};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::{client, error::error_text};
use kira_ui::mark::Mark;
use kira_ui::overlay::context_menu;
use kira_ui::overlay::menu::{MenuEntry, Row};
use kira_ui::style::{resolve_font, unpainted};
use kira_ui::timer::{Debounce, Interval};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::bridge::{
    OPENED_FILES_SERVICE_TERMINAL_OPEN, OPENED_FILES_SERVICE_TERMINAL_RESOLVE,
    OpenedFilesTerminalOpenArgs, OpenedFilesTerminalResolveArgs,
};

use crate::input::TerminalInput;
use crate::keys;
use crate::links::{self, Candidate, Span};
use crate::palette::{self, Theme};
use crate::screen::{self, Screen};

/// A burst of layout changes sends one size.
const RESIZE_DELAY: Duration = Duration::from_millis(100);
/// A monospace cell in ems, for a font without the probed glyph.
const FALLBACK_ADVANCE: f32 = 0.6;
/// Half of the web cursor's one second blink.
const BLINK: Duration = Duration::from_millis(500);
const SCOPE: &str = "terminal";

/// The web renderer's paste filter: an embedded bracketed-paste end marker would run the rest.
fn is_pasted_control(c: char) -> bool {
    matches!(c, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\x7f')
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    color: Rgba,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

/// What a row is drawn with, for specs: the style of its first visible cell and the columns of
/// its wide ones. The row's text itself is not painted.
fn drawn<E>(mut row: Mark<E>, cells: &[Cell]) -> Mark<E> {
    let hex = |c: Rgba| {
        let byte = |v: f32| (v * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b))
    };
    if let Some(cell) = cells.iter().find(|c| c.c != ' ') {
        row = row
            .data("color", hex(cell.style.color))
            .data("bold", cell.style.bold.to_string())
            .data("italic", cell.style.italic.to_string())
            .data("underline", cell.style.underline.to_string());
        if let Some(background) = cell.background {
            row = row.data("background", hex(background));
        }
    }
    let wide: Vec<String> = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.wide)
        .map(|(column, _)| column.to_string())
        .collect();
    if !wide.is_empty() {
        row = row.data("wide", wide.join(","));
    }
    row
}

struct Cell {
    c: char,
    /// Combining characters after `c`.
    marks: Option<Box<str>>,
    style: Style,
    background: Option<Rgba>,
    wide: bool,
    spacer: bool,
    selected: bool,
}

struct Frame {
    rows: Vec<Vec<Cell>>,
    cursor: Option<(usize, usize)>,
    blinking: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Link {
    Web(String),
    /// A candidate the backend answered for; `abs` is the file it names.
    File {
        path: String,
        line: i64,
        col: i64,
        abs: String,
        /// The matched text, `:line:col` included.
        text: String,
    },
}

impl Link {
    fn label(&self) -> &str {
        match self {
            Self::Web(uri) => uri,
            Self::File { text, .. } => text,
        }
    }
}

struct Hover {
    cell: GridPoint,
    /// Relative to the first cell's corner.
    at: Point<Pixels>,
}

/// The file links of one logical line, asked once.
struct Files {
    line: (GridPoint, String),
    links: Vec<(Link, Span)>,
}

/// Stand-ins for CSS `monospace`, as the web's terminal gets from the browser.
const MONOSPACE: [&str; 2] = ["Menlo", "DejaVu Sans Mono"];

#[derive(Clone)]
struct Metrics {
    /// The setting the face comes from, so a change is noticed.
    stack: String,
    family: SharedString,
    font_size: Pixels,
    cell: (Pixels, Pixels),
}

/// The blink of a focused cursor. Held only while one is drawn, so a terminal at rest has no timer.
struct Blink {
    /// The cell it blinks at; a move starts over, lit.
    at: (usize, usize),
    lit: bool,
    /// Whether the view drew since the last tick: a view out of the tree stops its own timer.
    drawn: bool,
    _tick: Interval,
}

/// The screen of one terminal tab. The process and its output belong to the terminals store.
pub struct TerminalView {
    tab_id: SharedString,
    /// Starts the process at first layout when the tab has no session yet.
    launch: Option<Launch>,
    screen: Option<Entity<Screen>>,
    focus: FocusHandle,
    focused_once: bool,
    /// Whether its first draw takes the keyboard.
    autofocus: bool,
    /// Keys and reports are dropped: the process cannot be reached.
    readonly: bool,
    metrics: Option<Metrics>,
    grid: (usize, usize),
    /// The size a waiting resize leads to.
    fitting: Option<(usize, usize)>,
    /// Window position of the first cell, from the last layout.
    origin: Point<Pixels>,
    height: Pixels,
    resize: Debounce<Self>,
    selecting: bool,
    scrolled: f32,
    hover: Option<Hover>,
    files: Option<Files>,
    /// Text an input method is still composing, shown at the cursor.
    marked: Option<String>,
    /// The buttons held down and the last cell reported, for motion reports.
    pressed: Option<u8>,
    moved: Option<(usize, usize)>,
    /// The focus last seen, to report only changes of it.
    focused: bool,
    blink: Option<Blink>,
    menu: Option<(Point<Pixels>, Link)>,
    watching: Vec<Subscription>,
}

impl TerminalView {
    pub fn new(tab_id: impl Into<SharedString>, cx: &mut App) -> Entity<Self> {
        // A terminal needs the key itself.
        kira_core::shortcuts::claim_tab(cx, "Terminal");
        let tab_id = tab_id.into();
        let store = TerminalStore::shared(cx);
        cx.new(|cx| {
            // The footer follows the session's status.
            let watching = vec![cx.observe(&store, |_, _, cx| cx.notify())];
            Self {
                tab_id,
                launch: None,
                screen: None,
                focus: cx.focus_handle(),
                focused_once: false,
                autofocus: true,
                readonly: false,
                metrics: None,
                grid: (0, 0),
                fitting: None,
                origin: Point::default(),
                height: px(0.),
                resize: Debounce::new(RESIZE_DELAY),
                selecting: false,
                scrolled: 0.0,
                hover: None,
                files: None,
                marked: None,
                pressed: None,
                moved: None,
                focused: false,
                blink: None,
                menu: None,
                watching,
            }
        })
    }

    /// The owner places the keyboard itself.
    pub fn without_autofocus(&mut self) {
        self.autofocus = false;
    }

    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    /// Columns and rows of the last layout; `None` before the first.
    pub fn grid(&self) -> Option<(usize, usize)> {
        (self.grid != (0, 0)).then_some(self.grid)
    }

    pub fn tab_id(&self) -> &SharedString {
        &self.tab_id
    }

    /// What to run when the tab has no session: the size comes from the first layout.
    pub fn set_launch(&mut self, launch: Launch) {
        self.launch = Some(launch);
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    fn measure(&mut self, window: &mut Window, cx: &mut App) -> Metrics {
        let appearance = &SettingsStore::get(cx).appearance;
        let font_size = px(appearance.font_size as f32);
        let stack = appearance.font_family.clone();
        if let Some(metrics) = &self.metrics
            && metrics.font_size == font_size
            && metrics.stack == stack
        {
            return metrics.clone();
        }
        // From the font's own metrics: a shaped probe would draw text no mark records.
        let text = window.text_system();
        let family = resolve_font(&stack, &MONOSPACE, &text.all_font_names());
        let face = text.resolve_font(&font(family.clone()));
        let width = text
            .advance(face, font_size, 'M')
            .map_or(f32::from(font_size) * FALLBACK_ADVANCE, |a| {
                f32::from(a.width)
            });
        let height = f32::from(text.ascent(face, font_size))
            + f32::from(text.descent(face, font_size)).abs();
        // The width stays fractional, as the web's DOM renderer lays its cells out.
        let cell = (px(width), px(height.ceil()));
        let metrics = Metrics {
            stack,
            family,
            font_size,
            cell,
        };
        self.metrics = Some(metrics.clone());
        metrics
    }

    fn cell_size(&self) -> (Pixels, Pixels) {
        self.metrics.as_ref().map_or((px(1.), px(1.)), |m| m.cell)
    }

    /// Fits the model and the process to the area the canvas got.
    fn layout(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.origin = bounds.origin;
        self.height = bounds.size.height;
        let (cw, ch) = self.cell_size();
        let columns = (f32::from(bounds.size.width) / f32::from(cw)) as usize;
        let lines = (f32::from(bounds.size.height) / f32::from(ch)) as usize;
        let grid = (columns.max(2), lines.max(1));
        if self.screen.is_none() {
            self.grid = grid;
            let view = cx.entity();
            // Starting a process changes entities, which a paint pass must not.
            cx.defer(move |cx| view.update(cx, |this, cx| this.attach(cx)));
        } else if grid == self.grid {
            self.fitting = None;
            self.resize.cancel();
        } else if self.fitting != Some(grid) {
            // Only a new size restarts the wait: output redraws more often than the delay.
            self.fitting = Some(grid);
            self.resize.call(cx, move |this, cx| {
                this.fitting = None;
                this.grid = grid;
                this.fit(cx);
            });
        }
    }

    fn window_size(&self) -> WindowSize {
        let (cw, ch) = self.cell_size();
        WindowSize {
            num_cols: self.grid.0 as u16,
            num_lines: self.grid.1 as u16,
            cell_width: f32::from(cw).round() as u16,
            cell_height: f32::from(ch) as u16,
        }
    }

    fn attach(&mut self, cx: &mut Context<Self>) {
        if self.screen.is_some() {
            return;
        }
        let store = TerminalStore::shared(cx);
        let kind = self
            .launch
            .as_ref()
            .map_or_else(String::new, |l| l.launch_kind.clone());
        if store.read(cx).session(&self.tab_id).is_none() {
            let Some(mut launch) = self.launch.clone() else {
                return;
            };
            (launch.cols, launch.rows) = (self.grid.0 as i64, self.grid.1 as i64);
            store.update(cx, |store, cx| store.open(launch, cx));
        }
        let screen = screen::screen(&self.tab_id, &kind, cx);
        self.watching
            .push(cx.observe(&screen, |_, _, cx| cx.notify()));
        self.screen = Some(screen);
        self.fit(cx);
        cx.notify();
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        let size = self.window_size();
        let Some(screen) = self.screen.clone() else {
            return;
        };
        screen.read(cx).resize(size);
        let (cols, rows) = (i64::from(size.num_cols), i64::from(size.num_lines));
        TerminalStore::shared(cx).update(cx, |store, cx| {
            store.resize(&self.tab_id, cols, rows, cx);
        });
        cx.notify();
    }

    fn snapshot(&self, theme: &Theme, cx: &App) -> Option<Frame> {
        let screen = self.screen.as_ref()?.read(cx);
        let term = screen::term(&screen.model);
        let (columns, lines) = (term.columns(), term.screen_lines());
        let content = term.renderable_content();
        let offset = content.display_offset;
        let linked = self
            .hover
            .as_ref()
            .and_then(|h| self.link_in(&term, h.cell));
        let mut rows: Vec<Vec<Cell>> = (0..lines).map(|_| Vec::with_capacity(columns)).collect();
        for indexed in content.display_iter {
            let Some(at) = point_to_viewport(offset, indexed.point) else {
                continue;
            };
            let Some(row) = rows.get_mut(at.line) else {
                continue;
            };
            let c = indexed.cell;
            let (color, background) = palette::cell(c.fg, c.bg, c.flags, content.colors, theme);
            let marks = c.zerowidth().map(|m| m.iter().collect());
            let underline = c.flags.intersects(Flags::ALL_UNDERLINES)
                || c.hyperlink().is_some()
                || linked
                    .as_ref()
                    .is_some_and(|(_, span)| span.contains(indexed.point));
            row.push(Cell {
                c: if c.c == '\t' { ' ' } else { c.c },
                marks,
                style: Style {
                    color,
                    bold: c.flags.contains(Flags::BOLD),
                    italic: c.flags.contains(Flags::ITALIC),
                    underline,
                    strike: c.flags.contains(Flags::STRIKEOUT),
                },
                background,
                wide: c.flags.contains(Flags::WIDE_CHAR),
                spacer: c
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER),
                selected: content.selection.is_some_and(|s| s.contains(indexed.point)),
            });
        }
        let cursor = (content.cursor.shape != CursorShape::Hidden)
            .then(|| point_to_viewport(offset, content.cursor.point))
            .flatten()
            .map(|p| (p.column.0, p.line));
        Some(Frame {
            rows,
            cursor,
            // A program can ask for a steady cursor.
            blinking: term.cursor_style().blinking,
        })
    }

    /// The viewport cell under a window position, clamped to the grid, and the half that was hit.
    fn cell_at(&self, position: Point<Pixels>) -> (usize, usize, Side) {
        let (cw, ch) = self.cell_size();
        let x = f32::from(position.x - self.origin.x) / f32::from(cw);
        let y = f32::from(position.y - self.origin.y) / f32::from(ch);
        let column = (x.max(0.0) as usize).min(self.grid.0.saturating_sub(1));
        let row = (y.max(0.0) as usize).min(self.grid.1.saturating_sub(1));
        let side = if x.fract() > 0.5 {
            Side::Right
        } else {
            Side::Left
        };
        (column, row, side)
    }

    /// The grid point under a window position.
    fn grid_at(&self, position: Point<Pixels>, cx: &App) -> Option<(GridPoint, Side)> {
        let screen = self.screen.as_ref()?.read(cx);
        let term = screen::term(&screen.model);
        let (column, row, side) = self.cell_at(position);
        let at = viewport_to_point(
            term.grid().display_offset(),
            GridPoint::new(row, Column(column)),
        );
        // A resize that waits can leave the grid smaller than the area.
        let at = GridPoint::new(
            at.line.min(term.bottommost_line()),
            at.column.min(term.last_column()),
        );
        Some((at, side))
    }

    fn mode(&self, cx: &App) -> TermMode {
        self.screen.as_ref().map_or(TermMode::NONE, |screen| {
            *screen::term(&screen.read(cx).model).mode()
        })
    }

    fn send(&self, bytes: Vec<u8>, cx: &mut App) {
        if self.readonly {
            return;
        }
        TerminalStore::shared(cx)
            .read(cx)
            .write(&self.tab_id, bytes, cx);
    }

    /// Typing drops the selection and returns to the live screen.
    fn send_input(&self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if let Some(screen) = &self.screen {
            let mut term = screen::term(&screen.read(cx).model);
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.send(bytes, cx);
    }

    fn scroll(&self, by: Scroll, cx: &App) {
        if let Some(screen) = &self.screen {
            screen::term(&screen.read(cx).model).scroll_display(by);
        }
    }

    fn paste(&self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.send_paste(&text, cx);
        }
    }

    /// Whether text can be handed to the shell without running any of it.
    pub fn takes_paste(&self, cx: &App) -> bool {
        !self.readonly && self.mode(cx).contains(TermMode::BRACKETED_PASTE)
    }

    /// Puts `text` at the prompt without Enter; `false` when the shell takes no bracketed paste.
    pub fn insert(&self, text: &str, cx: &mut Context<Self>) -> bool {
        let takes = self.takes_paste(cx);
        if takes {
            self.send_paste(text, cx);
        }
        takes
    }

    fn send_paste(&self, text: &str, cx: &mut Context<Self>) {
        let clean: String = text.chars().filter(|&c| !is_pasted_control(c)).collect();
        let lines = clean.replace("\r\n", "\r").replace('\n', "\r");
        let bytes = if self.mode(cx).contains(TermMode::BRACKETED_PASTE) {
            format!("\x1b[200~{lines}\x1b[201~")
        } else {
            lines
        };
        self.send_input(bytes.into_bytes(), cx);
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let selected = self
            .screen
            .as_ref()
            .and_then(|screen| screen::term(&screen.read(cx).model).selection_to_string());
        if let Some(selected) = selected {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let m = key.modifiers;
        let clipboard = if kira_core::shortcuts::is_mac(cx) {
            m.platform
        } else {
            m.control && m.shift
        };
        match key.key.as_str() {
            "c" if clipboard => self.copy(cx),
            "v" if clipboard => self.paste(cx),
            "pageup" if m.shift => self.scroll(Scroll::PageUp, cx),
            "pagedown" if m.shift => self.scroll(Scroll::PageDown, cx),
            _ => {
                let mac = kira_core::shortcuts::is_mac(cx);
                let Some(bytes) = keys::encode(key, self.mode(cx), mac) else {
                    return;
                };
                self.send_input(bytes, cx);
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn marked(&self) -> Option<&str> {
        self.marked.as_deref()
    }

    /// Text the platform composed.
    pub(crate) fn commit(&mut self, text: &str, cx: &mut Context<Self>) {
        self.marked = None;
        if !text.is_empty() {
            self.send_input(text.as_bytes().to_vec(), cx);
        }
        cx.notify();
    }

    pub(crate) fn mark_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.marked = (!text.is_empty()).then(|| text.to_owned());
        cx.notify();
    }

    /// Tells a program that asked (mode 1004) that the terminal gained or lost the keyboard.
    fn set_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.focused, focused) == focused
            || !self.mode(cx).contains(TermMode::FOCUS_IN_OUT)
        {
            return;
        }
        let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
        self.send(report.to_vec(), cx);
    }

    /// Whether the cursor is lit now; `at` is the cell of a focused, blinking cursor.
    fn blink(
        &mut self,
        at: Option<(usize, usize)>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(at) = at else {
            self.blink = None;
            return true;
        };
        if let Some(blink) = self.blink.as_mut().filter(|b| b.at == at) {
            blink.drawn = true;
            return blink.lit;
        }
        let tick = Interval::while_shown(BLINK, window.window_handle(), cx, |this, cx| match this
            .blink
            .as_mut()
        {
            Some(blink) if blink.drawn => {
                blink.drawn = false;
                blink.lit = !blink.lit;
                cx.notify();
            }
            _ => this.blink = None,
        });
        self.blink = Some(Blink {
            at,
            lit: true,
            drawn: true,
            _tick: tick,
        });
        true
    }

    fn watch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        self.watching.extend([
            cx.on_focus(&focus, window, |this, _, cx| {
                this.set_focused(true, cx);
                cx.notify();
            }),
            cx.on_blur(&focus, window, |this, _, cx| {
                this.set_focused(false, cx);
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                let focused = window.is_window_active() && this.focus.is_focused(window);
                this.set_focused(focused, cx);
                cx.notify();
            }),
        ]);
    }

    /// Reports a mouse event in SGR form, when the program asked for the mouse.
    fn report(
        &self,
        button: u8,
        position: Point<Pixels>,
        m: Modifiers,
        released: bool,
        cx: &mut App,
    ) -> bool {
        let mode = self.mode(cx);
        if m.shift || !mode.intersects(TermMode::MOUSE_MODE) || !mode.contains(TermMode::SGR_MOUSE)
        {
            return false;
        }
        let (column, row, _) = self.cell_at(position);
        let code = button + 8 * u8::from(m.alt) + 16 * u8::from(m.control);
        let end = if released { 'm' } else { 'M' };
        self.send(
            format!("\x1b[<{code};{};{}{end}", column + 1, row + 1).into_bytes(),
            cx,
        );
        true
    }

    /// The link at a cell: a web link of the model, else a file link resolved for its line.
    fn link_in(
        &self,
        term: &alacritty_terminal::Term<screen::Proxy>,
        at: GridPoint,
    ) -> Option<(Link, Span)> {
        if let Some((uri, span)) = links::web_at(term, at) {
            return Some((Link::Web(uri), span));
        }
        let files = self.files.as_ref()?;
        // Output may have moved another line under the pointer.
        if files.line != links::line_key(term, at) {
            return None;
        }
        files
            .links
            .iter()
            .find(|(_, span)| span.contains(at))
            .cloned()
    }

    fn link_under(&self, at: GridPoint, cx: &App) -> Option<(Link, Span)> {
        let screen = self.screen.as_ref()?.read(cx);
        self.link_in(&screen::term(&screen.model), at)
    }

    fn hover_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((cell, _)) = self.grid_at(position, cx) else {
            return;
        };
        let at = position - self.origin;
        let same = self.hover.as_ref().is_some_and(|h| h.cell == cell);
        self.hover = Some(Hover { cell, at });
        self.resolve_files(cell, cx);
        if !same {
            cx.notify();
        }
    }

    /// Asks the backend which candidates of the line are openable, once per line; only those link.
    fn resolve_files(&mut self, cell: GridPoint, cx: &mut Context<Self>) {
        let Some(screen) = &self.screen else {
            return;
        };
        let (line, candidates) = {
            let term = screen::term(&screen.read(cx).model);
            let line = links::line_key(&term, cell);
            if self.files.as_ref().is_some_and(|f| f.line == line) {
                return;
            }
            (line, links::files_at(&term, cell))
        };
        self.files = Some(Files {
            line: line.clone(),
            links: Vec::new(),
        });
        if candidates.is_empty() {
            return;
        }
        let args = OpenedFilesTerminalResolveArgs {
            terminal_id: self.tab_id.to_string(),
            fallback_cwd: self.cwd(cx),
            paths: candidates.iter().map(|c| c.found.path.clone()).collect(),
        };
        let call = client::call(OPENED_FILES_SERVICE_TERMINAL_RESOLVE, (args,), cx);
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(resolved) => {
                this.update(cx, |this, cx| {
                    this.resolved(line, candidates, resolved.paths, cx)
                })
                .ok();
            }
            Err(error) => kira_core::log::warn(SCOPE, "resolve failed", Some(&error)),
        })
        .detach();
    }

    fn resolved(
        &mut self,
        line: (GridPoint, String),
        candidates: Vec<Candidate>,
        paths: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(files) = self.files.as_mut().filter(|f| f.line == line) else {
            return;
        };
        files.links = candidates
            .into_iter()
            .zip(paths)
            .filter(|(_, abs)| !abs.is_empty())
            .map(|(c, abs)| {
                let link = Link::File {
                    text: line.1[c.found.start..c.found.end].to_owned(),
                    path: c.found.path,
                    line: c.found.line.unwrap_or(0),
                    col: c.found.col.unwrap_or(0),
                    abs,
                };
                (link, c.span)
            })
            .collect();
        cx.notify();
    }

    /// The session's directory, which the backend falls back to for an ended process.
    fn cwd(&self, cx: &mut App) -> String {
        TerminalStore::shared(cx)
            .read(cx)
            .session(&self.tab_id)
            .map(|s| s.cwd.clone())
            .unwrap_or_default()
    }

    fn open_link(&mut self, link: &Link, cx: &mut Context<Self>) {
        match link {
            Link::Web(uri) => {
                kira_core::external::open_url(uri, cx);
            }
            Link::File {
                path, line, col, ..
            } => {
                let args = OpenedFilesTerminalOpenArgs {
                    terminal_id: self.tab_id.to_string(),
                    fallback_cwd: self.cwd(cx),
                    path: path.clone(),
                    line: *line,
                    col: *col,
                };
                let call = client::call(OPENED_FILES_SERVICE_TERMINAL_OPEN, (args,), cx);
                cx.spawn(async move |_, cx| {
                    if let Err(error) = call.await {
                        kira_core::log::warn(SCOPE, "open failed", Some(&error));
                        cx.update(|cx| kira_core::announce::announce(error_text(&error), cx));
                    }
                })
                .detach();
            }
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let Some((at, side)) = self.grid_at(event.position, cx) else {
            return;
        };
        let primary = if kira_core::shortcuts::is_mac(cx) {
            event.modifiers.platform
        } else {
            event.modifiers.control
        };
        if primary && let Some((link, _)) = self.link_under(at, cx) {
            self.open_link(&link, cx);
            return;
        }
        if self.press(0, event.position, event.modifiers, cx) {
            return;
        }
        if let Some(screen) = &self.screen {
            let kind = match event.click_count {
                2 => SelectionType::Semantic,
                3 => SelectionType::Lines,
                _ => SelectionType::Simple,
            };
            screen::term(&screen.read(cx).model).selection = Some(Selection::new(kind, at, side));
            self.selecting = true;
        }
        cx.notify();
    }

    fn press(&mut self, button: u8, at: Point<Pixels>, m: Modifiers, cx: &mut App) -> bool {
        let reported = self.report(button, at, m, false, cx);
        if reported {
            self.pressed = Some(button);
        }
        reported
    }

    fn middle_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.press(1, event.position, event.modifiers, cx);
    }

    fn right_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((at, _)) = self.grid_at(event.position, cx) else {
            return;
        };
        if let Some((link, _)) = self.link_under(at, cx) {
            self.menu = Some((event.position, link));
            self.hover = None;
            cx.notify();
            return;
        }
        self.press(2, event.position, event.modifiers, cx);
    }

    /// Motion, for a program that tracks drags (1002) or every move (1003).
    fn report_motion(&mut self, event: &MouseMoveEvent, cx: &mut App) -> bool {
        let mode = self.mode(cx);
        let wanted = match self.pressed {
            Some(_) => mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION),
            None => mode.contains(TermMode::MOUSE_MOTION),
        };
        if !wanted || self.selecting {
            return false;
        }
        let (column, row, _) = self.cell_at(event.position);
        if self.moved.replace((column, row)) == Some((column, row)) {
            return true;
        }
        let button = 32 + self.pressed.unwrap_or(3);
        self.report(button, event.position, event.modifiers, false, cx)
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.report_motion(event, cx) && self.pressed.is_some() {
            return;
        }
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            if event.pressed_button.is_none() && self.menu.is_none() {
                self.hover_at(event.position, cx);
            }
            return;
        }
        let Some((at, side)) = self.grid_at(event.position, cx) else {
            return;
        };
        if let Some(screen) = &self.screen
            && let Some(selection) = screen::term(&screen.read(cx).model).selection.as_mut()
        {
            selection.update(at, side);
        }
        cx.notify();
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let button = match event.button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            _ => 2,
        };
        if self.pressed == Some(button) {
            self.pressed = None;
            self.report(button, event.position, event.modifiers, true, cx);
        }
        if button == 0 {
            self.selecting = false;
        }
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (_, ch) = self.cell_size();
        self.scrolled += f32::from(event.delta.pixel_delta(ch).y);
        let lines = (self.scrolled / f32::from(ch)) as i32;
        if lines == 0 {
            return;
        }
        self.scrolled -= lines as f32 * f32::from(ch);
        self.hover = None;
        let up = lines > 0;
        let count = lines.unsigned_abs();
        let mode = self.mode(cx);
        if !event.modifiers.shift && mode.intersects(TermMode::MOUSE_MODE) {
            for _ in 0..count {
                let button = if up { 64 } else { 65 };
                self.report(button, event.position, event.modifiers, false, cx);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let arrow: &[u8] = match (mode.contains(TermMode::APP_CURSOR), up) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1bOB",
                (false, true) => b"\x1b[A",
                (false, false) => b"\x1b[B",
            };
            self.send(arrow.repeat(count as usize), cx);
        } else {
            self.scroll(Scroll::Delta(lines), cx);
        }
        cx.notify();
    }

    /// One box per row with its text, for specs; a release build records nothing and draws none.
    fn rows(&self, frame: &Frame) -> Vec<gpui::AnyElement> {
        if !kira_ui::mark::RECORDING {
            return Vec::new();
        }
        let (cw, ch) = self.cell_size();
        frame
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut line = String::new();
                let mut colours = Vec::new();
                for c in row.iter().filter(|c| !c.spacer) {
                    let start = line.len();
                    line.push(c.c);
                    line.push_str(c.marks.as_deref().unwrap_or_default());
                    let style = HighlightStyle {
                        color: Some(c.style.color.into()),
                        ..Default::default()
                    };
                    colours.push((start..line.len(), style));
                }
                line.truncate(line.trim_end().len());
                colours.retain(|(range, _)| range.end <= line.len());
                // Read by specs, painted by the canvas, whose colours it records.
                let cells = unpainted(div())
                    .absolute()
                    .left(px(0.))
                    .top(ch * i as f32)
                    .w(cw * row.len() as f32)
                    .h(ch)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(text(line).highlights(colours));
                drawn(mark("terminal-row", cells), row).into_any_element()
            })
            .collect()
    }

    fn hint(&self, cx: &App) -> Option<gpui::AnyElement> {
        let hover = self.hover.as_ref()?;
        let (link, _) = self.link_under(hover.cell, cx)?;
        let modifier = if kira_core::shortcuts::is_mac(cx) {
            "Cmd"
        } else {
            "Ctrl"
        };
        let line = t(
            cx,
            workbench::TERMINAL_LINK_TOOLTIP,
            &[("modifier", Arg::from(modifier))],
        );
        let (_, ch) = self.cell_size();
        // Two lines and the padding; links sit near the bottom, so flip above the pointer there.
        let tall = ch * 2.0 + px(10.);
        let below = hover.at.y + px(16.);
        let top = if below + tall > self.height {
            (hover.at.y - tall - px(8.)).max(px(0.))
        } else {
            below
        };
        let panel = div()
            .flex_none()
            .flex()
            .flex_col()
            .px_2()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(colours::BORDER.hsla())
            .bg(colours::BG_CHROME.hsla())
            .text_color(colours::FG.hsla())
            .whitespace_nowrap()
            .child(text(link.label().to_owned()))
            .child(text(line));
        // The spacer gives way first, so the panel stays inside the right edge.
        let row = div()
            .absolute()
            .top(top)
            .left_0()
            .right_0()
            .flex()
            .child(div().w(hover.at.x.max(px(0.))).min_w_0())
            .child(mark("terminal-link-hint", panel));
        Some(row.into_any_element())
    }

    fn menu_items(&self, link: &Link, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let say = |message| SharedString::from(t(cx, message, &[]));
        let (open, copy, copied, open_id, copy_id, icon) = match link {
            Link::Web(uri) => (
                say(common::ACTION_OPEN_LABEL),
                say(common::ACTION_COPY_LINK_LABEL),
                uri.clone(),
                "open-link",
                "copy-link",
                "link-external",
            ),
            Link::File { abs, .. } => (
                say(common::ACTION_OPEN_LABEL),
                say(common::ACTION_COPY_PATH_LABEL),
                abs.clone(),
                "open-file",
                "copy-path",
                "file",
            ),
        };
        let (view, link) = (cx.entity(), link.clone());
        vec![
            MenuEntry::item(Row::new(open_id, open).icon(icon), move |_, cx| {
                view.update(cx, |this, cx| this.open_link(&link, cx));
            }),
            MenuEntry::item(Row::new(copy_id, copy).icon("copy"), move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            }),
        ]
    }

    fn footer(&self, cx: &mut App) -> Option<gpui::AnyElement> {
        let session = TerminalStore::shared(cx)
            .read(cx)
            .session(&self.tab_id)
            .map(|s| (s.status, s.error.clone(), s.exit_code))?;
        let (said, colour) = match session {
            (Status::Failed, error, _) => (
                error.unwrap_or_else(|| t(cx, workbench::TERMINAL_START_FAILED_ERROR, &[])),
                colours::ERROR,
            ),
            (Status::Exited, _, code) => (
                t(
                    cx,
                    workbench::TERMINAL_EXITED_STATUS,
                    &[("code", Arg::from(code.unwrap_or(0)))],
                ),
                colours::FG_MUTED,
            ),
            _ => return None,
        };
        let footer = div()
            .flex_none()
            .px_1()
            .py_0p5()
            .text_color(colour.hsla())
            .child(text(said));
        Some(mark("repo-terminal-footer", footer).into_any_element())
    }
}

/// How a run of glyphs is drawn.
struct Pen<'a> {
    metrics: Metrics,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Pen<'_> {
    /// Shapes and paints `text` at a cell position. `advance` forces one cell per glyph.
    fn text(&mut self, text: String, style: Style, at: Point<Pixels>, advance: Option<Pixels>) {
        let mut face = font(self.metrics.family.clone());
        if style.bold {
            face.weight = FontWeight::BOLD;
        }
        if style.italic {
            face.style = FontStyle::Italic;
        }
        kira_ui::mark::painted(&text);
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
        let line = self.window.text_system().shape_line(
            text.into(),
            self.metrics.font_size,
            &[run],
            advance,
        );
        let height = self.metrics.cell.1;
        if let Err(error) = line.paint(at, height, TextAlign::Left, None, self.window, self.cx) {
            kira_core::log::warn(SCOPE, "cannot paint text", Some(&error));
        }
    }

    /// Text still being composed, over the cells at the cursor, underlined.
    fn marked(&mut self, text: String, at: Point<Pixels>, theme: &Theme) {
        let (cw, ch) = self.metrics.cell;
        let width = cw * text.chars().count() as f32;
        self.window
            .paint_quad(fill(Bounds::new(at, size(width, ch)), theme.background));
        let style = Style {
            color: theme.foreground,
            bold: false,
            italic: false,
            underline: true,
            strike: false,
        };
        self.text(text, style, at, None);
    }

    /// `lit` is the focused cursor's blink phase.
    fn frame(
        &mut self,
        frame: &Frame,
        origin: Point<Pixels>,
        theme: &Theme,
        focused: bool,
        lit: bool,
    ) {
        let (cw, ch) = self.metrics.cell;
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
                    self.window
                        .paint_quad(fill(Bounds::new(at(start, y), cells(end - start)), color));
                }
                start = end;
            }
            let cursor = frame
                .cursor
                .filter(|&(_, r)| r == y && (lit || !focused))
                .map(|(c, _)| c);
            // A block with the keyboard, its outline without it, as xterm draws it.
            if let Some(x) = cursor.filter(|&x| x < row.len()) {
                let width = if row[x].wide { 2 } else { 1 };
                let area = Bounds::new(at(x, y), cells(width));
                self.window.paint_quad(if focused {
                    fill(area, theme.foreground)
                } else {
                    outline(area, theme.foreground, BorderStyle::Solid)
                });
            }

            // Then text: plain ASCII of one style as one run, everything else cell by cell, so a
            // fallback glyph of another width cannot shift the cells after it.
            let style_of = |x: usize, c: &Cell| {
                let mut style = c.style;
                if focused && cursor == Some(x) {
                    style.color = theme.background;
                }
                style
            };
            let plain = |c: &Cell| !c.wide && !c.spacer && c.marks.is_none() && c.c.is_ascii();
            let mut x = 0;
            while x < row.len() {
                let style = style_of(x, &row[x]);
                if plain(&row[x]) {
                    let mut text = String::new();
                    let from = x;
                    while x < row.len() && plain(&row[x]) && style_of(x, &row[x]) == style {
                        text.push(row[x].c);
                        x += 1;
                    }
                    if !text.trim().is_empty() || style.underline || style.strike {
                        self.text(text, style, at(from, y), Some(cw));
                    }
                } else {
                    if !row[x].spacer {
                        let mut glyph = String::from(row[x].c);
                        glyph.push_str(row[x].marks.as_deref().unwrap_or_default());
                        self.text(glyph, style, at(x, y), None);
                    }
                    x += 1;
                }
            }
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused_once {
            self.focused_once = true;
            self.watch_focus(window, cx);
            if self.autofocus {
                self.focus.focus(window, cx);
            }
        }
        let metrics = self.measure(window, cx);
        let theme = Theme {
            foreground: colours::FG.hsla().into(),
            background: colours::BG_CHROME.hsla().into(),
            selection: colours::SELECT_TEXT.hsla().into(),
        };
        let frame = self.snapshot(&theme, cx);
        let rows = frame.as_ref().map(|f| self.rows(f)).unwrap_or_default();
        let blinking = frame
            .as_ref()
            .filter(|f| f.blinking)
            .filter(|_| self.focus.is_focused(window) && window.is_window_active())
            .and_then(|f| f.cursor);
        let lit = self.blink(blinking, window, cx);
        let view = cx.entity();
        let (input, focus) = (cx.entity(), self.focus.clone());
        let marked = self.marked.clone();
        let area = canvas(
            move |bounds, _, cx| view.update(cx, |this, cx| this.layout(bounds, cx)),
            move |bounds, (), window, cx| {
                let Some(frame) = frame else {
                    return;
                };
                let origin = bounds.origin;
                let (cw, ch) = metrics.cell;
                let cursor = frame.cursor.map(|(column, row)| {
                    let corner = origin + point(cw * column as f32, ch * row as f32);
                    Bounds::new(corner, size(cw, ch))
                });
                let handler = TerminalInput {
                    view: input,
                    cursor,
                };
                let focused = focus.is_focused(window) && window.is_window_active();
                window.handle_input(&focus, handler, cx);
                let mut pen = Pen {
                    metrics,
                    window,
                    cx,
                };
                pen.frame(&frame, origin, &theme, focused, lit);
                if let (Some(marked), Some(cursor)) = (marked, cursor) {
                    pen.marked(marked, cursor.origin, &theme);
                }
            },
        )
        .size_full();
        let screen = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(area)
            // Where keys and composed text go.
            .child(
                mark(
                    "terminal-input",
                    div().absolute().top_0().left_0().size(px(1.)),
                )
                .text_input("")
                .focus(&self.focus),
            )
            .child(mark(
                "terminal-rows",
                div().absolute().top_0().left_0().size_full().children(rows),
            ))
            .children(self.hint(cx));
        let host = div()
            .id("terminal-host")
            .flex_1()
            .min_h_0()
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::middle_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::wheel))
            // The web's xterm root, for a spec.
            .child(mark("terminal", mark("terminal-screen", screen)));
        let footer = self.footer(cx);
        let menu = self.menu.clone().map(|(at, link)| {
            let view = cx.entity();
            context_menu(at, self.menu_items(&link, cx))
                .top(true)
                .on_close(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.menu = None;
                        cx.notify();
                    });
                })
        });
        div()
            .flex()
            .flex_col()
            .relative()
            .size_full()
            .p_1()
            .bg(colours::BG_CHROME.hsla())
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            // The application menu's Copy and Paste.
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste(cx)))
            .child(mark("repo-terminal-host", host).focus(&self.focus))
            .children(footer)
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, TestAppContext, point, px, size};
    use kira_backend::Backend as _;
    use kira_backend::fake::Fake;

    use super::{BLINK, Metrics, RESIZE_DELAY, TerminalView};
    use crate::screen;

    #[gpui::test]
    fn a_blink_stops_once_its_view_is_not_drawn(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| gpui::Empty);
        let view = cx.update(|cx| {
            let fake = Fake::new();
            kira_query::client::install(fake.clone(), cx);
            kira_query::hub::install(fake.events(), cx);
            TerminalView::new("t", cx)
        });
        window
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| view.blink(Some((0, 0)), window, cx))
            })
            .ok();
        let tick = || {
            cx.executor().advance_clock(BLINK);
            cx.run_until_parked();
            view.read_with(cx, |view, _| view.blink.as_ref().map(|b| b.lit))
        };
        assert_eq!(tick(), Some(false));
        assert_eq!(tick(), None);
    }

    #[gpui::test]
    fn redraws_do_not_restart_the_resize_wait(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let view = cx.update(|cx| {
            kira_query::client::install(fake.clone(), cx);
            kira_query::hub::install(fake.events(), cx);
            let view = TerminalView::new("t", cx);
            let screen = screen::screen("t", "", cx);
            view.update(cx, |view, _| {
                view.screen = Some(screen);
                view.metrics = Some(Metrics {
                    stack: String::new(),
                    family: "".into(),
                    font_size: px(13.),
                    cell: (px(10.), px(20.)),
                });
            });
            view
        });
        let mut draw = |width: f32| {
            let area = Bounds::new(point(px(0.), px(0.)), size(px(width), px(400.)));
            view.update(cx, |view, cx| view.layout(area, cx));
            cx.executor().advance_clock(RESIZE_DELAY / 2);
            cx.run_until_parked();
            view.read_with(cx, |view, _| view.grid.0)
        };
        let narrow = (0..4).map(|_| draw(500.)).last().unwrap_or_default();
        assert!(narrow > 0, "output redraws held the resize back");
        // Back to the size in force before the wait ends: nothing changes.
        draw(900.);
        let after = (0..4).map(|_| draw(500.)).last().unwrap_or_default();
        assert_eq!(after, narrow);
    }
}
