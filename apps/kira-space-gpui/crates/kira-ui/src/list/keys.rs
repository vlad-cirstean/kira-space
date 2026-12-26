//! Roving-row keys: the table of where a key goes, and the handler that lists run it through.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, FocusHandle, KeyDownEvent, Pixels, Point, SharedString, Window};

use super::text_input_focused;
use super::virtual_list::{ListHandle, ListRow};
use crate::controls::is_menu_key;

/// What the key rules read of a row.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NavRow {
    pub disabled: bool,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavAction {
    Move(usize),
    Expand(usize),
    Collapse(usize),
    None,
}

fn first_enabled(rows: &[NavRow], from: isize, step: isize) -> Option<usize> {
    let mut at = from;
    while at >= 0 && (at as usize) < rows.len() {
        if !rows[at as usize].disabled {
            return Some(at as usize);
        }
        at += step;
    }
    None
}

fn tree_right(rows: &[NavRow], active: usize) -> NavAction {
    let row = &rows[active];
    if row.has_children && !row.expanded {
        return NavAction::Expand(active);
    }
    match rows.get(active + 1) {
        Some(next) if row.expanded && !next.disabled && next.depth > row.depth => {
            NavAction::Move(active + 1)
        }
        _ => NavAction::None,
    }
}

fn tree_left(rows: &[NavRow], active: usize) -> NavAction {
    let row = &rows[active];
    if row.expanded && row.has_children {
        return NavAction::Collapse(active);
    }
    for i in (0..active).rev() {
        if rows[i].depth < row.depth {
            return if rows[i].disabled {
                NavAction::None
            } else {
                NavAction::Move(i)
            };
        }
    }
    NavAction::None
}

/// Up and Down skip disabled rows and never wrap; Left and Right walk a tree. `active` is `None`
/// while no row holds the stop. `key` is a GPUI key name (`up`, `down`, `home`, `end`, `left`,
/// `right`).
pub fn navigate(rows: &[NavRow], active: Option<usize>, key: &str, tree: bool) -> NavAction {
    let to = |index: Option<usize>| match index {
        Some(i) if Some(i) != active => NavAction::Move(i),
        _ => NavAction::None,
    };
    let at = active.map_or(-1, |a| a as isize);
    match key {
        "down" => to(first_enabled(rows, at + 1, 1)),
        "up" => match active {
            None => to(first_enabled(rows, 0, 1)),
            Some(_) => to(first_enabled(rows, at - 1, -1)),
        },
        "home" => to(first_enabled(rows, 0, 1)),
        "end" => to(first_enabled(rows, rows.len() as isize - 1, -1)),
        "right" | "left" if !tree => NavAction::None,
        "right" => active.map_or(NavAction::None, |a| tree_right(rows, a)),
        "left" => active.map_or(NavAction::None, |a| tree_left(rows, a)),
        _ => NavAction::None,
    }
}

/// Type-ahead: one repeated character cycles the rows that start with it, a longer buffer
/// prefix-matches from the active row. The owner calls `reset` after `TIMEOUT` without a key.
#[derive(Debug, Default)]
pub struct Typeahead {
    buffer: String,
}

impl Typeahead {
    pub const TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

    /// `rows` holds each row's text, `None` for a disabled row.
    pub fn press(
        &mut self,
        ch: char,
        rows: &[Option<&str>],
        active: Option<usize>,
    ) -> Option<usize> {
        self.buffer.extend(ch.to_lowercase());
        let first = self.buffer.chars().next()?;
        let cycling = self.buffer.chars().all(|c| c == first);
        let needle = if cycling {
            first.to_string()
        } else {
            self.buffer.clone()
        };
        let start = if cycling {
            active.map_or(0, |a| a + 1)
        } else {
            active.unwrap_or(0)
        };
        (0..rows.len())
            .map(|n| (start + n) % rows.len())
            .find(|&i| rows[i].is_some_and(|text| text.to_lowercase().starts_with(&needle)))
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
    }
}

pub(crate) type OnRow = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub(crate) type OnToggle = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
pub(crate) type OnMove = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
pub(crate) type OnMenu = Rc<dyn Fn(usize, Point<Pixels>, &mut Window, &mut App)>;
type OnLeave = Rc<dyn Fn(&mut Window, &mut App)>;

