//! The context menu's host: the model's items as `kira_ui` rows, run after the menu closes.

use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div};
use kira_ui::overlay::menu::{MenuEntry, RadioRow, Row};
use kira_ui::overlay::{self, Callback};

use super::hue::hue;
use super::layers::{LayerSlot, LayerStack, follow};
use crate::dialogs::context_menu::{ContextMenu, Entry, MenuItem, Run};
use crate::shortcuts;

fn row(entry: &Entry) -> Row {
    let mut row = Row::new(entry.id.clone(), entry.label.clone()).disabled(entry.disabled);
    row.test_id = entry.test_id.clone();
    row.detail = entry.detail.clone();
    row.icon = entry.icon.clone();
    row.hint = entry.hint.clone();
    row.swatch = entry.swatch.as_deref().and_then(hue);
    row
}

fn callback(run: &Run) -> Callback {
    let run = run.clone();
    Rc::new(move |_, cx| run(cx))
}

/// The widget's rows for `items`; a shortcut prints as the key bound to its id.
pub fn entries(items: &[MenuItem], cx: &App) -> Vec<MenuEntry> {
    items
        .iter()
        .map(|item| match item {
            MenuItem::Item {
                entry,
                danger,
                shortcut,
                run,
            } => {
                let mut row = row(entry);
                row.shortcut = shortcut.map(|id| SharedString::from(shortcuts::hint(id, cx)));
                let item = MenuEntry::item(row, {
                    let run = callback(run);
                    move |window, cx| run(window, cx)
                });
                if *danger { item.danger() } else { item }
            }
            MenuItem::Submenu { entry, items } => {
                MenuEntry::submenu(row(entry), entries(items, cx))
            }
            MenuItem::Separator => MenuEntry::Separator,
            MenuItem::Radio { id, value, items } => MenuEntry::radio(
                id.clone(),
                value.as_deref(),
                items
                    .iter()
                    .map(|item| match item {
                        crate::dialogs::context_menu::RadioRow::Option(option) => {
                            let run = callback(&option.run);
                            let mut radio = RadioRow::option(
                                row(&option.entry),
                                option.value.as_deref(),
                                move |window, cx| run(window, cx),
                            );
                            if let RadioRow::Option(widget) = &mut radio {
                                widget.rerun = option.rerun;
                            }
                            radio
                        }
                        crate::dialogs::context_menu::RadioRow::Separator => RadioRow::Separator,
                    })
                    .collect(),
            ),
            MenuItem::Checkbox {
                entry,
                checked,
                keep_open,
                run,
            } => {
                let run = callback(run);
                let mut item =
                    MenuEntry::checkbox(row(entry), *checked, move |window, cx| run(window, cx));
                if let MenuEntry::Checkbox {
                    keep_open: open, ..
                } = &mut item
                {
                    *open = *keep_open;
                }
                item
            }
            MenuItem::Label(text) => MenuEntry::Label(text.clone()),
        })
        .collect()
}

/// Draws the window's [`ContextMenu`] at its point while it is open.
pub struct MenuHost {
    menu: Entity<ContextMenu>,
    layers: Entity<LayerStack>,
    slot: LayerSlot,
    _subscriptions: Vec<Subscription>,
}

impl MenuHost {
    pub fn new(
        menu: Entity<ContextMenu>,
        layers: Entity<LayerStack>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe_in(&menu, window, |this, menu, window, cx| {
                let open = menu.read(cx).is_open();
                this.slot.sync(open, &this.layers, window, cx);
                cx.notify();
            }),
            follow(&layers, cx),
        ];
        Self {
            menu,
            layers,
            slot: LayerSlot::default(),
            _subscriptions: subscriptions,
        }
    }
}

impl Render for MenuHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.menu.read(cx);
        if !model.is_open() {
            return div().into_any_element();
        }
        let items = entries(model.items(), cx);
        let menu = self.menu.clone();
        overlay::context_menu(model.position(), items)
            .top(self.slot.is_top(&self.layers, cx))
            .on_close(move |window, cx| close(&menu, window, cx))
            .into_any_element()
    }
}

/// Closes the menu, runs what waited for it and gives focus back: to the owner's fallback when
/// the invoking element is gone, else to the layer's opener (the slot does that).
fn close(menu: &Entity<ContextMenu>, window: &mut Window, cx: &mut App) {
    let fallback = menu.update(cx, |menu, cx| {
        menu.close(cx);
        menu.run_after_close(cx);
        menu.take_restore_focus()
    });
    if let Some(fallback) = fallback {
        window.defer(cx, move |_, cx| fallback(cx));
    }
}
