//! A keyboard list over gpui's `uniform_list`, or `v_virtual_list` when rows differ in height:
//! roving active row, Enter, Space, type-ahead, tree
//! keys and Alt+Up/Down reorder. The container holds focus and names the active row, so rows are
//! plain elements the caller marks.

use crate::ThumbsOf as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, Overflow, ParentElement as _,
    Pixels, Point, RenderOnce, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _,
    Styled as _, UniformListScrollHandle, Window, div, point, px, size, uniform_list,
};
use gpui_component::{VirtualListScrollHandle, v_virtual_list};

use super::keys::{NavAction, NavRow, Typeahead, navigate};
use super::sticky::{Band, RenderPinned};
use super::text_input_focused;
use crate::mark::{Widget, mark};
use crate::style::drag_ghost;
use crate::tokens::lengths;

/// Builds the row at an index.
type Item = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// What the keys and the marks read of one row.
#[derive(Clone, Debug)]
pub struct ListRow {
    /// Stable across data changes: the active row is remembered by it.
    pub key: SharedString,
    /// Test id of the row element the caller draws, for `data-activedescendant`.
    pub testid: SharedString,
    /// Type-ahead text.
    pub label: Option<SharedString>,
    pub disabled: bool,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

impl ListRow {
    pub fn new(key: impl Into<SharedString>, testid: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            testid: testid.into(),
            label: None,
            disabled: false,
            depth: 0,
            has_children: false,
            expanded: false,
        }
    }

    label_disabled_methods!();

    fn nav(&self) -> NavRow {
        NavRow {
            disabled: self.disabled,
            depth: self.depth,
            has_children: self.has_children,
            expanded: self.expanded,
        }
    }
}

/// Passed to the row renderer.
#[derive(Clone, Copy, Debug)]
pub struct RowCtx {
    pub index: usize,
    /// The row that holds the roving stop.
    pub active: bool,
    /// The list has the keyboard focus.
    pub focused: bool,
}

#[derive(Default)]
struct Requests {
    active: Option<SharedString>,
    /// Waits for a row with this key.
    wanted: Option<Wanted>,
    /// Handles of rows that take the focus themselves.
    rows: HashMap<SharedString, FocusHandle>,
    /// Set when the offset outlasts the list's undrawn frames.
    scroll: Option<UniformListScrollHandle>,
}

#[derive(Clone)]
struct Wanted {
    key: SharedString,
    activate: bool,
    focus: bool,
}

/// The host's hold on a list: it reads the active row and asks the list to move to a row. A
/// request applies at the list's next draw that has the row, so the host notifies its own view
/// after one.
#[derive(Clone, Default)]
pub struct ListHandle(Rc<RefCell<Requests>>);

impl ListHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// A list that comes back where the reader left it after its view was not drawn.
    pub fn keeping_scroll() -> Self {
        let handle = Self::default();
        handle.0.borrow_mut().scroll = Some(UniformListScrollHandle::new());
        handle
    }

    /// The key of the row that holds the roving stop, once a key, a click or the host set one.
    pub fn active(&self) -> Option<SharedString> {
        self.0.borrow().active.clone()
    }

    fn ask(&self, key: impl Into<SharedString>, activate: bool, focus: bool) {
        self.0.borrow_mut().wanted = Some(Wanted {
            key: key.into(),
            activate,
            focus,
        });
    }

    /// Scrolls the row into view and leaves the active row alone.
    pub fn reveal(&self, key: impl Into<SharedString>) {
        self.ask(key, false, false);
    }

    /// Makes the row active and scrolls it into view.
    pub fn set_active(&self, key: impl Into<SharedString>) {
        self.ask(key, true, false);
    }

    /// As `set_active`, and focuses the list: after a menu of the row closes.
    pub fn focus(&self, key: impl Into<SharedString>) {
        self.ask(key, true, true);
    }

    /// A focus handle for row `key`, for rows that hold the focus themselves: the row's element
    /// and mark track it, and the focus then follows the roving stop. `stop` puts it in the tab
    /// order.
    pub fn row_focus(&self, key: &str, stop: bool, cx: &App) -> FocusHandle {
        let mut requests = self.0.borrow_mut();
        let handle = requests
            .rows
            .entry(SharedString::from(key.to_owned()))
            .or_insert_with(|| cx.focus_handle());
        handle.clone().tab_stop(stop)
    }

    fn row_handle(&self, key: &str) -> Option<FocusHandle> {
        self.0.borrow().rows.get(key).cloned()
    }

    /// The handle of a row the keys move to, drawn yet or not; `None` when no row of this list
    /// holds the focus itself.
    fn moved_handle(&self, key: &str, cx: &App) -> Option<FocusHandle> {
        let own = !self.0.borrow().rows.is_empty();
        own.then(|| self.row_focus(key, true, cx))
    }

    /// The row whose own handle holds the focus, for a host whose list drops rows out of view.
    pub fn focused_row(&self, window: &Window) -> Option<SharedString> {
        let requests = self.0.borrow();
        let mut rows = requests.rows.iter();
        rows.find_map(|(key, handle)| handle.is_focused(window).then(|| key.clone()))
    }

    pub(crate) fn wanted(&self) -> Option<SharedString> {
        self.0.borrow().wanted.as_ref().map(|w| w.key.clone())
    }
}

