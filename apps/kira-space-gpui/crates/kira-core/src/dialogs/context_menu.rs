//! The context menu's model: its items, where it opened, and what runs after it closed.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyWindowHandle, App, Context, Pixels, Point, SharedString, WeakEntity, Window, point, px,
};
use kira_ui::overlay::TooltipCard;

use crate::shortcuts::ShortcutId;
use crate::view::dialog_host::run_later;

/// What a menu item does. The menu closes first, so an item that moves focus itself uses
/// [`ContextMenu::after_close`].
pub type Run = Rc<dyn Fn(&mut App)>;

/// Returns focus to the owner's list.
pub type Restore = Rc<dyn Fn(&mut App)>;

type Later = Box<dyn FnOnce(&mut App)>;

/// What every kind of item shows.
#[derive(Clone, Default)]
pub struct Entry {
    pub id: SharedString,
    /// Test handle; defaults to `menu-item-<id>`.
    pub test_id: Option<SharedString>,
    pub label: SharedString,
    pub detail: Option<SharedString>,
    pub icon: Option<SharedString>,
    pub swatch: Option<SharedString>,
    pub hint: Option<SharedString>,
    /// A tooltip of its own instead of `hint`.
    pub card: Option<TooltipCard>,
    pub disabled: bool,
}

impl Entry {
    /// An enabled entry with no icon.
    pub fn plain(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    /// An enabled entry with a codicon.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: &'static str,
    ) -> Self {
        Self::plain(id, label).icon(SharedString::new_static(icon))
    }

    #[must_use]
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    #[must_use]
    pub fn swatch(mut self, swatch: impl Into<SharedString>) -> Self {
        self.swatch = Some(swatch.into());
        self
    }

    #[must_use]
    pub fn card(mut self, card: Option<TooltipCard>) -> Self {
        self.card = card;
        self
    }