/// The typed prefix of one list, forgotten `Typeahead::TIMEOUT` after its last key.
#[derive(Clone, Default)]
pub(crate) struct Buffer(Rc<RefCell<(Typeahead, u64)>>);

impl Buffer {
    fn press(
        &self,
        ch: char,
        texts: &[Option<&str>],
        active: Option<usize>,
        cx: &mut App,
    ) -> Option<usize> {
        let (generation, hit) = {
            let mut held = self.0.borrow_mut();
            held.1 += 1;
            (held.1, held.0.press(ch, texts, active))
        };
        let held = Rc::downgrade(&self.0);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Typeahead::TIMEOUT).await;
            if let Some(held) = held.upgrade()
                && held.borrow().1 == generation
            {
                held.borrow_mut().0.reset();
            }
        })
        .detach();
        hit
    }
}

/// What the key handler asks of the list it serves.
pub(crate) trait Stops {
    /// The row the keys start from; `None` when the keys are not this list's.
    fn active(&self, window: &mut Window, cx: &mut App) -> Option<usize>;
    /// Puts the stop on row `index`, which is shown at place `at`: the two differ after a reorder.
    fn move_to(&self, index: usize, at: usize, window: &mut Window, cx: &mut App);
    /// Where the menu of row `index` opens; `None` when the list does not place menus.
    fn menu_at(&self, index: usize, cx: &mut App) -> Option<Point<Pixels>>;
    fn buffer(&self, cx: &App) -> Buffer;
}

#[derive(Clone, Default)]
pub(crate) struct Calls {
    pub(crate) select: Option<OnRow>,
    pub(crate) moved: Option<OnRow>,
    pub(crate) open: Option<OnRow>,
    pub(crate) toggle: Option<OnToggle>,
    pub(crate) reorder: Option<OnMove>,
    pub(crate) menu: Option<OnMenu>,
    pub(crate) leave_top: Option<OnLeave>,
}

/// The one key handler of a list.
#[derive(Clone)]
pub(crate) struct RowKeys {
    pub(crate) rows: Rc<Vec<ListRow>>,
    pub(crate) tree: bool,
    pub(crate) stops: Rc<dyn Stops>,
    pub(crate) calls: Calls,
}

impl RowKeys {
    pub(crate) fn key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        // A rename input inside a row keeps its own keys: letters, Space, Enter.
        if text_input_focused(window) {
            return;
        }
        let stroke = &event.keystroke;
        let mods = &stroke.modifiers;
        let (key, rows) = (stroke.key.as_str(), &self.rows);
        let active = self.stops.active(window, cx);
        if mods.control || mods.platform || mods.function {
            return;
        }
        if is_menu_key(stroke)
            && let (Some(index), Some(f)) = (active, &self.calls.menu)
            && let Some(at) = self.stops.menu_at(index, cx)
        {
            f(index, at, window, cx);
            cx.stop_propagation();
            return;
        }
        if mods.alt {
            if let (Some(from), Some(f)) = (active, &self.calls.reorder) {
                let to = match key {
                    "up" => from.checked_sub(1),
                    "down" => (from + 1 < rows.len()).then_some(from + 1),
                    _ => None,
                };
                if let Some(to) = to {
                    f(from, to, window, cx);
                    self.stops.move_to(from, to, window, cx);
                    cx.stop_propagation();
                }
            }
            return;
        }
        match key {
            "enter" | "space" if !mods.shift => {
                let Some(index) = active else { return };
                let f = if key == "enter" && self.calls.open.is_some() {
                    &self.calls.open
                } else {
                    &self.calls.select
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
                        self.stops.move_to(to, to, window, cx);
                        if let Some(f) = self.calls.moved.as_ref().or(self.calls.select.as_ref()) {
                            f(to, window, cx);
                        }
                    }
                    NavAction::Expand(at) => {
                        if let Some(f) = &self.calls.toggle {
                            f(at, true, window, cx);
                        }
                    }
                    NavAction::Collapse(at) => {
                        if let Some(f) = &self.calls.toggle {
                            f(at, false, window, cx);
                        }
                    }
                    NavAction::None => {
                        let top = key == "up" && active.is_some();
                        let Some(f) = self.calls.leave_top.as_ref().filter(|_| top) else {
                            return;
                        };
                        f(window, cx);
                    }
                }
                cx.stop_propagation();
            }
            _ => self.type_ahead(stroke.key_char.as_deref(), active, window, cx),
        }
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
        if let Some(to) = self.stops.buffer(cx).press(ch, &texts, active, cx) {
            self.stops.move_to(to, to, window, cx);
            if let Some(f) = &self.calls.moved {
                f(to, window, cx);
            }
            cx.stop_propagation();
        }
    }
}

