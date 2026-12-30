//! Menus: item, submenu, radio group, checkbox row, label and separator, with detail line, hint,
//! shortcut text and swatch; and the same menu opened at a point.
//!
//! `gpui-component`'s `PopupMenu` draws its rows inside the library, so a spec cannot find a row by
//! test id, and it has no radio group or per-row hint. This menu is drawn from plain `MenuEntry`
//! data. Keys: Up and Down move over enabled rows with wrap, Home and End jump, Right or Enter
//! opens a submenu, Left closes it, Enter or Space runs, Escape closes the open submenu and then
//! the menu. The menu closes before an item runs, so an item may move focus.
//!
//! A menu taller than the window scrolls; an open submenu is drawn above the scrolled rows.
//!
//! A submenu opens to the right of its row, or to the left when only that side has room.

use crate::ThumbsOf as _;
use crate::controls::colour_dot;
use crate::layout::column;
use crate::overlay::DelayedTooltip as _;
use crate::{Space, Width};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Anchor, AnyElement, App, ClickEvent, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, Point, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled, Toggled, Window, canvas, div, point, px,
};

use crate::icon::icon;
use crate::mark::{Widget, caps, mark, text};
use crate::overlay::Callback;
use crate::overlay::chrome::open_focus;
use crate::overlay::float::{Hosting, Layer, Order, Place, Press, beside, float, raised_above};
use crate::overlay::nav::{Step, step};
use crate::overlay::parts::plain_key;
use crate::overlay::surface::Surface as _;
use crate::overlay::tooltip::{TooltipCard, tooltip, tooltip_of};
use crate::setters::setters;
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{Colour, colours, lengths};

/// What every kind of row shows.
#[derive(Clone, Default)]
pub struct Row {
    pub id: SharedString,
    /// Test handle; defaults to `menu-item-<id>`.
    pub test_id: Option<SharedString>,
    pub label: SharedString,
    pub detail: Option<SharedString>,
    pub icon: Option<SharedString>,
    pub swatch: Option<Colour>,
    /// Draws the no-colour swatch.
    pub swatch_none: bool,
    /// Why the row is disabled or what it does; shown as a tooltip and kept as text a spec reads.
    pub hint: Option<SharedString>,
    /// A card of its own instead of the plain hint as the tooltip.
    pub card: Option<TooltipCard>,
    /// The printed key chord.
    pub shortcut: Option<SharedString>,
    pub disabled: bool,
}

setters!(Row {
    detail: opt_text,
    icon: opt_text,
    swatch: opt(Colour),
    swatch_none: val(bool),
    hint: opt_text,
    card: opt(TooltipCard),
    shortcut: opt_text,
    disabled: val(bool),
    test_id: opt_text,
});

impl Row {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    fn testid(&self) -> SharedString {
        self.test_id
            .clone()
            .unwrap_or_else(|| format!("menu-item-{}", self.id).into())
    }
}

#[derive(Clone)]
pub struct RadioOption {
    pub row: Row,
    /// Unique within the group; `None` is the "none" option.
    pub value: Option<SharedString>,
    /// Reselecting the current option does nothing unless set.
    pub rerun: bool,
    pub run: Option<Callback>,
}

#[derive(Clone)]
pub enum RadioRow {
    Option(Box<RadioOption>),
    Separator,
}

#[derive(Clone)]
pub enum MenuEntry {
    Item {
        row: Box<Row>,
        danger: bool,
        run: Option<Callback>,
    },
    Submenu {
        row: Box<Row>,
        items: Vec<MenuEntry>,
    },
    Separator,
    /// `value` marks the current option.
    Radio {
        id: SharedString,
        value: Option<SharedString>,
        rows: Vec<RadioRow>,
    },
    Checkbox {
        row: Box<Row>,
        checked: bool,
        /// For a facet list toggled several times in a row.
        keep_open: bool,
        run: Option<Callback>,
    },
    Label(SharedString),
    /// A label of several lines in their own case, as a path with what it is for.
    Note {
        testid: SharedString,
        lines: Vec<NoteLine>,
    },
}

#[derive(Clone)]
pub struct NoteLine {
    pub text: SharedString,
    pub colour: Colour,
}

impl MenuEntry {
    pub fn item(row: Row, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self::Item {
            row: Box::new(row),
            danger: false,
            run: Some(std::rc::Rc::new(run)),
        }
    }

    #[must_use]
    pub fn danger(mut self) -> Self {
        if let Self::Item { danger, .. } = &mut self {
            *danger = true;
        }
        self
    }

