//! Settings > About: the product, its version and the repository link.

use gpui::{Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::error::error_text;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::field_legend;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;

use kira_wire::bridge::{APP_SERVICE_INFO, AppInfo};

use super::muted;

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
        let failed = state.as_ref().and_then(|s| s.error).map(error_text);
        let mut view = div().flex().flex_col().gap(px(lengths::S_3)).child(mark(
            "settings-about-product",
            field_legend(t(cx, common::PRODUCT_KIRA_SPACE_LABEL, &[])),
        ));
        if let Some(info) = info {
            let open = super::opens(
                info.repo_url.clone(),
                |this: &mut Self| &mut this.opening,
                cx,
            );
            view = view
                .child(muted(t(cx, common::VERSION_LABEL, &[])))
                .child(mark(
                    "settings-about-version",
                    div().child(text(info.app_version)),
                ))
                .child(muted(t(cx, space::SETTINGS_ABOUT_GITHUB_LABEL, &[])))
                .child(
                    div().flex().child(
                        action_button("settings-about-github")
                            .label(info.repo_url)
                            .icon("link-external")
                            .variant(ButtonVariant::Link)
                            .size(ButtonSize::KiraLg)
                            .on_press(open),
                    ),
                );
        } else if let Some(failed) = failed {
            view = view.child(muted(failed));
        } else {
            view = view.child(muted(t(cx, common::STATE_LOADING_LOADING, &[])));
        }
        if let Some(error) = self.opening.error() {
            view = view.child(muted(error.to_owned()));
        }
        mark("settings-about", view)
    }
}
