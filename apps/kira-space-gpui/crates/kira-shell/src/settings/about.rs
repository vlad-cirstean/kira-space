//! Settings > About: the product, its version and the repository link.

use gpui::{App, Context, IntoElement, ParentElement as _, Render, Window, div};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::key::Prefix;
use kira_ui::column;
use kira_ui::controls::hint;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, KeyValueColumns, KeyValueDensity, action_button, key_value_list,
};
use kira_ui::forms::field_legend;
use kira_ui::mark::{mark, text};
use kira_ui::row;
use kira_ui::scale::Space;

use super::rows::field_set;
use kira_ui::{IconSize, icon};

use kira_wire::bridge::{APP_SERVICE_INFO, AppInfo};

pub(crate) struct AboutPane {
    info: super::Followed<AppInfo>,
    opening: AsyncAction,
}

impl AboutPane {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let info = super::Followed::new(APP_SERVICE_INFO, cx);
        Self {
            info,
            opening: AsyncAction::default(),
        }
    }
}

impl Render for AboutPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.info.as_ref().map(|q| q.state(cx));
        let info = state.as_ref().and_then(|s| s.data).cloned();
        let failed = state.as_ref().and_then(|s| s.error).cloned();
        let legend = mark(
            "settings-about-product",
            field_legend(t(cx, common::PRODUCT_KIRA_SPACE_LABEL, &[])),
        );
        let body = if let Some(info) = info {
            let open = super::opens(
                info.repo_url.clone(),
                |this: &mut Self| &mut this.opening,
                cx,
            );
            let link = row(Space::S0)
                .child(text(info.repo_url.clone()))
                .child(icon("link-external").sized(IconSize::Sm));
            let rows = key_value_list(
                KeyValueDensity::Default,
                KeyValueColumns::Auto,
                [] as [(String, String); 0],
            )
            .element(
                t(cx, common::VERSION_LABEL, &[]),
                mark(
                    "settings-about-version",
                    div().child(text(info.app_version)),
                ),
            )
            .element(
                t(cx, space::SETTINGS_ABOUT_GITHUB_LABEL, &[]),
                row(Space::S0).child(
                    action_button("settings-about-github")
                        .content(link)
                        .name(t(cx, space::SETTINGS_ABOUT_GITHUB_ARIA, &[]))
                        .variant(ButtonVariant::Link)
                        .size(ButtonSize::Inline)
                        .on_press(open),
                ),
            );
            column(Space::S0).child(rows)
        } else {
            let retry = |_: &mut Window, cx: &mut App| {
                client::invalidate(&Prefix::method(APP_SERVICE_INFO), cx);
            };
            let read = match &failed {
                Some(error) => query_failed(error, retry),
                None => QueryState::Loading,
            };
            column(Space::S0).child(query_state(QueryVariant::Inline, read, cx).element())
        };
        let mut view = column(Space::S3).child(field_set(legend, body));
        if let Some(error) = self.opening.error() {
            view = view.child(hint(error.to_owned()));
        }
        mark("settings-about", view)
    }
}