    pub fn submenu(row: Row, items: Vec<MenuEntry>) -> Self {
        Self::Submenu {
            row: Box::new(row),
            items,
        }
    }

    pub fn checkbox(
        row: Row,
        checked: bool,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Checkbox {
            row: Box::new(row),
            checked,
            keep_open: false,
            run: Some(std::rc::Rc::new(run)),
        }
    }

    pub fn radio(id: impl Into<SharedString>, value: Option<&str>, rows: Vec<RadioRow>) -> Self {
        Self::Radio {
            id: id.into(),
            value: value.map(|v| v.to_owned().into()),
            rows,
        }
    }
}

impl RadioRow {
    pub fn option(
        row: Row,
        value: Option<&str>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Option(Box::new(RadioOption {
            row,
            value: value.map(|v| v.to_owned().into()),
            rerun: false,
            run: Some(std::rc::Rc::new(run)),
        }))
    }
}

/// What a row does when reached by key or click.
enum Act<'a> {
    Run {
        run: Option<&'a Callback>,
        close: bool,
    },
    Open(&'a [MenuEntry]),
}

struct Nav<'a> {
    enabled: bool,
    act: Act<'a>,
}

/// The rows that take the highlight, in order: separators and labels are skipped.
fn navigable(items: &[MenuEntry]) -> Vec<Nav<'_>> {
    let mut out = Vec::new();
    for entry in items {
        match entry {
            MenuEntry::Item { row, run, .. } => out.push(Nav {
                enabled: !row.disabled,
                act: Act::Run {
                    run: run.as_ref(),
                    close: true,
                },
            }),
            MenuEntry::Submenu { row, items } => out.push(Nav {
                enabled: !row.disabled,
                act: Act::Open(items),
            }),
            MenuEntry::Checkbox {
                row,
                keep_open,
                run,
                ..
            } => out.push(Nav {
                enabled: !row.disabled,
                act: Act::Run {
                    run: run.as_ref(),
                    close: !keep_open,
                },
            }),
            MenuEntry::Radio { value, rows, .. } => {
                for radio in rows {
                    let RadioRow::Option(option) = radio else {
                        continue;
                    };
                    let current = option.value == *value && !option.rerun;
                    out.push(Nav {
                        enabled: !option.row.disabled,
                        act: Act::Run {
                            run: if current { None } else { option.run.as_ref() },
                            close: true,
                        },
                    });
                }
            }
            MenuEntry::Separator | MenuEntry::Label(_) | MenuEntry::Note { .. } => {}
        }
    }
    out
}

/// What a key did.
pub enum Outcome {
    /// Not a menu key: let it propagate.
    Ignored,
    /// Moved the highlight or a submenu.
    Handled,
    Close,
    Run {
        run: Option<Callback>,
        close: bool,
    },
}

/// Highlight and open submenus of one menu.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct MenuState {
    /// Rows whose submenus are open, one per level; each stays highlighted.
    open: Vec<usize>,
    /// The highlighted row of the deepest open level.
    cursor: Option<usize>,
    /// A key moved the highlight: the next draw scrolls it into view.
    reveal: bool,
}