type OnActive = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnMenu = Rc<dyn Fn(usize, Point<Pixels>, &mut Window, &mut App)>;
type OnVisible = Rc<dyn Fn(Range<usize>, &mut Window, &mut App)>;

type Render = Rc<dyn Fn(RowCtx, &mut Window, &mut App) -> AnyElement>;
type OnRow = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OnToggle = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
type OnMove = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
type OnDragOver = Rc<dyn Fn(&str, &str, &mut Window, &mut App)>;
type OnDropKey = Rc<dyn Fn(&str, &mut Window, &mut App) -> bool>;

#[derive(Clone)]
struct DragPreview {
    over: OnDragOver,
    drop: OnDropKey,
}

/// Row ranges an unvirtualized list wraps, each under one mark.
#[derive(Clone)]
struct Groups {
    testid: SharedString,
    ranges: Rc<Vec<Range<usize>>>,
}

struct ListState {
    active: Option<SharedString>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    ahead: Typeahead,
    /// Bumped by each type-ahead key; a quiet timer resets the buffer only for the newest.
    ahead_gen: u64,
    /// The range last reported to `on_visible`.
    visible: Range<usize>,
    /// The row heights of a list that places its rows itself: a grouped one, or one of
    /// differing heights.
    heights: Option<Rc<Vec<Pixels>>>,
}

/// The view `v_virtual_list` asks for its rows through; the rows close over their own data.
struct RowsHost;

impl gpui::Render for RowsHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// A row under the pointer; only its own list takes it.
#[derive(Clone)]
struct DraggedRow {
    list: SharedString,
    key: SharedString,
    label: SharedString,
}

impl gpui::Render for DraggedRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        drag_ghost(self.label.clone())
    }
}

#[derive(IntoElement)]
pub struct VirtualList {
    testid: SharedString,
    rows: Rc<Vec<ListRow>>,
    row_height: Pixels,
    tree: bool,
    render_row: Render,
    on_select: Option<OnRow>,
    on_move: Option<OnRow>,
    on_open: Option<OnRow>,
    on_toggle: Option<OnToggle>,
    on_reorder: Option<OnMove>,
    drag_only: bool,
    handle: Option<ListHandle>,
    on_active: Option<OnActive>,
    on_row_focus: Option<OnRow>,
    on_menu: Option<OnMenu>,
    on_visible: Option<OnVisible>,
    sticky: Option<(usize, RenderPinned)>,
    part: Option<SharedString>,
    groups: Option<Groups>,
    preview: Option<DragPreview>,
    heights: Option<Rc<Vec<Pixels>>>,
}

/// A list of `rows`, each `row_height` tall, drawn by `render_row`.
pub fn virtual_list(
    testid: impl Into<SharedString>,
    rows: impl Into<Rc<Vec<ListRow>>>,
    row_height: Pixels,
    render_row: impl Fn(RowCtx, &mut Window, &mut App) -> AnyElement + 'static,
) -> VirtualList {
    VirtualList {
        testid: testid.into(),
        rows: rows.into(),
        row_height,
        tree: false,
        render_row: Rc::new(render_row),
        on_select: None,
        on_move: None,
        on_open: None,
        on_toggle: None,
        on_reorder: None,
        drag_only: false,
        handle: None,
        on_active: None,
        on_row_focus: None,
        on_menu: None,
        on_visible: None,
        sticky: None,
        part: None,
        groups: None,
        preview: None,
        heights: None,
    }
}

