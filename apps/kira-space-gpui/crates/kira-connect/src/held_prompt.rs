//! The routed notice of a connection the upgrade closed to agents, wholly or for queries. "Keep
//! off" drops it for good; closing only hides it.

use gpui::{
    AnyView, App, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window,
    div,
};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::slices::RoutedPrompt;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_studio::Connections;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, error_alert};
use kira_ui::mark::{mark, text};
use kira_wire::bridge::{CONNECTIONS_SERVICE_DISMISS_MCP_NOTICE, ConnectionsIdArgs};

use crate::dialogs::Dialogs;
use crate::file_dialog::Section;
use crate::routed_prompt;

pub(crate) struct HeldPrompt {
    prompt: RoutedPrompt,
    dialogs: Entity<Dialogs>,
    connections: Entity<Connections>,
    dismiss: AsyncAction,
    _watch: Subscription,
}

impl HeldPrompt {
    pub(crate) fn routed(prompt: RoutedPrompt, window: &mut Window, cx: &mut App) -> AnyView {
        let connections = Connections::shared(cx);
        routed_prompt::in_window(window, cx, |dialogs, cx| {
            let watch = cx.observe(&connections, |_, _, cx| cx.notify());
            Self {
                prompt,
                dialogs,
                connections,
                dismiss: AsyncAction::default(),
                _watch: watch,
            }
        })
    }

    fn keep_off(&mut self, cx: &mut Context<Self>) {
        let args = (ConnectionsIdArgs {
            id: self.prompt.prompt.r#ref.clone(),
        },);
        let hide = self.prompt.hide.clone();
        self.dismiss.run(
            cx,
            |this| &mut this.dismiss,
            |cx| {
                let call = client::call(CONNECTIONS_SERVICE_DISMISS_MCP_NOTICE, args, cx);
                held(cx, call.wait(), |_, _| {})
            },
            move |_, _, cx| hide(cx),
        );
    }
}

impl Render for HeldPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let queries = self
            .connections
            .read(cx)
            .record(&self.prompt.prompt.r#ref)
            .is_some_and(|r| !r.mcp_held && r.mcp_queries_held);
        let message = if queries {
            studio::PROMPT_MCP_QUERIES_HELD_BODY
        } else {
            studio::PROMPT_MCP_HELD_BODY
        };
        let body = column(Space::S3)
            .child(mark(
                "mcp-held-body",
                div().child(text(t(cx, message, &[]))),
            ))
            .children(error_alert(
                "mcp-held-error",
                self.dismiss.error().map(str::to_owned),
            ));
        let this = cx.entity().downgrade();
        let keep = action_button("mcp-held-keep-off")
            .label(t(cx, studio::PROMPT_MCP_HELD_KEEP_OFF_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .pending(self.dismiss.pending())
            .on_press(move |_, cx| {
                this.update(cx, |this, cx| this.keep_off(cx)).ok();
            });
        routed_prompt::show(
            &self.prompt,
            &self.dialogs,
            routed_prompt::Words {
                testid: "mcp-held",
                more_testid: "mcp-held-more",
                open: t(cx, studio::PROMPT_MCP_HELD_LABEL, &[]),
                section: Section::Mcp,
            },
            body.into_any_element(),
            Some(keep),
            cx,
        )
    }
}
