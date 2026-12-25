//! The active environment in the status bar of every module; a click opens the picker.

use kira_ui::IconSize;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::Width;
use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_core::view::overlays::open_named_menu;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::environments::active_environment;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::text;
use kira_ui::overlay::tooltip_card;
use kira_wire::bridge::ENVIRONMENTS_SERVICE_LIST;
use kira_wire::model::Environment;

use super::actions;
use super::data::follow;

pub(crate) struct StatusView {
    window: AnyWindowHandle,
    environments: Option<Query<Vec<Environment>>>,
    _subscriptions: Vec<Subscription>,
}

impl StatusView {
    pub(crate) fn new(_: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let environments = Key::new(ENVIRONMENTS_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> = follow(cx).into();
        subscriptions.extend(environments.as_ref().map(|q| q.observe(cx)));
        Self {
            window: window.window_handle(),
            environments,
            _subscriptions: subscriptions,
        }
    }

    fn list<'a>(&'a self, cx: &'a App) -> &'a [Environment] {
        self.environments
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(&[], Vec::as_slice)
    }

    fn menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
        let list = self.list(cx);
        let current = active_environment(list).map(|e| e.id.clone());
        let choose = |_: &mut Self, id: String, cx: &mut Context<Self>| {
            let call = actions::set_active_environment(id, cx);
            actions::run(call, cx, |_, _, _| {});
        };
        let mut rows = vec![super::table::radio(
            "api-environment-option-none",
            "",
            &t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
            Some("none".to_owned()),
            &weak,
            choose,
        )];
        rows.extend(list.iter().map(|e| {
            super::table::radio(
                "api-environment-option",
                &e.id,
                &e.name,
                Some(e.color.clone()),
                &weak,
                choose,
            )
        }));
        let mut items =
            super::table::radios("environment", Some(current.unwrap_or_default()), rows);
        items.extend(manage_items(self.window, None, cx));
        items
    }
}

/// The last rows of an environment menu: the way to the environments tab.
pub(crate) fn manage_items(
    window: AnyWindowHandle,
    collection_id: Option<String>,
    cx: &App,
) -> [MenuItem; 2] {
    let item = MenuItem::Item {
        entry: Entry {
            id: "manage".into(),
            test_id: Some("api-environment-manage".into()),
            label: t(cx, workbench::ENVIRONMENTS_MANAGE_LABEL, &[]).into(),
            icon: Some("settings-gear".into()),
            ..Entry::default()
        },
        danger: false,
        shortcut: Some(ShortcutId::AppEnvironments),
        run: Rc::new(move |cx: &mut App| {
            let open = OpenEnvironments {
                collection_id: collection_id.clone(),
            };
            Actions::run(open, window, cx);
        }),
    };
    [MenuItem::Separator, item]
}

impl Render for StatusView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, name) = active_environment(self.list(cx))
            .map(|e| (e.id.clone(), e.name.clone()))
            .unwrap_or_default();
        let shown = if id.is_empty() {
            t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[])
        } else {
            name.clone()
        };
        let label = t(
            cx,
            workbench::ENVIRONMENTS_ACTIVE_ARIA,
            &[("name", shown.into())],
        );
        let hint = t(cx, workbench::ENVIRONMENTS_STATUS_ITEM_TOOLTIP, &[]);
        let view = cx.entity();
        let mut content = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .child(kira_ui::icon("server-environment").sized(IconSize::Xs));
        if !id.is_empty() {
            content = content.child(div().max_wide(Width::W40).truncate().child(text(name)));
        }
        action_button("status-environment")
            .name(label.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .data("value", id)
            .tooltip(tooltip_card(label).hint(hint))
            .content(content)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                let items = view.update(cx, |this, cx| this.menu(cx));
                open_named_menu(window, at, "api-environment-menu", items, cx);
            })
    }
}
