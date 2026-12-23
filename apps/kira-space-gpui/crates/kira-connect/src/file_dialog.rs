//! One connection file. This is the create part: the written file and why it cannot be read.

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::Keep;
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::Connections;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::lengths;
use kira_wire::bridge::{CONNECTION_CONFIG_SERVICE_FILE, ConnectionFileArgs};
use kira_wire::connfiles::FileDetail;

use crate::dialogs::Dialogs;

pub(crate) struct FileDialog {
    dialogs: Entity<Dialogs>,
    file: String,
    query: Option<Query<FileDetail>>,
    top: bool,
    _subscription: Option<Subscription>,
}

impl FileDialog {
    pub(crate) fn new(dialogs: Entity<Dialogs>, file: String, cx: &mut Context<Self>) -> Self {
        let args = (ConnectionFileArgs { file: file.clone() },);
        let query = Key::new(CONNECTION_CONFIG_SERVICE_FILE, &args)
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let subscription = query.as_ref().map(|q| q.observe(cx));
        Self {
            dialogs,
            file,
            query,
            top: true,
            _subscription: subscription,
        }
    }

    pub(crate) fn set_top(&mut self, top: bool, cx: &mut Context<Self>) {
        if self.top != top {
            self.top = top;
            cx.notify();
        }
    }
}

impl Render for FileDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.query.as_ref().map(|q| q.state(cx));
        let detail = state.as_ref().and_then(|s| s.data);
        let id = detail.map(|d| d.id.clone()).unwrap_or_default();
        let problem = detail
            .and_then(|d| d.problem.as_ref())
            .map(|p| p.message.clone())
            .or_else(|| state.as_ref().and_then(|s| s.error).map(error_text));
        let body = detail.map(|d| {
            d.text
                .lines()
                .map(|line| div().child(text(line.to_owned())))
                .collect::<Vec<_>>()
        });
        let name = Connections::shared(cx).read(cx).record(&id).map_or_else(
            || self.file.trim_end_matches(".yaml").to_owned(),
            |r| r.name.clone(),
        );
        let title = t(cx, studio::CONNECTIONS_FILE_TITLE, &[("name", name.into())]);
        let close_label = t(cx, common::ACTION_CLOSE_LABEL, &[]);
        let dialogs = self.dialogs.clone();
        let close = move |_: &mut Window, cx: &mut App| {
            dialogs.update(cx, |d, cx| d.close_file(cx));
        };
        let footer_close = close.clone();
        let mut view = dialog("connection-file-dialog", title, close_label.clone())
            .size(DialogSize::Xxl)
            .fixed_height(true)
            .top(self.top)
            .on_close(close);
        if let Some(problem) = problem {
            view = view.body(mark(
                "connection-file-problem",
                alert(AlertVariant::Error).child(text(problem)),
            ));
        }
        if let Some(lines) = body {
            view = view.body(mark(
                "connection-file-text",
                div()
                    .id("connection-file-text")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .font_family("monospace")
                    .p(px(lengths::S_3))
                    .children(lines),
            ));
        }
        view.footer(div().flex_1()).footer(
            action_button("connection-file-close")
                .label(close_label)
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(footer_close),
        )
    }
}
