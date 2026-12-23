//! Settings > About: the product, its version and the repository link.

use gpui::{
    App, Context, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window, div,
    px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;

use kira_wire::bridge::{
    APP_SERVICE_INFO, AppInfo, LINK_SERVICE_OPEN_EXTERNAL, LinkOpenExternalArgs,
};

use super::muted;

pub(crate) struct AboutPane {
    info: Option<Query<AppInfo>>,
    opening: AsyncAction,
    _subscription: Option<Subscription>,
}

impl AboutPane {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let info = Key::new(APP_SERVICE_INFO, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let subscription = info.as_ref().map(|q| q.observe(cx));
        Self {
            info,
            opening: AsyncAction::default(),
            _subscription: subscription,
        }
    }

    fn open(&mut self, url: String, cx: &mut Context<Self>) {
        let call = client::call(
            LINK_SERVICE_OPEN_EXTERNAL,
            (LinkOpenExternalArgs { url },),
            cx,
        );
        self.opening.run(
            cx,
            |this| &mut this.opening,
            move |_| call.wait(),
            |(), _, _| {},
        );
    }
}

impl Render for AboutPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.info.as_ref().map(|q| q.state(cx));
        let info = state.as_ref().and_then(|s| s.data).cloned();
        let failed = state.as_ref().and_then(|s| s.error).map(error_text);
        let mut view = div().flex().flex_col().gap(px(lengths::S_3)).child(mark(
            "settings-about-product",
            div().child(text(t(cx, common::PRODUCT_KIRA_SPACE_LABEL, &[]))),
        ));
        if let Some(info) = info {
            let weak = cx.weak_entity();
            let url = info.repo_url.clone();
            let open = move |_: &mut Window, cx: &mut App| {
                let url = url.clone();
                weak.update(cx, |this, cx| this.open(url, cx)).ok();
            };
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