/// The side of a list whose rows hold the focus themselves.
struct RowStops {
    rows: Rc<Vec<ListRow>>,
    handle: ListHandle,
}

impl Stops for RowStops {
    fn active(&self, window: &mut Window, _: &mut App) -> Option<usize> {
        let held = self.handle.focused_row(window)?;
        self.rows.iter().position(|r| r.key == held)
    }

    fn move_to(&self, index: usize, _: usize, window: &mut Window, cx: &mut App) {
        let key = self.rows[index].key.clone();
        self.handle.note_active(&key);
        self.handle.row_focus(&key, true, cx).focus(window, cx);
        window.refresh();
    }

    fn menu_at(&self, _: usize, _: &mut App) -> Option<Point<Pixels>> {
        None
    }

    fn buffer(&self, _: &App) -> Buffer {
        self.handle.buffer()
    }
}

/// The keys of a list that draws its own rows: rows of measured or mixed height, or few enough not
/// to virtualize. Each row tracks `stop(key)`, and the element around them runs `key_down`. A
/// row's menu keys are the row's own (`row_menu`).
#[derive(Clone)]
pub struct Roving(RowKeys, Rc<RowStops>);

pub fn roving(rows: impl Into<Rc<Vec<ListRow>>>, handle: &ListHandle) -> Roving {
    let rows = rows.into();
    let stops = Rc::new(RowStops {
        rows: rows.clone(),
        handle: handle.clone(),
    });
    let keys = RowKeys {
        rows,
        tree: false,
        stops: stops.clone(),
        calls: Calls::default(),
    };
    Roving(keys, stops)
}