impl MenuState {
    fn level<'a>(&self, root: &'a [MenuEntry]) -> &'a [MenuEntry] {
        let mut items = root;
        for &at in &self.open {
            match navigable(items).get(at).map(|nav| &nav.act) {
                Some(Act::Open(children)) => items = children,
                _ => break,
            }
        }
        items
    }

    fn highlight(&self, depth: usize) -> Option<usize> {
        self.open
            .get(depth)
            .copied()
            .or(if depth == self.open.len() {
                self.cursor
            } else {
                None
            })
    }

    fn open_at(&mut self, root: &[MenuEntry], at: usize) -> bool {
        let items = self.level(root);
        let navs = navigable(items);
        let Some(Nav {
            enabled: true,
            act: Act::Open(children),
        }) = navs.get(at)
        else {
            return false;
        };
        let enabled: Vec<bool> = navigable(children).iter().map(|nav| nav.enabled).collect();
        let first = step(&enabled, None, Step::Next);
        self.open.push(at);
        self.cursor = first;
        true
    }

    /// Applies a key to the menu at `root`.
    pub fn key(&mut self, root: &[MenuEntry], key: &str) -> Outcome {
        let items = self.level(root);
        let navs = navigable(items);
        let enabled: Vec<bool> = navs.iter().map(|nav| nav.enabled).collect();
        let go = |s: &mut Self, to: Step| {
            if let Some(i) = step(&enabled, s.cursor, to) {
                s.cursor = Some(i);
            }
            Outcome::Handled
        };
        match key {
            "down" => go(self, Step::Next),
            "up" => go(self, Step::Prev),
            "home" => go(self, Step::First),
            "end" => go(self, Step::Last),
            "right" => {
                if let Some(at) = self.cursor {
                    self.open_at(root, at);
                }
                Outcome::Handled
            }
            "left" => {
                if let Some(at) = self.open.pop() {
                    self.cursor = Some(at);
                }
                Outcome::Handled
            }
            "escape" | "tab" => Outcome::Close,
            "enter" | "space" => {
                let Some(at) = self.cursor else {
                    return Outcome::Handled;
                };
                match navs.get(at) {
                    Some(Nav {
                        enabled: true,
                        act: Act::Run { run, close },
                    }) => Outcome::Run {
                        run: run.cloned(),
                        close: *close,
                    },
                    Some(Nav {
                        enabled: true,
                        act: Act::Open(_),
                    }) => {
                        self.open_at(root, at);
                        Outcome::Handled
                    }
                    _ => Outcome::Handled,
                }
            }
            _ => Outcome::Ignored,
        }
    }

    /// Row `at` of level `depth` holds the focus, so the next key starts there.
    fn take(&mut self, depth: usize, at: usize) {
        if self.open.len() != depth || self.cursor != Some(at) {
            self.open.truncate(depth);
            self.cursor = Some(at);
        }
    }

    /// The pointer moved onto row `at` of level `depth`.
    fn hover(&mut self, root: &[MenuEntry], depth: usize, at: usize) {
        self.reveal = false;
        if self.highlight(depth) == Some(at) && self.open.len() > depth {
            return;
        }
        self.open.truncate(depth);
        self.cursor = Some(at);
        self.open_at(root, at);
    }
}

#[derive(IntoElement)]
pub struct Menu {
    testid: SharedString,
    items: Vec<MenuEntry>,
    /// Set when a host holds the layer's slot.
    top: Option<bool>,
    layer: Option<Layer>,
    autofocus: bool,
    on_close: Option<Callback>,
}

/// A menu of `items`; `testid` is `context-menu` for a context menu.
pub fn menu(testid: impl Into<SharedString>, items: Vec<MenuEntry>) -> Menu {
    Menu {
        testid: testid.into(),
        items,
        top: None,
        layer: None,
        autofocus: true,
        on_close: None,
    }
}

setters!(Menu {
    /// Takes the focus when it first shows. Off for a menu drawn in the gallery.
    autofocus: val(bool),
    /// Escape, Tab and every run that closes the menu. The host closes it and returns focus.
    on_close: cb,
});

impl Menu {
    /// The host holds the layer's slot; without this a context menu joins the stack itself.
    #[must_use]
    pub fn top(mut self, on: bool) -> Self {
        self.top = Some(on);
        self
    }
}

/// One focus handle per row of the open levels, by level and row.
#[derive(Default)]
struct RowFocus(HashMap<(usize, usize), FocusHandle>);

impl RowFocus {
    fn ensure(&mut self, depth: usize, at: usize, cx: &mut App) -> FocusHandle {
        self.0
            .entry((depth, at))
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn ensure_open(&mut self, root: &[MenuEntry], open: &[usize], cx: &mut App) {
        let mut items = root;
        for depth in 0..=open.len() {
            let navs = navigable(items);
            for at in 0..navs.len() {
                self.ensure(depth, at, cx);
            }
            match open
                .get(depth)
                .and_then(|&at| navs.get(at))
                .map(|nav| &nav.act)
            {
                Some(Act::Open(children)) => items = children,
                _ => break,
            }
        }
    }

    fn focused(&self, window: &Window) -> Option<(usize, usize)> {
        self.0
            .iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(at, _)| *at)
    }
}

#[derive(Clone)]
struct Ctx {
    rows: Entity<RowFocus>,
    /// The menu's own handle.
    focus: FocusHandle,
    handles: std::rc::Rc<HashMap<(usize, usize), FocusHandle>>,
    scrolls: Scrolls,
    /// Level and row to bring into view in this draw.
    reveal: Option<(usize, usize)>,
    testid: SharedString,
    items: std::rc::Rc<Vec<MenuEntry>>,
    state: Entity<MenuState>,
    snapshot: MenuState,
    on_close: Option<Callback>,
    window_width: Pixels,
}

impl Ctx {
    fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(close) = &self.on_close {
            close(window, cx);
        }
    }
}