impl VirtualList {
    /// A second name for the list, where specs also reach it by the web's class.
    #[must_use]
    pub fn part(mut self, name: impl Into<SharedString>) -> Self {
        self.part = Some(name.into());
        self
    }

    /// One height per row, where rows differ. Not with `sticky`.
    #[must_use]
    pub fn row_heights(mut self, heights: Vec<Pixels>) -> Self {
        self.heights = Some(Rc::new(heights));
        self
    }

    /// Draws every row, not only those in view, and puts each range of `groups` under a mark
    /// named `testid` with `data-group-entry`. For a short list whose sections a spec or a drag
    /// reads as one box.
    #[must_use]
    pub fn grouped(mut self, testid: impl Into<SharedString>, groups: Vec<Range<usize>>) -> Self {
        self.groups = Some(Groups {
            testid: testid.into(),
            ranges: Rc::new(groups),
        });
        self
    }

    /// Lets the host show where a dragged row would land: `over` gets the dragged and the hovered
    /// key on each move, `drop` the dragged key on release, and answers whether it took the drop.
    #[must_use]
    pub fn drag_preview(
        mut self,
        over: impl Fn(&str, &str, &mut Window, &mut App) + 'static,
        drop: impl Fn(&str, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.preview = Some(DragPreview {
            over: Rc::new(over),
            drop: Rc::new(drop),
        });
        self
    }

    #[must_use]
    pub fn handle(mut self, handle: &ListHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// The reader moved the active row, by a key or a click.
    #[must_use]
    pub fn on_active_change(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_active = Some(Rc::new(f));
        self
    }

    /// A row that holds its own focus got it from outside the list's keys and clicks.
    #[must_use]
    pub fn on_row_focus(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_row_focus = Some(Rc::new(f));
        self
    }

    /// A right click, the context menu key or Shift+F10: the row and where its menu opens, in
    /// window coordinates.
    #[must_use]
    pub fn on_menu(
        mut self,
        f: impl Fn(usize, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(f));
        self
    }

    /// The rows drawn changed.
    #[must_use]
    pub fn on_visible(mut self, f: impl Fn(Range<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_visible = Some(Rc::new(f));
        self
    }

    /// Space and click.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Arrow, Home and End keys moved the stop; without this `on_select` runs for them.
    pub fn on_move(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }

    /// Enter and double click.
    #[must_use]
    pub fn on_open(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    /// Right and Left on a group row, in a tree list: `(row, expand)`.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(usize, bool, &mut Window, &mut App) + 'static) -> Self {
        self.tree = true;
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// Alt+Up, Alt+Down and a drag of one row onto another: `(from, to)`, both row indices.
    #[must_use]
    pub fn on_reorder(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_reorder = Some(Rc::new(f));
        self
    }

    /// Reorder by drag alone: Alt+Up and Alt+Down move nothing.
    #[must_use]
    pub fn drag_only(mut self, only: bool) -> Self {
        self.drag_only = only;
        self
    }

    /// Pins up to `max` ancestors of the top row over the list, each drawn by `render` from its
    /// row index. A move to a row leaves room for them.
    #[must_use]
    pub fn sticky(
        mut self,
        max: usize,
        render: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.sticky = Some((max, Rc::new(render)));
        self
    }

    /// Group rows expand and collapse with Right and Left.
    #[must_use]
    pub fn tree(mut self, tree: bool) -> Self {
        self.tree = tree;
        self
    }
}

impl RenderOnce for VirtualList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id: ElementId = self.testid.clone().into();
        let kept = self
            .handle
            .as_ref()
            .and_then(|h| h.0.borrow().scroll.clone());
        let state = window.use_keyed_state(id.clone(), cx, |_, cx| ListState {
            active: None,
            focus: cx.focus_handle().tab_stop(true),
            scroll: kept.unwrap_or_default(),
            ahead: Typeahead::default(),
            ahead_gen: 0,
            visible: 0..0,
            heights: None,
        });
        let rows = self.rows;
        let varied = self.heights;
        let heights = varied.clone().or_else(|| {
            self.groups
                .is_some()
                .then(|| Rc::new(vec![self.row_height; rows.len()]))
        });
        state.update(cx, |s, _| s.heights.clone_from(&heights));
        let pinned = self.sticky.as_ref().map_or(0, |(max, _)| *max);
        if let Some(handle) = &self.handle {
            let wanted = handle.0.borrow().wanted.clone();
            if let Some(wanted) = wanted
                && let Some(index) = rows.iter().position(|r| r.key == wanted.key)
            {
                handle.0.borrow_mut().wanted = None;
                state.update(cx, |s, _| {
                    if wanted.activate {
                        s.active = Some(wanted.key);
                    }
                    bring(s, &rows, index, pinned);
                });
                if wanted.focus {
                    let row = handle.row_handle(&rows[index].key);
                    let focus = row.unwrap_or_else(|| state.read(cx).focus.clone());
                    focus.focus(window, cx);
                }
            }
        }
        let held = self.handle.as_ref().and_then(|h| h.focused_row(window));
        if let Some(key) = &held
            && state.read(cx).active.as_ref() != Some(key)
        {
            state.update(cx, |s, _| s.active = Some(key.clone()));
            if let Some(f) = self.on_row_focus.clone()
                && let Some(index) = rows.iter().position(|r| &r.key == key)
            {
                window.defer(cx, move |window, cx| f(index, window, cx));
            }
        }
        let (focus, scroll, active_key) = {
            let s = state.read(cx);
            (s.focus.clone(), s.scroll.clone(), s.active.clone())
        };
        // The stop falls back to the first enabled row, as the web list's tab stop does.
        let active = active_key
            .as_ref()
            .and_then(|key| rows.iter().position(|r| &r.key == key))
            .or_else(|| rows.iter().position(|r| !r.disabled));
        let focused = focus.is_focused(window) || held.is_some();
        if let Some(handle) = &self.handle {
            handle.0.borrow_mut().active.clone_from(&active_key);
        }

        let list = {
            let render_row = self.render_row.clone();
            let rows = rows.clone();
            let state = state.clone();
            let focus = focus.clone();
            let (on_select, on_open) = (self.on_select.clone(), self.on_open.clone());
            let report = Report {
                handle: self.handle.clone(),
                on_active: self.on_active.clone(),
            };
            let (on_menu, on_visible) = (self.on_menu.clone(), self.on_visible.clone());
            let row_height = self.row_height;
            let drawn_heights = heights.clone();
            let (on_reorder, testid) = (self.on_reorder.clone(), self.testid.clone());
            let band = self.sticky.map(|(max, render)| Band {
                rows: rows.clone(),
                max,
                render,
            });
            let preview = self.preview.clone();
            let count = rows.len();
            let shown = state.clone();
            let item: Item = Rc::new(move |index, window, cx| {
                let body = render_row(
                    RowCtx {
                        index,
                        active: active == Some(index),
                        focused,
                    },
                    window,
                    cx,
                );
                let (state, focus) = (state.clone(), focus.clone());
                let (key, disabled) = (rows[index].key.clone(), rows[index].disabled);
                let (on_select, on_open) = (on_select.clone(), on_open.clone());
                let (report, menu) = (report.clone(), on_menu.clone());
                let menu_state = (state.clone(), focus.clone(), key.clone());
                let menu_report = report.clone();
                let own = report.handle.clone();
                let menu_own = own.clone();
                let drag = on_reorder.clone().filter(|_| !disabled).map(|f| {
                    let row = &rows[index];
                    let dragged = DraggedRow {
                        list: testid.clone(),
                        key: row.key.clone(),
                        label: row.label.clone().unwrap_or_else(|| row.key.clone()),
                    };
                    (f, dragged)
                });
                let dropped = (state.clone(), report.clone(), testid.clone());
                let (order, preview) = (rows.clone(), preview.clone());
                let hover = preview
                    .clone()
                    .map(|p| (p.over, testid.clone(), key.clone()));
                let (pressed, pressed_key) = (state.clone(), key.clone());
                div()
                    .id(ElementId::from((SharedString::from("row"), index)))
                    .h(drawn_heights
                        .as_ref()
                        .and_then(|h| h.get(index).copied())
                        .unwrap_or(row_height))
                    .w_full()
                    .flex_none()
                    // Before the press focuses the row: a press is not focus from
                    // outside, and the click selects once.
                    .capture_any_mouse_down(move |event, _, cx| {
                        if !disabled && event.button == MouseButton::Left {
                            pressed.update(cx, |s, _| {
                                s.active = Some(pressed_key.clone());
                            });
                        }
                    })
                    .on_click(move |event, window, cx| {
                        if disabled {
                            return;
                        }
                        let row = own.as_ref().and_then(|h| h.row_handle(&key));
                        row.as_ref().unwrap_or(&focus).focus(window, cx);
                        state.update(cx, |s, _| s.active = Some(key.clone()));
                        report.active(&key, window, cx);
                        if let Some(f) = &on_select {
                            f(index, window, cx);
                        }
                        if event.click_count() > 1
                            && let Some(f) = &on_open
                        {
                            f(index, window, cx);
                        }
                    })
                    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        let Some(f) = &menu else { return };
                        if disabled {
                            return;
                        }
                        let (state, focus, key) = &menu_state;
                        let row = menu_own.as_ref().and_then(|h| h.row_handle(key));
                        row.as_ref().unwrap_or(focus).focus(window, cx);
                        state.update(cx, |s, cx| {
                            s.active = Some(key.clone());
                            cx.notify();
                        });
                        menu_report.active(key, window, cx);
                        f(index, event.position, window, cx);
                        cx.stop_propagation();
                    })
                    .child(body)
                    .when_some(drag, |row, (moved, dragged)| {
                        let (state, report, list) = dropped;
                        row.on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                            .on_drop(move |from: &DraggedRow, window, cx| {
                                if from.list != list {
                                    return;
                                }
                                let taken = preview
                                    .as_ref()
                                    .is_some_and(|p| (p.drop)(&from.key, window, cx));
                                // A preview moves rows under the drag: find it by key.
                                let at = order.iter().position(|r| r.key == from.key);
                                let Some(at) = at.filter(|at| taken || *at != index) else {
                                    return;
                                };
                                report.active(&from.key, window, cx);
                                state.update(cx, |s, cx| {
                                    s.active = Some(from.key.clone());
                                    cx.notify();
                                });
                                if !taken {
                                    moved(at, index, window, cx);
                                }
                            })
                    })
                    .when_some(hover, |row, (over, list, key)| {
                        row.on_drag_move::<DraggedRow>(move |event, window, cx| {
                            if !event.bounds.contains(&event.event.position) {
                                return;
                            }
                            let from = event.drag(cx);
                            if from.list != list || from.key == key {
                                return;
                            }
                            let from = from.key.clone();
                            over(&from, &key, window, cx);
                        })
                    })
                    .into_any_element()
            });
            let report_visible = move |range: Range<usize>, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_visible
                    && shown.read(cx).visible != range
                {
                    shown.update(cx, |s, _| s.visible = range.clone());
                    let f = f.clone();
                    window.defer(cx, move |window, cx| f(range, window, cx));
                }
            };
            if let Some(groups) = &self.groups {
                report_visible(0..count, window, cx);
                let mut drawn = Vec::new();
                let mut index = 0;
                while index < count {
                    match groups.ranges.iter().find(|r| r.start == index) {
                        Some(range) => {
                            let end = range.end.clamp(index + 1, count);
                            let rows: Vec<AnyElement> =
                                (index..end).map(|i| item(i, window, cx)).collect();
                            let entry = div().flex().flex_col().flex_none().children(rows);
                            drawn.push(
                                mark(groups.testid.clone(), entry)
                                    .data("group-entry", "true")
                                    .into_any_element(),
                            );
                            index = end;
                        }
                        None => {
                            drawn.push(item(index, window, cx));
                            index += 1;
                        }
                    }
                }
                let base = scroll.0.borrow().base_handle.clone();
                div()
                    .id(ElementId::from((id.clone(), "rows")))
                    .flex()
                    .flex_col()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&base)
                    .children(drawn)
                    .thumbs_of(&base)
                    .into_any_element()
            } else if let Some(varied) = varied {
                let host = window.use_keyed_state((id.clone(), "host"), cx, |_, _| RowsHost);
                let sizes = varied.iter().map(|h| size(px(0.0), *h)).collect();
                let handle = VirtualListScrollHandle::from(scroll.0.borrow().base_handle.clone());
                let mut list = v_virtual_list(
                    host,
                    ElementId::from((id.clone(), "rows")),
                    Rc::new(sizes),
                    move |_: &mut RowsHost, range: Range<usize>, window, cx| {
                        report_visible(range.clone(), window, cx);
                        range.map(|index| item(index, window, cx)).collect()
                    },
                )
                .with_scroll_handle(&handle)
                .track_scroll(&handle);
                list.style().overflow.y = Some(Overflow::Scroll);
                list.thumbs_of(&*handle).into_any_element()
            } else {
                let list = uniform_list(
                    ElementId::from((id.clone(), "rows")),
                    count,
                    move |range, window, cx| {
                        report_visible(range.clone(), window, cx);
                        range.map(|index| item(index, window, cx)).collect()
                    },
                )
                .track_scroll(&scroll)
                .size_full();
                match band {
                    Some(band) => list.with_decoration(band),
                    None => list,
                }
                .thumbs_of(&scroll)
                .into_any_element()
            }
        };

        let handlers = KeyContext {
            rows: rows.clone(),
            state: state.clone(),
            tree: self.tree,
            on_select: self.on_select,
            on_move: self.on_move,
            on_open: self.on_open,
            on_toggle: self.on_toggle,
            on_reorder: self.on_reorder.filter(|_| !self.drag_only),
            report: Report {
                handle: self.handle,
                on_active: self.on_active,
            },
            on_menu: self.on_menu,
            row_height: self.row_height,
            pinned,
        };
        let role = if self.tree { Role::Tree } else { Role::ListBox };
        let mut marked = mark(
            self.testid.clone(),
            div()
                .id(id)
                .role(Role::ListBox)
                .track_focus(&focus)
                .size_full()
                .on_key_down(move |event, window, cx| handlers.key_down(event, window, cx))
                .child(list),
        )
        .focus(&focus)
        .scroll(&scroll.0.borrow().base_handle.clone())
        .widget(Widget {
            role: Some(role),
            ..Widget::default()
        });
        if let Some(row) = active.and_then(|a| rows.get(a)) {
            marked = marked.data("activedescendant", row.testid.clone());
        }
        match self.part {
            Some(name) => mark(name, div().size_full().child(marked))
                .scroll(&scroll.0.borrow().base_handle.clone())
                .into_any_element(),
            None => marked.into_any_element(),
        }
    }
}

