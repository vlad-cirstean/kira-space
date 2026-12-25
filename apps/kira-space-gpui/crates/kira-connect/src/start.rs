//! Studio's "nothing open" view: the first connection, or the tables opened lately.

use gpui::prelude::*;
use gpui::{Context, Entity, SharedString, Subscription, Window, div, px};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::slices::SliceWindow;
use kira_core::tabs::OpenTab;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::hue;
use kira_core::view::relative::RelativeTime;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_ui::IconSize;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, Press, action_button, focus_for, module_start, pressable,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::FocusRing as _;
use kira_ui::tokens::colours;
use std::rc::Rc;

use crate::datagrip::DatagripImport;
use crate::dialogs::Dialogs;
use crate::recent::{Entry, Recent};

pub(crate) struct StudioStart {
    dialogs: Entity<Dialogs>,
    import: Entity<DatagripImport>,
    tabs: Entity<TabsStore>,
    connections: Entity<Connections>,
    _subscription: Subscription,
}

impl StudioStart {
    pub(crate) fn new(win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let connections = Connections::shared(cx);
        Self {
            dialogs: Dialogs::of(&win.key, cx),
            import: DatagripImport::of(&win.key, cx),
            tabs: win.stores.tabs.clone(),
            _subscription: cx.observe(&connections, |_, _, cx| cx.notify()),
            connections,
        }
    }

    fn open(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let tab = OpenTab {
            kind: entry.kind.to_owned(),
            connection_id: Some(entry.connection_id.clone()),
            path: entry.path.clone(),
            state: kira_wire::Json::Null,
            workspace_id: None,
            reuse: true,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        self.tabs.update(cx, |tabs, cx| {
            tabs.open(tab, cx);
        });
    }

    fn recent(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let entries = cx.try_global::<Recent>().map(|r| r.0.clone());
        let mut rows = Vec::new();
        for (at, entry) in entries.unwrap_or_default().into_iter().enumerate() {
            // A deleted connection's entry would open a tab that can never be saved.
            let Some(record) = self.connections.read(cx).record(&entry.connection_id) else {
                continue;
            };
            let (name, colour) = (record.name.clone(), record.color.clone());
            let opened = entry.opened_at;
            let ago = window.use_keyed_state(
                SharedString::from(format!("recent-{at}-{opened}")),
                cx,
                |_, cx| RelativeTime::new(opened, cx),
            );
            let glyph = match entry.kind {
                "document" => "json",
                "keyvalue" => "symbol-key",
                "stream" => "broadcast",
                _ => "table",
            };
            let (band, ink) = (hue::band(&colour), hue::hue(&colour));
            let path = SharedString::from(entry.path.clone());
            let focus = focus_for(&format!("recent-row-{at}-{opened}").into(), window, cx);
            let this = cx.weak_entity();
            let press: Press = Rc::new(move |_, cx| {
                this.update(cx, |this, cx| this.open(&entry, cx)).ok();
            });
            let row = pressable(("recent-table", at), &focus, false, Some(press))
                .focus_ring()
                .flex()
                .items_center()
                .gap_by(Space::S3)
                .pad_x(Space::S3)
                .pad_y(Space::S1)
                .when_some(band, |el, (rest, over)| {
                    el.bg(rest.hsla()).hover(move |s| s.bg(over.hsla()))
                })
                .when(band.is_none(), |el| {
                    el.hover(|s| s.bg(colours::BG_ELEVATED.hsla()))
                })
                .child(
                    div()
                        .text_color(ink.unwrap_or(colours::FG_MUTED).hsla())
                        .child(icon(glyph).sized(IconSize::Sm)),
                )
                .child(div().flex_1().min_w_0().truncate().child(text(path)))
                .child(
                    div()
                        .flex()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(format!("{name} \u{b7} ")))
                        .child(ago),
                );
            rows.push(
                mark("recent-table", row)
                    .data("hue", hue::resolved(&colour).to_owned())
                    .into_any_element(),
            );
        }
        rows
    }
}

impl Render for StudioStart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let say = |message, cx: &Context<Self>| SharedString::from(t(cx, message, &[]));
        let (id, state) = if self.connections.read(cx).records().is_empty() {
            let label = say(studio::PROJECT_CONNECTION_DIALOG_NEW_CONNECTION_TITLE, cx);
            let card = tooltip_card(label.clone()).shortcut(chord(ShortcutId::AppNew, cx));
            let dialogs = self.dialogs.clone();
            let add = action_button("first-run-new-connection")
                .icon("add")
                .label(label)
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .tooltip(card)
                .on_press(move |_, cx| dialogs.update(cx, |d, cx| d.open_new(cx)));
            let import_label = say(studio::START_IMPORT_DATA_GRIP_LABEL, cx);
            let card =
                tooltip_card(import_label.clone()).shortcut(chord(ShortcutId::AppImport, cx));
            let import = self.import.clone();
            let scan = action_button("first-run-import-datagrip")
                .icon("cloud-download")
                .label(import_label)
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .tooltip(card)
                .pending(self.import.read(cx).picking())
                .on_press(move |_, cx| import.update(cx, |import, cx| import.choose(cx)));
            let state = module_start(say(studio::START_EMPTY_TITLE, cx))
                .description(say(studio::START_EMPTY_BODY, cx))
                .child(add)
                .secondary(scan);
            ("first-run", state)
        } else {
            let mut state = module_start(say(common::PRODUCT_KIRA_SPACE_LABEL, cx))
                .description(say(studio::START_OPEN_HINT, cx));
            let rows = self.recent(window, cx);
            if !rows.is_empty() {
                state = state.child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(420.0))
                        .child(text(say(studio::START_RECENT_LABEL, cx)))
                        .children(rows),
                );
            }
            ("no-tab-open", state)
        };
        mark(
            id,
            div().size_full().child(state.icon("database").fill(true)),
        )
        .data("slot", "module-start")
    }
}
