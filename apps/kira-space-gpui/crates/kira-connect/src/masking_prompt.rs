//! The routed masking prompt: columns await review. "Review masking" opens the connection's Privacy
//! tab; closing hides it, and the backend keeps it routed. Mod+Enter reviews.

use gpui::{
    AnyView, App, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window,
    div,
};
use kira_core::slices::RoutedPrompt;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::mark::{mark, text};
use kira_wire::bridge::{
    MASK_RULES_SERVICE_REVIEW_PENDING, MaskReviewPending, MaskReviewPendingArgs,
};

use crate::dialogs::Dialogs;
use crate::file_dialog::Section;
use crate::routed_prompt;

pub(crate) struct MaskingPrompt {
    prompt: RoutedPrompt,
    dialogs: Entity<Dialogs>,
    pending: Option<Query<MaskReviewPending>>,
    _watch: Option<Subscription>,
}

impl MaskingPrompt {
    pub(crate) fn routed(prompt: RoutedPrompt, window: &mut Window, cx: &mut App) -> AnyView {
        routed_prompt::in_window(window, cx, |dialogs, cx| {
            let args = MaskReviewPendingArgs {
                id: prompt.prompt.r#ref.clone(),
            };
            let pending = Key::new(MASK_RULES_SERVICE_REVIEW_PENDING, &(args,))
                .ok()
                .map(|key| Query::new(&key, Keep::Idle, cx));
            let watch = pending.as_ref().map(|q| q.observe(cx));
            Self {
                prompt,
                dialogs,
                pending,
                _watch: watch,
            }
        })
    }
}

impl Render for MaskingPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self
            .pending
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(0, |p| p.count);
        let body = mark(
            "masking-review-body",
            div().child(text(t(
                cx,
                studio::PROMPT_MASKING_REVIEW_BODY,
                &[("count", count.into())],
            ))),
        );
        routed_prompt::show(
            &self.prompt,
            &self.dialogs,
            routed_prompt::Words {
                testid: "masking-review",
                more_testid: "masking-review-more",
                open: t(cx, studio::PROMPT_MASKING_REVIEW_LABEL, &[]),
                section: Section::Privacy,
            },
            body.into_any_element(),
            None,
            cx,
        )
    }
}