/// Scrolls row `index` into view, below the ancestors the band would pin over it.
fn bring(state: &ListState, rows: &[ListRow], index: usize, pinned: usize) {
    let scroll = &state.scroll;
    if let Some(heights) = &state.heights {
        let handle = scroll.0.borrow().base_handle.clone();
        let view = handle.bounds().size.height;
        let (top, height) = span(heights, index);
        let mut offset = handle.offset();
        if top + offset.y < Pixels::ZERO {
            offset.y = -top;
        } else if top + height + offset.y > view {
            offset.y = view - top - height;
        }
        handle.set_offset(offset);
        return;
    }
    let over = rows.get(index).map_or(0, |row| row.depth.min(pinned));
    scroll.scroll_to_item_with_offset(index, ScrollStrategy::Nearest, over);
}

/// The top and height of row `index`.
fn span(heights: &[Pixels], index: usize) -> (Pixels, Pixels) {
    let top = heights
        .iter()
        .take(index)
        .fold(Pixels::ZERO, |sum, h| sum + *h);
    (top, heights.get(index).copied().unwrap_or(Pixels::ZERO))
}

/// Tells the host where the roving stop went.
#[derive(Clone)]
struct Report {
    handle: Option<ListHandle>,
    on_active: Option<OnActive>,
}