const SUB_OFFSET: f32 = 2.0;
const MENU_MIN_WIDTH: f32 = 192.0;
const SWATCH: f32 = 10.0;

/// The scroll position of each open level.
#[derive(Clone, Default)]
struct Scrolls(Rc<RefCell<Vec<ScrollHandle>>>);

impl Scrolls {
    fn level(&self, depth: usize) -> ScrollHandle {
        let mut levels = self.0.borrow_mut();
        if levels.len() <= depth {
            levels.resize_with(depth + 1, ScrollHandle::new);
        }
        levels[depth].clone()
    }
}

/// An unseen child of a row that moves its level the least needed to show the row.
fn bring_into_view(scroll: ScrollHandle) -> impl IntoElement {
    canvas(
        move |row, window, _| {
            let view = scroll.bounds();
            let by = if row.top() < view.top() {
                view.top() - row.top()
            } else if row.bottom() > view.bottom() {
                view.bottom() - row.bottom()
            } else {
                return;
            };
            let offset = scroll.offset();
            scroll.set_offset(point(offset.x, offset.y + by));
            window.request_animation_frame();
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = open_focus(&self.testid, self.autofocus, window, cx);
        let state = window.use_keyed_state(
            SharedString::from(format!("{}:state", self.testid)),
            cx,
            |_, _| MenuState::default(),
        );
        let scrolls = window.use_keyed_state(
            SharedString::from(format!("{}:scrolls", self.testid)),
            cx,
            |_, _| Scrolls::default(),
        );
        let scrolls = scrolls.read(cx).clone();
        // Taken without a notify, so a wheel scroll afterwards stays where it went.
        let reveal = state.update(cx, |state, _| {
            std::mem::take(&mut state.reveal)
                .then(|| state.cursor.map(|at| (state.open.len(), at)))
                .flatten()
        });
        let rows = window.use_keyed_state(
            SharedString::from(format!("{}:rows", self.testid)),
            cx,
            |_, _| RowFocus::default(),
        );
        let open = state.read(cx).open.clone();
        let handles = rows.update(cx, |rows, cx| {
            rows.ensure_open(&self.items, &open, cx);
            std::rc::Rc::new(rows.0.clone())
        });
        let ctx = Ctx {
            rows,
            focus: focus.clone(),
            handles,
            scrolls: scrolls.clone(),
            reveal,
            testid: self.testid.clone(),
            items: std::rc::Rc::new(self.items),
            snapshot: state.read(cx).clone(),
            state,
            on_close: self.on_close,
            window_width: window.viewport_size().width,
        };
        let key_ctx = ctx.clone();
        let (top, layer) = (self.top.unwrap_or(true), self.layer);
        let max_height = window.viewport_size().height - px(2.0 * lengths::S_1);
        let panel = div()
            .id(SharedString::from(format!("{}:panel", self.testid)))
            .menu_surface()
            .max_h(max_height)
            .overflow_y_scroll()
            .track_scroll(&scrolls.level(0))
            .track_focus(&focus)
            .on_key_down(move |event, window, cx| {
                let top = layer.as_ref().map_or(top, |layer| layer.is_top(cx));
                let Some(key) = plain_key(event).filter(|_| top) else {
                    return;
                };
                let held = key_ctx.rows.read(cx).focused(window);
                let outcome = key_ctx.state.update(cx, |state, cx| {
                    if let Some((depth, at)) = held {
                        state.take(depth, at);
                    }
                    let outcome = state.key(&key_ctx.items, key);
                    state.reveal = true;
                    cx.notify();
                    outcome
                });
                // The state lease ended: a callback may touch any entity.
                match outcome {
                    Outcome::Ignored => return,
                    // The focus follows the highlight.
                    Outcome::Handled => {
                        let state = key_ctx.state.read(cx);
                        if let Some((depth, at)) = state.cursor.map(|at| (state.open.len(), at)) {
                            let handle = key_ctx
                                .rows
                                .update(cx, |rows, cx| rows.ensure(depth, at, cx));
                            window.focus(&handle, cx);
                        }
                    }
                    Outcome::Close => key_ctx.close(window, cx),
                    Outcome::Run { run, close } => {
                        if close {
                            key_ctx.close(window, cx);
                        }
                        if let Some(run) = run {
                            run(window, cx);
                        }
                    }
                }
                cx.stop_propagation();
            })
            .child(level(&ctx, &ctx.items, 0, max_height))
            .thumbs_of(&scrolls.level(0));
        mark(self.testid, panel)
            .data("slot", "dropdown-menu-content")
            .focus(&focus)
            .widget(Widget {
                role: Some(Role::Menu),
                ..Widget::default()
            })
    }
}

/// A rule across the menu, edge to edge of its surface.
fn separator() -> gpui::Div {
    div()
        .h(px(lengths::BORDER_WIDTH))
        .mx(px(-lengths::S_2))
        .my(px(lengths::S_2))
        .bg(colours::BORDER.hsla())
}

/// One surface of rows; a submenu is another, nested in its row.
fn level(ctx: &Ctx, items: &[MenuEntry], depth: usize, max_height: Pixels) -> AnyElement {
    let highlighted = ctx.snapshot.highlight(depth);
    let mut at = 0usize;
    let mut rows: Vec<AnyElement> = Vec::new();
    for entry in items {
        match entry {
            MenuEntry::Separator => rows.push(
                mark("menu-separator", separator())
                    .data("slot", "dropdown-menu-separator")
                    .into_any_element(),
            ),
            MenuEntry::Label(label) => rows.push(
                mark(
                    "menu-label",
                    div()
                        .px(px(lengths::S_2))
                        .py(px(lengths::S_1))
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(caps(label.clone())),
                )
                .into_any_element(),
            ),
            MenuEntry::Note { testid, lines } => {
                let lines = lines.iter().map(|line| {
                    div()
                        .min_w_0()
                        .text_color(line.colour.hsla())
                        .truncated(Truncate::Start)
                        .child(text(line.text.clone()))
                });
                let note = column(Space::S1)
                    .max_w(Width::W80.px())
                    .px(px(lengths::S_2))
                    .py(px(lengths::S_1))
                    .text_scale(TextSize::Sm)
                    .children(lines);
                rows.push(mark(testid.clone(), note).into_any_element());
            }
            MenuEntry::Item { row, danger, run } => {
                let kind = Kind::Item { danger: *danger };
                rows.push(row_el(
                    ctx,
                    Cell {
                        depth,
                        at,
                        row,
                        kind,
                        highlighted: highlighted == Some(at),
                        run: run.clone(),
                        closes: true,
                        extra: Extra::None,
                    },
                ));
                at += 1;
            }
            MenuEntry::Checkbox {
                row,
                checked,
                keep_open,
                run,
            } => {
                let kind = Kind::Check { checked: *checked };
                rows.push(row_el(
                    ctx,
                    Cell {
                        depth,
                        at,
                        row,
                        kind,
                        highlighted: highlighted == Some(at),
                        run: run.clone(),
                        closes: !keep_open,
                        extra: Extra::None,
                    },
                ));
                at += 1;
            }
            MenuEntry::Submenu {
                row,
                items: children,
            } => {
                let open = ctx.snapshot.open.get(depth) == Some(&at);
                // Deferred: the scrolling parent would clip it.
                let sub = open.then(|| {
                    let parent = ctx.scrolls.level(depth).bounds();
                    let measured = ctx.scrolls.level(depth + 1).bounds().size.width;
                    let needed = measured.max(px(MENU_MIN_WIDTH)) + px(SUB_OFFSET);
                    let flip = parent.right() + needed > ctx.window_width - px(lengths::S_1)
                        && parent.left() - needed >= px(lengths::S_1);
                    let slot = div()
                        .absolute()
                        .top(px(-lengths::S_2))
                        .w(px(MENU_MIN_WIDTH));
                    let floating = beside(flip, px(MENU_MIN_WIDTH), px(lengths::S_1));
                    let slot = if flip {
                        slot.right_full().mr(px(SUB_OFFSET))
                    } else {
                        slot.left_full().ml(px(SUB_OFFSET))
                    };
                    slot.child(raised_above(
                        Order::Menu,
                        depth + 1,
                        floating.child(submenu(ctx, children, depth + 1, max_height)),
                    ))
                    .into_any_element()
                });
                rows.push(row_el(
                    ctx,
                    Cell {
                        depth,
                        at,
                        row,
                        kind: Kind::Sub { open },
                        highlighted: highlighted == Some(at) || open,
                        run: None,
                        closes: false,
                        extra: Extra::Submenu(sub),
                    },
                ));
                at += 1;
            }
            MenuEntry::Radio {
                id,
                value,
                rows: options,
            } => {
                let mut group = Vec::new();
                for option in options {
                    match option {
                        RadioRow::Separator => group.push(separator().into_any_element()),
                        RadioRow::Option(option) => {
                            let current = option.value == *value;
                            let run = (!current || option.rerun)
                                .then(|| option.run.clone())
                                .flatten();
                            group.push(row_el(
                                ctx,
                                Cell {
                                    depth,
                                    at,
                                    row: &option.row,
                                    kind: Kind::Radio { current },
                                    highlighted: highlighted == Some(at),
                                    run,
                                    closes: true,
                                    extra: Extra::Value(option.value.clone()),
                                },
                            ));
                            at += 1;
                        }
                    }
                }
                rows.push(
                    mark(
                        format!("menu-radio-{id}"),
                        div().flex().flex_col().children(group),
                    )
                    .widget(Widget {
                        role: Some(Role::RadioGroup),
                        ..Widget::default()
                    })
                    .into_any_element(),
                );
            }
        }
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .children(rows)
        .into_any_element()
}

/// The floating box of a menu level.
trait MenuSurface: Styled + Sized {
    fn menu_surface(self) -> Self {
        self.flex()
            .flex_col()
            .min_w(px(MENU_MIN_WIDTH))
            .p(px(lengths::S_2))
            .floating_surface()
            .text_scale(TextSize::Md)
    }
}

impl<T: Styled + Sized> MenuSurface for T {}

/// A submenu's surface; a context menu's is marked `context-submenu`.
fn submenu(ctx: &Ctx, items: &[MenuEntry], depth: usize, max_height: Pixels) -> AnyElement {
    let panel = surface(ctx, items, depth, max_height);
    if ctx.testid != "context-menu" {
        return panel;
    }
    mark("context-submenu", panel)
        .widget(Widget {
            role: Some(Role::Menu),
            ..Widget::default()
        })
        .into_any_element()
}

fn surface(ctx: &Ctx, items: &[MenuEntry], depth: usize, max_height: Pixels) -> AnyElement {
    div()
        .id(SharedString::from(format!("{}:sub:{depth}", ctx.testid)))
        .menu_surface()
        .max_h(max_height)
        .overflow_y_scroll()
        .track_scroll(&ctx.scrolls.level(depth))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .child(level(ctx, items, depth, max_height))
        .thumbs_of(&ctx.scrolls.level(depth))
        .into_any_element()
}

/// What a row carries besides itself.
enum Extra {
    None,
    /// A radio option's value (`data-value`).
    Value(Option<SharedString>),
    /// The open submenu panel.
    Submenu(Option<AnyElement>),
}

#[derive(Clone, Copy)]
enum Kind {
    Item { danger: bool },
    Check { checked: bool },
    Radio { current: bool },
    Sub { open: bool },
}

/// One drawn row: where it sits and what it does.
struct Cell<'a> {
    depth: usize,
    at: usize,
    row: &'a Row,
    kind: Kind,
    highlighted: bool,
    run: Option<Callback>,
    closes: bool,
    extra: Extra,
}

fn row_el(ctx: &Ctx, cell: Cell<'_>) -> AnyElement {
    let Cell {
        depth,
        at,
        row,
        kind,
        highlighted,
        run,
        closes,
        extra,
    } = cell;
    let testid = row.testid();
    let disabled = row.disabled;
    let danger = matches!(kind, Kind::Item { danger: true });
    let id = SharedString::from(format!("{}:{}:{}", ctx.testid, depth, at));
    let opens = matches!(kind, Kind::Sub { .. });
    let (hover_ctx, click_ctx) = (ctx.clone(), ctx.clone());

    let leading = div()
        .size(px(lengths::ICON_BOX))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when_some(row.icon.clone(), |el, name| {
            let glyph = icon(name).size(lengths::T_LG);
            // Muted beside its label, except where the row's own ink says more.
            el.child(if danger || disabled {
                glyph
            } else {
                glyph.ink(colours::FG_MUTED.hsla())
            })
        })
        .when(row.swatch.is_some() || row.swatch_none, |el| {
            let dot = mark("menu-swatch", colour_dot(SWATCH, row.swatch));
            el.child(match row.swatch {
                Some(_) => dot,
                None => dot.data("class", "swatch-none"),
            })
        });
    let label = div()
        .flex_1()
        .min_w_0()
        .child(mark(
            "menu-label",
            div()
                .truncated(Truncate::End)
                .child(text(row.label.clone())),
        ))
        .when_some(row.detail.clone(), |el, detail| {
            el.child(
                div()
                    .truncated(Truncate::End)
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(detail)),
            )
        });
    let trailing = match kind {
        Kind::Check { checked: true } | Kind::Radio { current: true } => {
            Some(div().flex_none().child(icon("check")).into_any_element())
        }
        Kind::Sub { .. } => Some(
            div()
                .flex_none()
                .child(icon("chevron-right"))
                .into_any_element(),
        ),
        _ => None,
    };
    let shortcut = row.shortcut.clone().map(|s| {
        mark(
            format!("{}-shortcut", row.testid()),
            div()
                .flex_none()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .child(text(s)),
        )
        .data("slot", "dropdown-menu-shortcut")
    });
    let hint_text = row.hint.clone().map(|hint| {
        // Text a spec reads and a screen reader would; the sighted user gets the tooltip.
        mark(
            format!("{testid}-reason"),
            div().size(px(1.0)).overflow_hidden().child(text(hint)),
        )
    });

    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .list_row()
        .px(px(lengths::S_3))
        .gap(px(lengths::S_3))
        .when(highlighted && !disabled, |el| {
            el.bg(colours::BG_INPUT.hsla())
        })
        .when(danger, |el| el.text_color(colours::ERROR.hsla()))
        .when(disabled, |el| el.text_color(colours::FG_SUBTLE.hsla()))
        .when(row.detail.is_some(), |el| el.h_auto().py(px(lengths::S_1)))
        .child(leading)
        .child(label)
        .children(shortcut)
        .children(trailing)
        .children(hint_text);
    if ctx.reveal == Some((depth, at)) {
        el = el
            .relative()
            .child(bring_into_view(ctx.scrolls.level(depth)));
    }
    let handle = ctx.handles.get(&(depth, at)).filter(|_| !disabled);
    if let Some(handle) = handle {
        el = el.track_focus(handle);
    }
    el = el.on_hover(move |hovered, window, cx| {
        if *hovered && !disabled {
            // The pointer owns the highlight now: no row keeps the focus behind it.
            if hover_ctx.rows.read(cx).focused(window).is_some() {
                window.focus(&hover_ctx.focus, cx);
            }
            let items = hover_ctx.items.clone();
            hover_ctx.state.update(cx, |state, cx| {
                state.hover(&items, depth, at);
                cx.notify();
            });
        }
    });
    if !disabled && !opens {
        el = el.on_click(move |event, window, cx| {
            // GPUI also clicks on the key's release; the menu's key handler already ran the row.
            if matches!(event, ClickEvent::Keyboard(_)) {
                return;
            }
            if closes {
                click_ctx.close(window, cx);
            }
            if let Some(run) = &run {
                run(window, cx);
            }
        });
    }
    if let Some(card) = row.card.clone() {
        el = el.delayed_tooltip(tooltip_of(card));
    } else if let Some(hint) = row.hint.clone() {
        el = el.delayed_tooltip(tooltip(hint, None));
    }

    let widget_role = match kind {
        Kind::Check { .. } => Role::MenuItemCheckBox,
        Kind::Radio { .. } => Role::MenuItemRadio,
        _ => Role::MenuItem,
    };
    let mut el = el.role(widget_role).aria_selected(highlighted && !disabled);
    match kind {
        Kind::Check { checked } | Kind::Radio { current: checked } => {
            el = el.aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            });
        }
        Kind::Sub { open } => el = el.aria_expanded(open),
        Kind::Item { .. } => {}
    }
    let mut marked = mark(testid, el);
    if let Some(handle) = handle {
        marked = marked.focus(handle);
    }
    let mut marked = marked.highlighted(highlighted && !disabled).widget(Widget {
        disabled,
        role: Some(widget_role),
        label: Some(row.label.clone()),
        ..Widget::default()
    });
    if danger {
        marked = marked.variant("danger");
    }
    if disabled {
        marked = marked.data("disabled", "");
    }
    if opens {
        marked = marked.data("haspopup", "menu");
    }
    if row.hint.is_some() {
        marked = marked.data("describedby", format!("{}-reason", row.testid()));
    }
    let sub = match extra {
        Extra::Value(Some(value)) => {
            marked = marked.data("value", value);
            None
        }
        Extra::Submenu(sub) => sub,
        _ => None,
    };
    let item = marked.into_any_element();
    match sub {
        Some(sub) => div().relative().child(item).child(sub).into_any_element(),
        None => item,
    }
}

