//! The header's action buttons: the Files window of the reviewed branch.

use gpui::{
    Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::adewire::FilesWindowArgs;
use kira_wire::bridge::ADE_TASK_SERVICE_OPEN_FILES_WINDOW;

pub(crate) struct Actions {
    branch_id: String,
    opening: bool,
    error: SharedString,
}

impl Actions {
    pub(crate) fn new(branch_id: String) -> Self {
        Self {
            branch_id,
            opening: false,
            error: SharedString::default(),
        }
    }

    fn open_files(&mut self, cx: &mut Context<Self>) {
        self.opening = true;
        self.error = SharedString::default();
        let args = FilesWindowArgs {
            branch_id: self.branch_id.clone(),
            ..FilesWindowArgs::default()
        };
        let call = client::call(ADE_TASK_SERVICE_OPEN_FILES_WINDOW, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.opening = false;
                if let Err(error) = answer {
                    this.error = error.to_string().into();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for Actions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let press = cx.listener(|this, (): &(), _, cx| this.open_files(cx));
        let files = action_button("ade-review-open-files")
            .variant(ButtonVariant::Title)
            .icon("files")
            .label(t(cx, common::MODULE_FILES_LABEL, &[]))
            .tooltip(tooltip_card(t(
                cx,
                space::ADE_REVIEW_ACTIONS_FILES_TOOLTIP,
                &[],
            )))
            .pending(self.opening)
            .on_press(move |window, cx| press(&(), window, cx));
        let mut row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_2));
        if !self.error.is_empty() {
            row = row.child(mark(
                "ade-review-open-files-error",
                div()
                    .max_w(px(256.0))
                    .truncate()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::ERROR.hsla())
                    .child(text(self.error.clone())),
            ));
        }
        mark("ade-review-actions", row.child(files))
    }
}
