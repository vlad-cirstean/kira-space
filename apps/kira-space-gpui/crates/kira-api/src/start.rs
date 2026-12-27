//! The module's front door while no request is open.

use gpui::prelude::*;
use gpui::{Context, Entity, SharedString, Window, div};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::slices::SliceWindow;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::{shared, studio};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, module_start};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip_card;

use crate::panel::CollectionsPanel;
use crate::tabs;

pub(crate) struct ApiStart {
    tabs: Entity<TabsStore>,
    panel: Entity<CollectionsPanel>,
}

impl ApiStart {
    pub(crate) fn new(win: &SliceWindow, panel: Entity<CollectionsPanel>) -> Self {
        Self {
            tabs: win.stores.tabs.clone(),
            panel,
        }
    }
}

impl Render for ApiStart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let say = |message, cx: &Context<Self>| SharedString::from(t(cx, message, &[]));
        let new_request = say(studio::API_COMMON_NEW_REQUEST_LABEL, cx);
        let tabs = self.tabs.clone();
        let add = action_button("new-request-start")
            .icon("add")
            .label(new_request.clone())
            .tooltip(tooltip_card(new_request).shortcut(chord(ShortcutId::AppNew, cx)))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| tabs::open(&tabs, tabs::HTTP, kira_wire::Json::Null, cx));
        let new_grpc = say(shared::GRPC_NEW_REQUEST_TITLE, cx);
        let tabs = self.tabs.clone();
        let grpc = action_button("new-grpc-request-start")
            .icon("symbol-interface")
            .label(new_grpc.clone())
            .tooltip(tooltip_card(new_grpc).shortcut(chord(ShortcutId::AppNewAlternate, cx)))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| tabs::open(&tabs, tabs::GRPC, kira_wire::Json::Null, cx));
        let import = say(studio::API_COMMON_IMPORT_COLLECTION_LABEL, cx);
        let panel = self.panel.clone();
        let collection = action_button("import-collection-start")
            .icon("cloud-download")
            .label(import.clone())
            .tooltip(tooltip_card(import).shortcut(chord(ShortcutId::AppImport, cx)))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| panel.update(cx, |panel, cx| panel.import(cx)));
        let curl = say(studio::API_COMMON_IMPORT_CURL_LABEL, cx);
        let panel = self.panel.clone();
        let import_curl = action_button("import-curl-start")
            .icon("terminal")
            .label(curl)
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| panel.update(cx, |panel, cx| panel.import_curl(cx)));
        let state = module_start(say(studio::API_START_EMPTY, cx))
            .description(say(studio::API_START_EMPTY_HINT, cx))
            .icon("globe")
            .fill(true)
            .child(add)
            .secondary(grpc)
            .secondary(collection)
            .secondary(import_curl);
        mark("api-start", div().size_full().child(state)).data("slot", "module-start")
    }
}
