//! A side panel with a searchable tree: the key scope and callbacks of its list, its search field
//! and its header buttons.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Empty, Entity, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    SharedString, Styled as _, Subscription, Task, WeakEntity, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{
    ActionButton, ROW_CONTROL, icon_button, is_menu_key, measured, tool_button,
};
use kira_ui::forms::InlineEdit;
use kira_ui::list::{ListHandle, ListRow, RowCtx, virtual_list};
use kira_ui::mark::mark;
use kira_ui::style::Density;
use kira_ui::timer::Debounce;
use kira_ui::tokens::lengths;

use super::panel_search::{PanelSearch, panel_search_field, text_input_focused};
use crate::settings::SettingsStore;
use crate::shortcuts::{Scope, Shortcut, ShortcutId, chord};
use crate::text::t;

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(150);

/// [`TreePanel::list`] and [`TreePanel::key_at`] over `list` and keyed `rows` fields.
#[macro_export]
macro_rules! tree_row_keys {
    () => {
        fn list(&self) -> &::kira_ui::list::ListHandle {
            &self.list
        }

        fn key_at(&self, index: usize) -> Option<::gpui::SharedString> {
            self.rows.get(index).map(|r| r.key.clone().into())
        }
    };
}

/// An inline rename field over a row, focused once it is drawn.
pub fn rename_field<V: 'static>(
    testid: &'static str,
    label: impl Into<SharedString>,
    value: &str,
    commit: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
    cancel: impl Fn(&mut V, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InlineEdit> {
    let panel = cx.weak_entity();
    let cancelled = panel.clone();
    let label = label.into();
    let editor = cx.new(|cx| {
        InlineEdit::new(
            testid,
            label,
            value,
            move |name, _, cx: &mut App| {
                panel.update(cx, |this, cx| commit(this, name, cx)).ok();
                Task::ready(Ok(()))
            },
            move |_, cx: &mut App| {
                cancelled.update(cx, |this, cx| cancel(this, cx)).ok();
            },
            window,
            cx,
        )
    });
    let focused = editor.clone();
    window.defer(cx, move |window, cx| {
        focused.update(cx, |editor, cx| editor.focus(window, cx));
    });
    editor
}

pub trait TreePanel: PanelSearch {
    /// Alt+Up, Alt+Down and a drag of one row onto another call [`TreePanel::reorder`].
    const REORDERS: bool = false;
    /// Rows reorder by drag alone, not by Alt+Up and Alt+Down.
    const DRAG_ONLY: bool = false;
    /// Most ancestors of the top row pinned over the list, each drawn by
    /// [`TreePanel::sticky_row`]; 0 pins none.
    const STICKY: usize = 0;
    /// The list's second name, where specs also reach it by the web's class.
    const PART: Option<&'static str> = None;

    /// The height of one row; the settings' density unless a tree draws taller ones.
    fn row_height(&self, cx: &App) -> Pixels {
        row_height(cx)
    }

    fn list(&self) -> &ListHandle;
    fn key_at(&self, index: usize) -> Option<SharedString>;
    fn select(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>);
    fn open(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>);
    /// A row took the focus from outside the list's keys and clicks; a tree whose selection is
    /// only a highlight follows it.
    fn focused(&mut self, _key: &str, _window: &mut Window, _cx: &mut Context<Self>) {}
    fn set_open(&mut self, key: &str, open: bool, window: &mut Window, cx: &mut Context<Self>);
    fn row_menu(
        &mut self,
        key: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    fn background_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    /// A tree chord, while no text input holds the focus.
    fn chord(&mut self, chord: &Shortcut, window: &mut Window, cx: &mut Context<Self>);
    fn reorder(&mut self, _from: usize, _to: usize, _cx: &mut Context<Self>) {}
    fn sticky_row(
        &mut self,
        _index: usize,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        Empty.into_any_element()
    }
}

/// Runs `f` on the panel with the key of row `index`.
fn at_row<V: TreePanel>(
    panel: &WeakEntity<V>,
    index: usize,
    cx: &mut App,
    f: impl FnOnce(&mut V, &str, &mut Context<V>),
) {
    panel
        .update(cx, |panel, cx| {
            if let Some(key) = panel.key_at(index) {
                f(panel, &key, cx);
            }
        })
        .ok();
}

/// The density the Appearance setting names.
pub fn density(cx: &App) -> Density {
    match SettingsStore::get(cx).appearance.row_density.as_str() {
        "compact" => Density::Compact,
        _ => Density::Comfortable,
    }
}

/// The row height of the settings' density.
pub fn row_height(cx: &App) -> Pixels {
    density(cx).row_height()
}

/// `rows` as a tree at the settings' row height, with its key context and its menu on the empty
/// space. The result holds the tree alone, so that keys and menus of what the caller adds below
/// stay their own.
pub fn tree_scope<V: TreePanel>(
    testid: &'static str,
    rows: Vec<ListRow>,
    row: impl Fn(RowCtx, &mut Window, &mut App) -> AnyElement + 'static,
    panel: &V,
    cx: &mut Context<V>,
) -> Div {
    let height = panel.row_height(cx);
    let weak = cx.weak_entity();
    let (select, open, toggle, menu) = (weak.clone(), weak.clone(), weak.clone(), weak.clone());
    let focused = weak.clone();
    let mut list = virtual_list(testid, Rc::new(rows), height, row)
        .handle(panel.list())
        .on_select(move |index, window, cx| {
            at_row(&select, index, cx, |v, key, cx| v.select(key, window, cx));
        })
        .on_row_focus(move |index, window, cx| {
            at_row(&focused, index, cx, |v, key, cx| v.focused(key, window, cx));
        })
        .on_open(move |index, window, cx| {
            at_row(&open, index, cx, |v, key, cx| v.open(key, window, cx));
        })
        .on_toggle(move |index, expand, window, cx| {
            at_row(&toggle, index, cx, |v, key, cx| {
                v.set_open(key, expand, window, cx);
            });
        })
        .on_menu(move |index, at, window, cx| {
            at_row(&menu, index, cx, |v, key, cx| {
                v.row_menu(key, at, window, cx)
            });
        });
    if let Some(name) = V::PART {
        list = list.part(name);
    }
    if V::STICKY > 0 {
        let pinned = weak.clone();
        list = list.sticky(V::STICKY, move |index, window, cx| {
            pinned
                .update(cx, |v, cx| v.sticky_row(index, window, cx))
                .unwrap_or_else(|_| Empty.into_any_element())
        });
    }
    if V::REORDERS {
        list = list
            .drag_only(V::DRAG_ONLY)
            .on_reorder(move |from, to, _, cx| {
                weak.update(cx, |v, cx| v.reorder(from, to, cx)).ok();
            });
    }
    let drawn = Rc::new(Cell::new(Bounds::default()));
    div()
        .key_context(Scope::Tree.key_context().unwrap_or_default())
        .flex()
        .flex_col()
        .size_full()
        .on_action(cx.listener(|view, chord: &Shortcut, window, cx| {
            let row_control = chord.id == ShortcutId::TreeOpen
                && window
                    .context_stack()
                    .iter()
                    .any(|context| context.contains(ROW_CONTROL));
            if text_input_focused(window) || row_control {
                cx.propagate();
            } else {
                view.chord(chord, window, cx);
            }
        }))
        .child(mark(
            "tree-background",
            measured(drawn.clone(), list)
                .flex_1()
                .min_h_0()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|view, event: &MouseDownEvent, window, cx| {
                        view.background_menu(event.position, window, cx);
                    }),
                )
                // A row takes the menu key for itself; with no row under it, the panel's menu.
                .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                    if is_menu_key(&event.keystroke) && !text_input_focused(window) {
                        cx.stop_propagation();
                        view.background_menu(drawn.get().origin, window, cx);
                    }
                })),
        ))
}

