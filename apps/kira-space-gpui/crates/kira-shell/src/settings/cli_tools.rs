//! Settings > CLI tools: what the app sees of the code-host CLIs, and the commands that fix them.
//! The CLIs own their credentials.

use gpui::{
    AnyElement, App, ClipboardItem, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge,
};
use kira_ui::mark::{mark, text};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::lengths;
use kira_wire::bridge::{
    GIT_HOST_SERVICE_TOOLS, LINK_SERVICE_OPEN_EXTERNAL, LinkOpenExternalArgs, Tool, ToolsArgs,
};

use super::muted;

pub(crate) struct CliToolsPane {
    tools: Vec<Tool>,
    probe: AsyncAction,
    opening: AsyncAction,
}

fn step_label(purpose: &str) -> Option<Message> {
    Some(match purpose {
        "install" => common::CLI_TOOL_STEP_INSTALL_LABEL,
        "extension" => common::CLI_TOOL_STEP_EXTENSION_LABEL,
        "defaults" => common::CLI_TOOL_STEP_DEFAULTS_LABEL,
        "login" => common::CLI_TOOL_STEP_LOGIN_LABEL,
        "loginToken" => common::CLI_TOOL_STEP_LOGIN_TOKEN_LABEL,
        "check" => common::CLI_TOOL_STEP_CHECK_LABEL,
        _ => return None,
    })
}

impl CliToolsPane {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let mut pane = Self {
            tools: Vec::new(),
            probe: AsyncAction::default(),
            opening: AsyncAction::default(),
        };
        pane.load(false, cx);
        pane
    }

    fn load(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let call = client::call(GIT_HOST_SERVICE_TOOLS, (ToolsArgs { refresh },), cx);
        self.probe.run(
            cx,
            |this| &mut this.probe,
            move |_| call.wait(),
            |result, this, _| this.tools = result.tools,
        );
    }

    fn open_docs(&mut self, url: String, cx: &mut Context<Self>) {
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

    fn card(&self, tool: &Tool, cx: &mut Context<Self>) -> AnyElement {
        let provider = tool.provider.clone();
        let (variant, state) = match tool.status.kind.as_str() {
            "ok" => (BadgeVariant::Ok, space::SETTINGS_CLI_TOOLS_STATE_OK_STATUS),
            "unauthenticated" => (
                BadgeVariant::Warn,
                space::SETTINGS_CLI_TOOLS_STATE_UNAUTHENTICATED_STATUS,
            ),
            _ => (BadgeVariant::Error, common::CLI_TOOL_NOT_FOUND_STATUS),
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .border_t_1()
            .edge()
            .pt(px(lengths::S_3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_3))
                    .child(div().flex_1().child(text(tool.label.clone())))
                    .child(
                        badge(format!("cli-tool-status-{provider}"))
                            .variant(variant)
                            .label(t(cx, state, &[])),
                    ),
            )
            .child(muted(tool.cli.clone()));
        let s = &tool.status;
        let details: Vec<String> = [&s.version, &s.account, &s.site]
            .into_iter()
            .filter(|v| !v.is_empty())
            .cloned()
            .collect();
        if !details.is_empty() {
            card = card.child(mark(
                format!("cli-tool-details-{provider}"),
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(lengths::S_4))
                    .children(details.into_iter().map(muted)),
            ));
        }
        if s.kind != "ok" && !s.reason.is_empty() {
            let tone = if variant == BadgeVariant::Error {
                AlertVariant::Warn
            } else {
                AlertVariant::Info
            };
            card = card.child(mark(
                format!("cli-tool-reason-{provider}"),
                alert(tone).child(text(s.reason.clone())),
            ));
        }
        let mut steps = div().flex().flex_col().gap(px(lengths::S_2));
        for step in &tool.setup.steps {
            let label =
                step_label(&step.purpose).map_or_else(|| step.purpose.clone(), |m| t(cx, m, &[]));
            let command = step.command.clone();
            steps = steps.child(
                div().flex().flex_col().child(muted(label)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_2))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family("monospace")
                                .child(text(step.command.clone())),
                        )
                        .child(
                            action_button(format!("cli-tool-copy-{provider}-{}", step.purpose))
                                .label(t(cx, common::COPY_COMMAND_LABEL, &[]))
                                .icon("copy")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::KiraIcon)
                                .on_press(move |_, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        command.clone(),
                                    ));
                                }),
                        ),
                ),
            );
        }
        let weak = cx.weak_entity();
        let url = tool.setup.docs_url.clone();
        card = card
            .child(mark(format!("cli-tool-steps-{provider}"), steps))
            .child(
                div().flex().child(
                    action_button(format!("cli-tool-docs-{provider}"))
                        .label(t(cx, common::CLI_TOOL_DOCS_LABEL, &[]))
                        .variant(ButtonVariant::Link)
                        .size(ButtonSize::KiraLg)
                        .on_press(move |_: &mut Window, cx: &mut App| {
                            let url = url.clone();
                            weak.update(cx, |this, cx| this.open_docs(url, cx)).ok();
                        }),
                ),
            );
        mark(format!("cli-tool-{provider}"), card).into_any_element()
    }
}

impl Render for CliToolsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut view = div().flex().flex_col().gap(px(lengths::S_4)).child(muted(t(
            cx,
            space::SETTINGS_CLI_TOOLS_DESCRIPTION,
            &[],
        )));
        if let Some(error) = self.probe.error().or_else(|| self.opening.error()) {
            view = view.child(mark(
                "cli-tools-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        for tool in &self.tools.clone() {
            view = view.child(self.card(tool, cx));
        }
        let weak = cx.weak_entity();
        view.child(
            div().flex().child(
                action_button("cli-tools-refresh")
                    .label(t(cx, space::SETTINGS_CLI_TOOLS_REFRESH_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(self.probe.pending())
                    .on_press(move |_, cx| {
                        weak.update(cx, |this, cx| this.load(true, cx)).ok();
                    }),
            ),
        )
    }
}
