//! The Variables tab: a row per name, a column per file (the collection default, then each
//! environment). Every commit is a backend edit; the file is the draft.

mod actions;
mod cells;
mod data;
mod dialog;
mod history;
mod problems;
mod reveal;
mod secrets;
mod status;
mod table;
mod view;

use gpui::{App, AppContext as _, Entity, SharedString, Window};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::commands::Registration;
use kira_core::per_window::PerWindow;
use kira_core::slices::SliceWindow;
use kira_core::tabs::{OpenTab, TabIcon, TabKind};
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_wire::Json;
use kira_wire::model::TabRecord;
use serde_json::json;

pub(crate) use actions::{ShowsError, confirm, report, run, send as send_edits};
pub(crate) use data::EnvData;
pub(crate) use problems::ConfigProblems;
pub(crate) use reveal::{Key as VariableKey, Revealed, Revealer, reveal};
pub(crate) use status::{StatusView, manage_items};
pub(crate) use table::{radio, radios};
pub(crate) use view::EnvironmentsView;

use self::dialog::DialogHost;

pub(crate) const KIND: &str = "environments-editor";

pub(crate) struct EnvironmentsKind;

impl TabKind for EnvironmentsKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        stored.is_object().then_some(stored)
    }

    fn default_state(&self) -> Json {
        json!({})
    }

    /// Nothing to vary: a duplicate is the same tab.
    fn duplicate(&self, _: &TabRecord) -> Json {
        json!({})
    }

    fn title(&self, _: &TabRecord, cx: &App) -> SharedString {
        t(cx, common::MODULE_VARIABLES_LABEL, &[]).into()
    }

    fn icon(&self, _: &TabRecord, _: &App) -> TabIcon {
        TabIcon::Named("variable-group".into())
    }

    fn drop_resources(&self, _: &str, _: &mut App) {}

    fn module(&self) -> Option<&'static str> {
        Some("api")
    }
}

/// A collection the tab was asked to focus, taken by the view when it next draws.
#[derive(Default)]
struct Focus(Option<String>);

#[derive(Default)]
struct Dialogs(Option<Entity<DialogHost>>);

/// The window's one host of the variables file dialog.
pub(crate) fn dialog_host(
    win: &SliceWindow,
    window: &mut Window,
    cx: &mut App,
) -> Entity<DialogHost> {
    let slot = PerWindow::<Dialogs>::of(&win.key, cx, |_| Dialogs::default());
    if let Some(host) = &slot.read(cx).0 {
        return host.clone();
    }
    let host = cx.new(|cx| DialogHost::new(window, cx));
    slot.update(cx, |slot, _| slot.0 = Some(host.clone()));
    host
}

fn focus_of(key: &str, cx: &mut App) -> Entity<Focus> {
    PerWindow::<Focus>::of(key, cx, |_| Focus::default())
}

/// Serves "open the Variables tab", from the collections panel, the import report and chords.
pub(crate) fn register(win: &SliceWindow, window: &mut Window, cx: &mut App) -> Registration {
    let (tabs, mode, key) = (
        win.stores.tabs.clone(),
        win.stores.mode.clone(),
        win.key.clone(),
    );
    Actions::serve::<OpenEnvironments>(
        window,
        move |action, _, cx| {
            if let Some(id) = action.collection_id {
                focus_of(&key, cx).update(cx, |focus, cx| {
                    focus.0 = Some(id);
                    cx.notify();
                });
            }
            if mode.read(cx).active() == "ade" {
                mode.update(cx, |mode, cx| mode.set_mode("api", cx));
            }
            let tab = OpenTab {
                kind: KIND.to_owned(),
                path: "environments".to_owned(),
                reuse: true,
                ..OpenTab::default()
            };
            tabs.update(cx, |tabs, cx| {
                tabs.open(tab, cx);
            });
        },
        cx,
    )
}

/// The view behind a tab of [`KIND`].
pub(crate) fn tab_view(
    win: &SliceWindow,
    window: &mut Window,
    cx: &mut App,
) -> Entity<EnvironmentsView> {
    cx.new(|cx| EnvironmentsView::new(win, window, cx))
}

pub(crate) use view::inline_field;