/// A menu opened at a point of the window, with an invisible backdrop over the window that
/// closes it.
#[derive(IntoElement)]
pub struct ContextMenu {
    menu: Menu,
    at: Point<Pixels>,
    align_end: bool,
}

pub fn context_menu(at: Point<Pixels>, items: Vec<MenuEntry>) -> ContextMenu {
    ContextMenu {
        menu: menu("context-menu", items),
        at,
        align_end: false,
    }
}

impl ContextMenu {
    /// The menu's right edge is at the point, as a dropdown aligned to its trigger's end.
    #[must_use]
    pub fn align_end(mut self, on: bool) -> Self {
        self.align_end = on;
        self
    }

    /// A menu a spec reads by its own test id instead of `context-menu`.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.menu.testid = testid.into();
        self
    }

    #[must_use]
    pub fn top(mut self, on: bool) -> Self {
        self.menu = self.menu.top(on);
        self
    }

    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.menu = self.menu.on_close(f);
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let close = self.menu.on_close.clone();
        let id = self.menu.testid.clone();
        let hosting = match (self.menu.top, &close) {
            (Some(top), _) => Hosting::Told(top),
            (None, Some(_)) => Hosting::Own,
            (None, None) => Hosting::Bare,
        };
        let layer = Layer::hold(&id, hosting, true, None, window, cx);
        let mut menu = self.menu;
        menu.layer = Some(layer.clone());
        // Flips about the point where it does not fit, as the web's menu does.
        let place = Place::At {
            point: self.at,
            corner: if self.align_end {
                Anchor::TopRight
            } else {
                Anchor::TopLeft
            },
            gap: px(0.0),
            margin: None,
        };
        let mut floating = float(id, Order::Menu, place)
            .press(Press::Swallow)
            .closes(close)
            .child(
                // A press on the menu is not a press on the backdrop.
                div()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .child(menu),
            );
        floating.layer = Some(layer);
        floating.escape = false;
        floating.backdrop_id = "context-menu-backdrop";
        floating
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, disabled: bool) -> MenuEntry {
        MenuEntry::item(Row::new(id, id).disabled(disabled), |_, _| {})
    }

    fn tree() -> Vec<MenuEntry> {
        vec![
            item("a", false),
            MenuEntry::Separator,
            MenuEntry::submenu(
                Row::new("more", "More"),
                vec![item("off", true), item("b", false), item("c", false)],
            ),
            item("d", false),
        ]
    }

    #[test]
    fn escape_closes_every_level_and_left_one() {
        let items = tree();
        let mut state = MenuState::default();
        state.key(&items, "down");
        state.key(&items, "down");
        assert!(matches!(state.key(&items, "right"), Outcome::Handled));
        // The submenu opens on its first enabled row.
        assert_eq!(state.open, vec![1]);
        assert_eq!(state.cursor, Some(1));
        assert!(matches!(state.key(&items, "left"), Outcome::Handled));
        assert!(state.open.is_empty());
        assert_eq!(state.cursor, Some(1));
        state.key(&items, "right");
        assert!(matches!(state.key(&items, "escape"), Outcome::Close));
    }

    #[test]
    fn enter_runs_the_highlighted_row_and_skips_disabled() {
        let items = tree();
        let mut state = MenuState::default();
        state.key(&items, "down");
        state.key(&items, "right");
        assert!(state.open.is_empty(), "a plain item opens nothing");
        match state.key(&items, "enter") {
            Outcome::Run { run, close } => assert!(run.is_some() && close),
            _ => panic!("enter runs"),
        }
        assert!(matches!(state.key(&items, "x"), Outcome::Ignored));
    }

    #[test]
    fn reselecting_the_current_radio_option_runs_nothing() {
        let items = vec![MenuEntry::radio(
            "sort",
            Some("name"),
            vec![
                RadioRow::option(Row::new("n", "Name"), Some("name"), |_, _| {}),
                RadioRow::option(Row::new("s", "Size"), Some("size"), |_, _| {}),
            ],
        )];
        let mut state = MenuState::default();
        state.key(&items, "down");
        match state.key(&items, "enter") {
            Outcome::Run { run, close } => assert!(run.is_none() && close),
            _ => panic!("enter selects"),
        }
        state.key(&items, "down");
        match state.key(&items, "enter") {
            Outcome::Run { run, .. } => assert!(run.is_some()),
            _ => panic!("enter selects"),
        }
    }

    #[test]
    fn hover_opens_a_submenu_and_leaving_the_row_closes_it() {
        let items = tree();
        let mut state = MenuState::default();
        state.hover(&items, 0, 1);
        assert_eq!(state.open, vec![1]);
        state.hover(&items, 0, 0);
        assert!(state.open.is_empty());
        assert_eq!(state.cursor, Some(0));
    }
}