/// The search field of a panel: its input, whether it shows, and the delay before a typed query
/// applies.
pub struct SearchField<V: 'static> {
    pub input: Entity<InputState>,
    pub shown: bool,
    debounce: Debounce<V>,
}

impl<V: 'static> SearchField<V> {
    /// `field` finds this in the panel; `apply` takes a typed query.
    pub fn new(
        window: &mut Window,
        cx: &mut Context<V>,
        field: fn(&mut V) -> &mut SearchField<V>,
        apply: fn(&mut V, &str, &mut Context<V>),
    ) -> (Self, Subscription) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&input, move |view, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                field(view).debounce.call(cx, move |view, cx| {
                    let query = input.read(cx).value().to_string();
                    apply(view, &query, cx);
                });
            }
        });
        let this = Self {
            input,
            shown: false,
            debounce: Debounce::new(SEARCH_DEBOUNCE),
        };
        (this, subscription)
    }

    /// Shows and focuses the field, or hides and empties it. `searchable` is false when the panel
    /// has nothing to search. The caller applies the empty query after a hide.
    pub fn toggle(&mut self, searchable: bool, window: &mut Window, cx: &mut App) {
        self.shown = !self.shown && searchable;
        if self.shown {
            let focus = self.input.read(cx).presentation().focus_handle().clone();
            focus.focus(window, cx);
        } else {
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    /// The field with its padding, while shown. Close and Escape empty it.
    pub fn field(&self, testid: &'static str, cx: &App) -> Option<AnyElement> {
        self.shown.then(|| {
            div()
                .p(px(lengths::S_2))
                .child(panel_search_field(testid, &self.input, cx))
                .into_any_element()
        })
    }

    /// The header's Search button; the caller wires the press to [`SearchField::toggle`].
    pub fn button(&self, cx: &App) -> ActionButton {
        let label = if self.shown {
            common::ACTION_HIDE_SEARCH_LABEL
        } else {
            common::ACTION_SEARCH_LABEL
        };
        icon_button("toggle-search", "search", t(cx, label, &[])).pressed(self.shown)
    }
}

/// An icon button of a panel header, with its name and chord in the tooltip.
pub fn header_button(
    id: &'static str,
    icon: &'static str,
    label: impl Into<SharedString>,
    shortcut: Option<ShortcutId>,
    cx: &App,
) -> ActionButton {
    let button = tool_button(id, icon, label);
    match shortcut {
        Some(id) => button.tip_chord(chord(id, cx)),
        None => button,
    }
}