impl Roving {
    /// Right and Left expand, collapse and walk a tree.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(usize, bool, &mut Window, &mut App) + 'static) -> Self {
        self.0.tree = true;
        self.0.calls.toggle = Some(Rc::new(f));
        self
    }

    /// Space, and Enter without `on_open`.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.0.calls.select = Some(Rc::new(f));
        self
    }

    /// Arrow, Home, End and type-ahead moved the stop; without this `on_select` runs for the
    /// first three.
    #[must_use]
    pub fn on_move(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.0.calls.moved = Some(Rc::new(f));
        self
    }

    /// Enter.
    #[must_use]
    pub fn on_open(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.0.calls.open = Some(Rc::new(f));
        self
    }

    /// Up on the first row, back to a filter field.
    #[must_use]
    pub fn on_leave_top(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.0.calls.leave_top = Some(Rc::new(f));
        self
    }

    /// The focus handle of row `key`. One row of the list is its Tab stop: the active one, else
    /// the first enabled.
    pub fn stop(&self, key: &str, cx: &App) -> FocusHandle {
        let rows = &self.1.rows;
        let active = self.1.handle.active();
        let active = active.filter(|a| rows.iter().any(|r| &r.key == a && !r.disabled));
        let stop: Option<SharedString> =
            active.or_else(|| rows.iter().find(|r| !r.disabled).map(|r| r.key.clone()));
        let stop = stop.is_some_and(|s| s == key);
        self.1.handle.row_focus(key, stop, cx)
    }

    /// Moves the focus to row `index`: Down from a filter field.
    pub fn focus(&self, index: usize, window: &mut Window, cx: &mut App) {
        if index < self.1.rows.len() {
            self.1.move_to(index, index, window, cx);
        }
    }

    pub fn key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        self.0.key_down(event, window, cx);
    }

    /// The keys `key_down` acts on for rows with no label and no row menu, for a host that
    /// builds its rows only for those.
    pub fn takes(key: &str) -> bool {
        matches!(
            key,
            "enter" | "space" | "up" | "down" | "home" | "end" | "left" | "right"
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{
        Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, div, px,
    };

    use super::*;

    fn flat(disabled: &[bool]) -> Vec<NavRow> {
        disabled
            .iter()
            .map(|&disabled| NavRow {
                disabled,
                ..NavRow::default()
            })
            .collect()
    }

    #[test]
    fn down_skips_disabled_and_stops_at_the_end() {
        let rows = flat(&[false, true, false]);
        assert_eq!(navigate(&rows, Some(0), "down", false), NavAction::Move(2));
        assert_eq!(navigate(&rows, Some(2), "down", false), NavAction::None);
        assert_eq!(navigate(&rows, Some(2), "up", false), NavAction::Move(0));
        assert_eq!(navigate(&rows, None, "down", false), NavAction::Move(0));
        assert_eq!(navigate(&rows, None, "up", false), NavAction::Move(0));
        assert_eq!(navigate(&rows, Some(0), "end", false), NavAction::Move(2));
    }

    #[test]
    fn tree_keys_expand_descend_and_climb() {
        let group = NavRow {
            has_children: true,
            ..NavRow::default()
        };
        let child = NavRow {
            depth: 1,
            ..NavRow::default()
        };
        let mut rows = vec![group.clone(), child.clone()];
        assert_eq!(
            navigate(&rows, Some(0), "right", true),
            NavAction::Expand(0)
        );
        rows[0].expanded = true;
        assert_eq!(navigate(&rows, Some(0), "right", true), NavAction::Move(1));
        assert_eq!(navigate(&rows, Some(1), "left", true), NavAction::Move(0));
        assert_eq!(
            navigate(&rows, Some(0), "left", true),
            NavAction::Collapse(0)
        );
        assert_eq!(navigate(&rows, Some(0), "right", false), NavAction::None);
    }

    #[test]
    fn typeahead_cycles_a_repeated_letter_and_prefix_matches_a_word() {
        let rows = [Some("alpha"), Some("beta"), Some("bravo"), None];
        let mut ahead = Typeahead::default();
        assert_eq!(ahead.press('b', &rows, Some(0)), Some(1));
        assert_eq!(ahead.press('b', &rows, Some(1)), Some(2));
        ahead.reset();
        assert_eq!(ahead.press('b', &rows, Some(2)), Some(1));
        assert_eq!(ahead.press('r', &rows, Some(1)), Some(2));
        ahead.reset();
        assert_eq!(ahead.press('x', &rows, Some(2)), None);
    }

    struct Leaving {
        handle: ListHandle,
        left: Rc<Cell<u32>>,
    }

    impl Render for Leaving {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let left = self.left.clone();
            let rows = vec![ListRow::new("a", "a"), ListRow::new("b", "b")];
            let keys =
                roving(rows, &self.handle).on_leave_top(move |_, _| left.set(left.get() + 1));
            let row = |key: &'static str, cx: &App| {
                div().id(key).h(px(20.0)).track_focus(&keys.stop(key, cx))
            };
            let rows = [row("a", cx), row("b", cx)];
            div()
                .on_key_down(move |event, window, cx| keys.key_down(event, window, cx))
                .children(rows)
        }
    }

    #[gpui::test]
    fn up_leaves_the_list_only_from_its_first_row(cx: &mut TestAppContext) {
        let handle = ListHandle::new();
        let left = Rc::new(Cell::new(0));
        let (held, seen) = (handle.clone(), left.clone());
        let (_, cx) = cx.add_window_view(move |_, _| Leaving {
            handle: held,
            left: seen,
        });
        cx.update(|window, cx| handle.row_focus("a", true, cx).focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("down up");
        assert_eq!(left.get(), 0);
        cx.simulate_keystrokes("up");
        assert_eq!(left.get(), 1);
        assert_eq!(handle.active().as_deref(), Some("a"));
    }
}