    #[must_use]
    pub fn test_id(mut self, test_id: impl Into<SharedString>) -> Self {
        self.test_id = Some(test_id.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn testid(&self) -> String {
        self.test_id
            .as_ref()
            .map_or_else(|| format!("menu-item-{}", self.id), ToString::to_string)
    }
}

/// For the setters an optional or conditional value takes.
impl gpui::prelude::FluentBuilder for Entry {}

#[derive(Clone)]
pub struct RadioOption {
    pub entry: Entry,
    /// Unique within the radio; `None` is the "none" option.
    pub value: Option<SharedString>,
    /// Reselecting the current option does nothing unless set.
    pub rerun: bool,
    pub run: Run,
}

#[derive(Clone)]
pub enum RadioRow {
    Option(Box<RadioOption>),
    Separator,
}

impl RadioRow {
    /// An option whose id is its value, with no icon.
    pub fn value(
        value: impl Into<SharedString>,
        test_id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        swatch: Option<SharedString>,
        run: impl Fn(&mut App) + 'static,
    ) -> Self {
        let value = value.into();
        Self::Option(Box::new(RadioOption {
            entry: Entry::plain(value.clone(), label)
                .test_id(test_id)
                .when_some(swatch, Entry::swatch),
            value: Some(value),
            rerun: false,
            run: Rc::new(run),
        }))
    }
}

#[derive(Clone)]
pub enum MenuItem {
    Item {
        entry: Entry,
        danger: bool,
        /// By id, never a display string: the printed key and the key that runs are one table.
        shortcut: Option<ShortcutId>,
        run: Run,
    },
    Submenu {
        entry: Entry,
        items: Vec<MenuItem>,
    },
    Separator,
    /// `value` marks the current option.
    Radio {
        id: SharedString,
        value: Option<SharedString>,
        items: Vec<RadioRow>,
    },
    Checkbox {
        entry: Entry,
        checked: bool,
        /// For a facet list toggled several times in a row.
        keep_open: bool,
        run: Run,
    },
    Label(SharedString),
    Note {
        testid: SharedString,
        lines: Vec<kira_ui::overlay::NoteLine>,
    },
}

impl MenuItem {
    /// An item that prints `shortcut`, red when `danger`.
    pub fn action(
        entry: Entry,
        shortcut: Option<ShortcutId>,
        danger: bool,
        run: impl Fn(&mut App) + 'static,
    ) -> Self {
        Self::Item {
            entry,
            danger,
            shortcut,
            run: Rc::new(run),
        }
    }

    pub fn item(entry: Entry, run: impl Fn(&mut App) + 'static) -> Self {
        Self::Item {
            entry,
            danger: false,
            shortcut: None,
            run: Rc::new(run),
        }
    }

    /// An item that runs `run` on `view` in the window `handle`, once the menu's update ended.
    pub fn on_view<V: 'static>(
        entry: Entry,
        view: WeakEntity<V>,
        handle: AnyWindowHandle,
        run: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Self {
        let run = Rc::new(run);
        Self::item(entry, move |cx| {
            let run = run.clone();
            run_later(view.clone(), handle, cx, move |view, window, cx| {
                run(view, window, cx);
            });
        })
    }

    #[must_use]
    pub fn danger(mut self) -> Self {
        if let Self::Item { danger, .. } = &mut self {
            *danger = true;
        }
        self
    }

    /// Prints `id` as the item's shortcut.
    #[must_use]
    pub fn chorded(mut self, id: ShortcutId) -> Self {
        if let Self::Item { shortcut, .. } = &mut self {
            *shortcut = Some(id);
        }
        self
    }

    #[must_use]
    pub fn enabled(mut self, on: bool) -> Self {
        if let Self::Item { entry, .. } = &mut self {
            entry.disabled = !on;
        }
        self
    }
}

/// Finds the enabled item that prints `id`, in the menu or one submenu down.
fn find_shortcut(items: &[MenuItem], id: ShortcutId) -> Option<&Run> {
    fn direct(item: &MenuItem, id: ShortcutId) -> Option<&Run> {
        match item {
            MenuItem::Item {
                entry,
                shortcut: Some(shortcut),
                run,
                ..
            } if *shortcut == id && !entry.disabled => Some(run),
            _ => None,
        }
    }
    items.iter().find_map(|item| match item {
        MenuItem::Submenu { items, .. } => items.iter().find_map(|sub| direct(sub, id)),
        other => direct(other, id),
    })
}

/// Runs the item of `items` that prints `id`; `false` when none can run. Goes through the menu's
/// own items, so the printed shortcut and the action stay one object and `disabled` holds.
pub fn run_shortcut(items: &[MenuItem], id: ShortcutId, cx: &mut App) -> bool {
    match find_shortcut(items, id) {
        Some(run) => {
            run(cx);
            true
        }
        None => false,
    }
}

/// A row chord from a view's key handler: runs the menu row bound to `id` once the view is free
/// again, as that row updates it; with none, the key goes on.
pub fn defer_shortcut(items: Vec<MenuItem>, id: ShortcutId, cx: &mut App) {
    let bound = items
        .iter()
        .any(|item| matches!(item, MenuItem::Item { shortcut, .. } if *shortcut == Some(id)));
    if !bound {
        cx.propagate();
        return;
    }
    cx.defer(move |cx| {
        run_shortcut(&items, id, cx);
    });
}

#[derive(Default)]
pub struct ContextMenu {
    open: bool,
    at: Point<Pixels>,
    items: Vec<MenuItem>,
    /// The menu's own test id; `None` for `context-menu`.
    testid: Option<&'static str>,
    /// The menu ends at the point instead of starting there.
    align_end: bool,
    /// Runs on close when the invoking element is gone (a virtual row scrolled away).
    restore_focus: Option<Restore>,
    after_close: Vec<Later>,
}

impl ContextMenu {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn position(&self) -> Point<Pixels> {
        self.at
    }

    pub fn items(&self) -> &[MenuItem] {
        &self.items
    }

    /// Opens at a point: a right click, or the corner of the button that opened it.
    pub fn open_at(
        &mut self,
        at: Point<Pixels>,
        items: Vec<MenuItem>,
        restore_focus: Option<Restore>,
        cx: &mut Context<Self>,
    ) {
        self.restore_focus = restore_focus;
        self.testid = None;
        self.align_end = false;
        self.items = items;
        self.at = at;
        self.open = true;
        cx.notify();
    }

    /// Names the open menu for the specs that read it by its own test id.
    pub fn set_testid(&mut self, testid: &'static str, cx: &mut Context<Self>) {
        self.testid = Some(testid);
        cx.notify();
    }

    pub fn align_end(&mut self, cx: &mut Context<Self>) {
        self.align_end = true;
        cx.notify();
    }

    pub fn ends_at_point(&self) -> bool {
        self.align_end
    }

    pub fn testid(&self) -> Option<&'static str> {
        self.testid
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    /// The owner's fallback for returning focus, taken once.
    pub fn take_restore_focus(&mut self) -> Option<Restore> {
        self.restore_focus.take()
    }

    /// Runs `work` once the menu closed; when it is closed, once this update ended. It may open a
    /// menu. For an item that moves focus
    /// itself (inline rename): an open menu traps focus, and closing would take it back.
    pub fn after_close(&mut self, work: impl FnOnce(&mut App) + 'static, cx: &mut Context<Self>) {
        if self.open {
            self.after_close.push(Box::new(work));
        } else {
            cx.defer(work);
        }
    }

    /// The menu calls this once its close has finished. The work runs after this update.
    pub fn run_after_close(&mut self, cx: &mut Context<Self>) {
        for work in std::mem::take(&mut self.after_close) {
            cx.defer(work);
        }
    }
}

/// The origin used before any pointer position is known.
pub fn origin() -> Point<Pixels> {
    point(px(0.0), px(0.0))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    fn with_shortcut(id: ShortcutId, disabled: bool, hit: Rc<Cell<u32>>) -> MenuItem {
        MenuItem::Item {
            entry: Entry {
                disabled,
                ..Entry::default()
            },
            danger: false,
            shortcut: Some(id),
            run: Rc::new(move |_| hit.set(hit.get() + 1)),
        }
    }

    #[gpui::test]
    fn a_shortcut_runs_an_enabled_item_one_submenu_down(cx: &mut TestAppContext) {
        let id = ShortcutId::AppSettings;
        let hit = Rc::new(Cell::new(0));
        let items = vec![
            with_shortcut(id, true, hit.clone()),
            MenuItem::Submenu {
                entry: Entry::default(),
                items: vec![with_shortcut(id, false, hit.clone())],
            },
        ];
        assert!(cx.update(|cx| run_shortcut(&items, id, cx)));
        assert_eq!(hit.get(), 1);
        let blocked = vec![with_shortcut(id, true, hit.clone())];
        assert!(!cx.update(|cx| run_shortcut(&blocked, id, cx)));
    }

    #[gpui::test]
    fn work_after_the_close_may_open_a_menu(cx: &mut TestAppContext) {
        let menu = cx.new(|_| ContextMenu::default());
        menu.update(cx, |m, cx| m.open_at(origin(), Vec::new(), None, cx));
        let again = menu.clone();
        menu.update(cx, |m, cx| {
            m.after_close(
                move |cx| again.update(cx, |m, cx| m.open_at(origin(), Vec::new(), None, cx)),
                cx,
            );
            m.close(cx);
            m.run_after_close(cx);
        });
        assert!(menu.read_with(cx, |m, _| m.is_open()));
    }

    #[gpui::test]
    fn work_waits_for_the_close(cx: &mut TestAppContext) {
        let menu = cx.new(|_| ContextMenu::default());
        let ran = Rc::new(Cell::new(false));
        menu.update(cx, |m, cx| m.open_at(origin(), Vec::new(), None, cx));
        let flag = ran.clone();
        menu.update(cx, |m, cx| m.after_close(move |_| flag.set(true), cx));
        assert!(!ran.get());
        menu.update(cx, |m, cx| {
            m.close(cx);
            m.run_after_close(cx);
        });
        assert!(ran.get());
    }
}
