//! git's askpass prompt. Closing hides it and the operation waits; Cancel fails it. The typed value
//! lives only in the field, taken as it is answered.

use kira_ui::controls::data_text;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::dialogs::confirm::Tone;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::dialog_host::{SubmitFooter, framed};
use kira_core::view::waiting::waiting_footer;
use kira_core::work::git_credential::{GitCredentials, Secret, answer};
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{form_input, secret_input, sync_placeholder};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::DialogSize;
use kira_wire::bridge::GitCredentialPrompt;

use super::chorded;
use kira_core::view::confirm::ask_discard;

pub(super) struct CredentialPrompt {
    request_id: String,
    credentials: Option<Entity<GitCredentials>>,
    input: Entity<InputState>,
    visible: bool,
    /// Prompts waiting behind this one; the host keeps it current.
    more: Rc<Cell<usize>>,
    top: Rc<Cell<bool>>,
    hide: Rc<dyn Fn(&mut App)>,
    _subscriptions: Vec<Subscription>,
}

impl CredentialPrompt {
    pub(super) fn new(
        request_id: String,
        more: Rc<Cell<usize>>,
        top: Rc<Cell<bool>>,
        hide: impl Fn(&mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let credentials = Shared::<GitCredentials>::try_get(cx);
        let input = cx.new(|cx| InputState::new(window, cx));
        let mut subscriptions = vec![cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })];
        subscriptions.extend(
            credentials
                .as_ref()
                .map(|c| cx.observe(c, |_, _, cx| cx.notify())),
        );
        Self {
            request_id,
            credentials,
            input,
            visible: false,
            more,
            top,
            hide: Rc::new(hide),
            _subscriptions: subscriptions,
        }
    }

    fn prompt(&self, cx: &App) -> Option<GitCredentialPrompt> {
        let prompts = self.credentials.as_ref()?.read(cx).prompts(cx);
        prompts
            .iter()
            .find(|p| p.request_id == self.request_id)
            .cloned()
    }

    /// `send` answers with the typed text; else the prompt is refused.
    fn answer(&mut self, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut secret = Secret::default();
        secret.set(self.input.read(cx).value().to_string());
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        answer(&self.request_id, send.then_some(&mut secret), cx);
        cx.notify();
    }
}

impl Render for CredentialPrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(prompt) = self.prompt(cx) else {
            return div();
        };
        let from = t(
            cx,
            common::DOT_PAIR_LABEL,
            &[
                ("first", prompt.source.into()),
                ("second", prompt.repo_label.into()),
            ],
        );
        let label = prompt.prompt.clone();
        let field = if prompt.masked {
            let unset = t(cx, common::UNSET_STATUS, &[]);
            sync_placeholder(&self.input, unset.into(), window, cx);
            let reveal = if self.visible {
                common::HIDE_VALUE_LABEL
            } else {
                common::SECRET_SHOW_LABEL
            };
            let me = cx.weak_entity();
            secret_input("git-credential-input", &self.input, t(cx, reveal, &[]))
                .label(label)
                .visible(self.visible)
                .on_toggle(move |_, cx| {
                    me.update(cx, |this, cx| {
                        this.visible = !this.visible;
                        cx.notify();
                    })
                    .ok();
                })
                .into_any_element()
        } else {
            form_input("git-credential-input", &self.input)
                .label(label)
                .into_any_element()
        };
        let focus = self.input.read(cx).presentation().focus_handle().clone();
        let hide = self.hide.clone();
        let discard = self.hide.clone();
        let cancel = cx.listener(|this, _: &(), window, cx| this.answer(false, window, cx));
        let mut view = framed(
            "git-credential-dialog",
            t(cx, space::GIT_CREDENTIAL_DIALOG_TITLE, &[]),
            cx,
        )
        .top(self.top.get())
        .size(DialogSize::Sm)
        .prompt(true)
        .initial_focus(&focus)
        .dirty(!self.input.read(cx).value().is_empty())
        .on_close(move |_, cx| hide(cx))
        .on_discard(move |window, cx| {
            let discard = discard.clone();
            ask_discard(window, cx, move |cx| discard(cx));
        })
        .description(mark("git-credential-repo", div().child(text(from))))
        .body(mark("git-credential-prompt", data_text(prompt.prompt)))
        .body(field);
        let more = self.more.get();
        if more > 0 {
            view = view.footer(waiting_footer("git-credential-more", more, cx));
        }
        view = view.footer(
            action_button("git-credential-cancel")
                .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                .shortcut(chord(ShortcutId::PromptDeny, cx))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(move |window, cx| cancel(&(), window, cx)),
        );
        let footer = SubmitFooter {
            testid: "git-credential-submit".into(),
            label: t(cx, common::CONTINUE_LABEL, &[]).into(),
            tone: Tone::Primary,
            ready: true,
            pending: false,
        };
        let view = footer.on(
            view,
            |this: &mut Self, window, cx| this.answer(true, window, cx),
            cx,
        );
        // The field takes its own Mod+Backspace, so the deny chord only works outside it.
        let answered = cx.listener(|this, approve: &bool, window, cx| {
            this.answer(*approve, window, cx);
        });
        chorded(div().absolute().inset_0(), move |approve, window, cx| {
            answered(&approve, window, cx);
        })
        .child(view)
    }
}
