//! The routed masking prompt: columns await review. "Review masking" opens the connection's Privacy
//! tab; closing hides it, and the backend keeps it routed. Mod+Enter reviews.

use gpui::{
    AnyView, App, AppContext as _, Context, Empty, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::slices::RoutedPrompt;
use kira_core::text::t;
use kira_core::view::chord::chorded;
use kira_core::windows::Windows;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::Connections;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_wire::bridge::{
    MASK_RULES_SERVICE_REVIEW_PENDING, MaskReviewPending, MaskReviewPendingArgs,
};

use crate::dialogs::Dialogs;
use crate::file_dialog::Section;

pub(crate) struct MaskingPrompt {
    prompt: RoutedPrompt,
    dialogs: Entity<Dialogs>,
    pending: Option<Query<MaskReviewPending>>,
    _watch: Option<Subscription>,
}

/// Opens the Privacy tab of the connection's file and hides the prompt.
fn review(id: &str, dialogs: &Entity<Dialogs>, hide: &dyn Fn(&mut App), cx: &mut App) {
    let connections = Connections::shared(cx);
    if let Some(file) = connections.read(cx).record(id).map(|r| r.file.clone()) {
        dialogs.update(cx, |d, cx| d.open_file_on(&file, Section::Privacy, cx));
    }
    hide(cx);
}

impl MaskingPrompt {
    pub(crate) fn routed(prompt: RoutedPrompt, window: &mut Window, cx: &mut App) -> AnyView {
        let Some(key) = Windows::key_of(window.window_handle().window_id(), cx) else {
            return cx.new(|_| Empty).into();
        };
        let dialogs = Dialogs::of(&key, cx);
        cx.new(|cx| {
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
        .into()
    }
}

impl Render for MaskingPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self
            .pending
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(0, |p| p.count);
        let more = self.prompt.more.get();
        let id = self.prompt.prompt.r#ref.clone();
        let hide = self.prompt.hide.clone();
        let close = hide.clone();
        let dialogs = self.dialogs.clone();
        let (press_id, press_dialogs, press_hide) = (id.clone(), dialogs.clone(), hide.clone());
        let mut view = dialog(
            "masking-review-dialog",
            self.prompt.prompt.title.clone(),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("masking-review-close")
        .top(self.prompt.top.get())
        .size(DialogSize::Sm)
        .prompt(true)
        .on_close(move |_, cx| close(cx))
        .description(mark(
            "masking-review-body",
            div().child(text(t(
                cx,
                studio::PROMPT_MASKING_REVIEW_BODY,
                &[("count", count.into())],
            ))),
        ));
        if more > 0 {
            view = view.footer(mark(
                "masking-review-more",
                div().flex_1().min_w_0().truncate().child(text(t(
                    cx,
                    common::MORE_WAITING_STATUS,
                    &[("count", more.into())],
                ))),
            ));
        }
        let view = view.footer(
            action_button("masking-review-open")
                .label(t(cx, studio::PROMPT_MASKING_REVIEW_LABEL, &[]))
                .shortcut(chord(ShortcutId::FormSubmit, cx))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .on_press(move |_, cx| review(&press_id, &press_dialogs, &*press_hide, cx)),
        );
        chorded(div().absolute().inset_0(), move |approve, _, cx| {
            if approve {
                review(&id, &dialogs, &*hide, cx);
            }
        })
        .child(view)
    }
}
