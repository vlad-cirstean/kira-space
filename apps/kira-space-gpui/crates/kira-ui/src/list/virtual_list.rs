//! A keyboard list over gpui's `uniform_list`: roving active row, Enter, Space, type-ahead, tree
//! keys and Alt+Up/Down reorder. The container holds focus and names the active row, so rows are
//! plain elements the caller marks.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, RenderOnce, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window, div,
    uniform_list,
};

use super::keys::{NavAction, NavRow, Typeahead, navigate};
use crate::mark::{Widget, mark};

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

    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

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

type Render = Rc<dyn Fn(RowCtx, &mut Window, &mut App) -> AnyElement>;
type OnRow = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OnToggle = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
type OnMove = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;

struct ListState {
    active: Option<SharedString>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    ahead: Typeahead,
    /// Bumped by each type-ahead key; a quiet timer resets the buffer only for the newest.
    ahead_gen: u64,
}

#[derive(IntoElement)]
pub struct VirtualList {
    testid: SharedString,
    rows: Vec<ListRow>,
    row_height: Pixels,
    tree: bool,
    render_row: Render,
    on_select: Option<OnRow>,
    on_open: Option<OnRow>,
    on_toggle: Option<OnToggle>,
    on_reorder: Option<OnMove>,
}

/// A list of `rows`, each `row_height` tall, drawn by `render_row`.
pub fn virtual_list(
    testid: impl Into<SharedString>,
    rows: Vec<ListRow>,
    row_height: Pixels,
    render_row: impl Fn(RowCtx, &mut Window, &mut App) -> AnyElement + 'static,
) -> VirtualList {
    VirtualList {
        testid: testid.into(),
        rows,
        row_height,
        tree: false,
        render_row: Rc::new(render_row),
        on_select: None,
        on_open: None,
        on_toggle: None,
        on_reorder: None,
    }
}

impl VirtualList {
    /// Space and click.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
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

    /// Alt+Up and Alt+Down: `(from, to)`, both row indices.
    #[must_use]
    pub fn on_reorder(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_reorder = Some(Rc::new(f));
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
        let state = window.use_keyed_state(id.clone(), cx, |_, cx| ListState {
            active: None,
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            ahead: Typeahead::default(),
            ahead_gen: 0,
        });
        let rows = Rc::new(self.rows);
        let (focus, scroll, active_key) = {
            let s = state.read(cx);
            (s.focus.clone(), s.scroll.clone(), s.active.clone())
        };
        // The stop falls back to the first enabled row, as the web list's tab stop does.
        let active = active_key
            .as_ref()
            .and_then(|key| rows.iter().position(|r| &r.key == key))
            .or_else(|| rows.iter().position(|r| !r.disabled));
        let focused = focus.is_focused(window);

        let list = {
            let render_row = self.render_row.clone();
            let rows = rows.clone();
            let state = state.clone();
            let focus = focus.clone();
            let (on_select, on_open) = (self.on_select.clone(), self.on_open.clone());
            let row_height = self.row_height;
            uniform_list(
                ElementId::from((id.clone(), "rows")),
                rows.len(),
                move |range, window, cx| {
                    range
                        .map(|index| {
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
                            div()
                                .id(ElementId::from((SharedString::from("row"), index)))
                                .h(row_height)
                                .w_full()
                                .on_click(move |event, window, cx| {
                                    if disabled {
                                        return;
                                    }
                                    focus.focus(window, cx);
                                    state.update(cx, |s, _| s.active = Some(key.clone()));
                                    if let Some(f) = &on_select {
                                        f(index, window, cx);
                                    }
                                    if event.click_count() > 1
                                        && let Some(f) = &on_open
                                    {
                                        f(index, window, cx);
                                    }
                                })
                                .child(body)
                        })
                        .collect()
                },
            )
            .track_scroll(&scroll)
            .size_full()
        };

        let handlers = KeyContext {
            rows: rows.clone(),
            state: state.clone(),
            tree: self.tree,
            on_select: self.on_select,
            on_open: self.on_open,
            on_toggle: self.on_toggle,
            on_reorder: self.on_reorder,
        };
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
            role: Some(Role::ListBox),
            ..Widget::default()
        });
        if let Some(row) = active.and_then(|a| rows.get(a)) {
            marked = marked.data("activedescendant", row.testid.clone());
        }
        marked
    }
}

struct KeyContext {
    rows: Rc<Vec<ListRow>>,
    state: Entity<ListState>,
    tree: bool,
    on_select: Option<OnRow>,
    on_open: Option<OnRow>,
    on_toggle: Option<OnToggle>,
    on_reorder: Option<OnMove>,
}

impl KeyContext {
    fn key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let stroke = &event.keystroke;
        let mods = &stroke.modifiers;
        let (key, rows) = (stroke.key.as_str(), &self.rows);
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
        if mods.alt {
            if let (Some(from), Some(f)) = (active, &self.on_reorder) {
                let to = match key {
                    "up" => from.checked_sub(1),
                    "down" => (from + 1 < rows.len()).then_some(from + 1),
                    _ => None,
                };
                if let Some(to) = to {
                    f(from, to, window, cx);
                    self.set_active(rows[from].key.clone(), to, cx);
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
                        self.set_active(rows[to].key.clone(), to, cx);
                        if let Some(f) = &self.on_select {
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
            _ => self.type_ahead(stroke.key_char.as_deref(), active, cx),
        }
    }

    fn set_active(&self, key: SharedString, index: usize, cx: &mut App) {
        self.state.update(cx, |s, cx| {
            s.active = Some(key);
            s.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
            cx.notify();
        });
    }

    fn type_ahead(&self, ch: Option<&str>, active: Option<usize>, cx: &mut App) {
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
            self.set_active(self.rows[to].key.clone(), to, cx);
            cx.stop_propagation();
        }
    }
}