impl Report {
    fn active(&self, key: &SharedString, window: &mut Window, cx: &mut App) {
        if let Some(handle) = &self.handle {
            handle.0.borrow_mut().active = Some(key.clone());
        }
        if let Some(f) = &self.on_active {
            f(key, window, cx);
        }
    }
}

struct KeyContext {
    rows: Rc<Vec<ListRow>>,
    state: Entity<ListState>,
    tree: bool,
    on_select: Option<OnRow>,
    on_move: Option<OnRow>,
    on_open: Option<OnRow>,
    on_toggle: Option<OnToggle>,
    on_reorder: Option<OnMove>,
    report: Report,
    on_menu: Option<OnMenu>,
    row_height: Pixels,
    /// Rows the sticky band may hold.
    pinned: usize,
}

impl KeyContext {
    fn key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        // A rename input inside a row keeps its own keys: letters, Space, Enter.
        if text_input_focused(window) {
            return;
        }
        let stroke = &event.keystroke;
        let mods = &stroke.modifiers;
        let (key, rows) = (stroke.key.as_str(), &self.rows);
        // A row focused since the last draw is the active one.
        if let Some(key) = self
            .report
            .handle
            .as_ref()
            .and_then(|h| h.focused_row(window))
        {
            self.state.update(cx, |s, _| s.active = Some(key));
        }
        let active = {
            let s = self.state.read(cx);
            s.active
                .as_ref()
                .and_then(|k| rows.iter().position(|r| &r.key == k))
                .or_else(|| rows.iter().position(|r| !r.disabled))
        };
        if mods.control || mods.platform || mods.function {
            return;
        }
        let menu_key = key == "menu" || (key == "f10" && mods.shift);
        if menu_key && let (Some(index), Some(f)) = (active, &self.on_menu) {
            let at = {
                let s = self.state.read(cx);
                bring(s, rows, index, self.pinned);
                let handle = s.scroll.0.borrow().base_handle.clone();
                let bounds = handle.bounds();
                let under = match &s.heights {
                    Some(heights) => {
                        let (top, height) = span(heights, index);
                        top + height
                    }
                    None => self.row_height * (index + 1) as f32,
                };
                let below = under + handle.offset().y;
                point(
                    bounds.left() + px(lengths::S_5),
                    (bounds.top() + below).clamp(bounds.top(), bounds.bottom()),
                )
            };
            f(index, at, window, cx);
            cx.stop_propagation();
            return;
        }
        if mods.alt {
            if let (Some(from), Some(f)) = (active, &self.on_reorder) {
                let to = match key {
                    "up" => from.checked_sub(1),
                    "down" => (from + 1 < rows.len()).then_some(from + 1),
                    _ => None,
                };
                if let Some(to) = to {
                    f(from, to, window, cx);
                    self.set_active(rows[from].key.clone(), to, window, cx);
                    cx.stop_propagation();
                }
            }
            return;
        }
        match key {
            "enter" | "space" if !mods.shift => {
                let Some(index) = active else { return };
                let f = if key == "enter" && self.on_open.is_some() {
                    self.on_open.clone()
                } else {
                    self.on_select.clone()
                };
                if let Some(f) = f {
                    f(index, window, cx);
                    cx.stop_propagation();
                }
            }
            "up" | "down" | "home" | "end" | "left" | "right" if !mods.shift => {
                let nav: Vec<NavRow> = rows.iter().map(ListRow::nav).collect();
                match navigate(&nav, active, key, self.tree) {
                    NavAction::Move(to) => {
                        self.set_active(rows[to].key.clone(), to, window, cx);
                        if let Some(f) = self.on_move.as_ref().or(self.on_select.as_ref()) {
                            f(to, window, cx);
                        }
                    }
                    NavAction::Expand(at) => {
                        if let Some(f) = &self.on_toggle {
                            f(at, true, window, cx);
                        }
                    }
                    NavAction::Collapse(at) => {
                        if let Some(f) = &self.on_toggle {
                            f(at, false, window, cx);
                        }
                    }
                    NavAction::None => return,
                }
                cx.stop_propagation();
            }
            _ => self.type_ahead(stroke.key_char.as_deref(), active, window, cx),
        }
    }

    fn set_active(&self, key: SharedString, index: usize, window: &mut Window, cx: &mut App) {
        let row = self.report.handle.as_ref();
        if let Some(row) = row.and_then(|h| h.moved_handle(&key, cx)) {
            row.focus(window, cx);
        }
        self.report.active(&key, window, cx);
        self.state.update(cx, |s, cx| {
            s.active = Some(key);
            bring(s, &self.rows, index, self.pinned);
            cx.notify();
        });
    }

    fn type_ahead(
        &self,
        ch: Option<&str>,
        active: Option<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(ch) = ch.and_then(|c| c.chars().next()).filter(|c| *c != ' ') else {
            return;
        };
        let texts: Vec<Option<&str>> = self
            .rows
            .iter()
            .map(|r| r.label.as_deref().filter(|_| !r.disabled))
            .collect();
        let hit = self.state.update(cx, |s, cx| {
            s.ahead_gen += 1;
            let generation = s.ahead_gen;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Typeahead::TIMEOUT).await;
                this.update(cx, |s, _| {
                    if s.ahead_gen == generation {
                        s.ahead.reset();
                    }
                })
                .ok();
            })
            .detach();
            s.ahead.press(ch, &texts, active)
        });
        if let Some(to) = hit {
            self.set_active(self.rows[to].key.clone(), to, window, cx);
            cx.stop_propagation();
        }
    }
}
