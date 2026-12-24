//! The dialogs that ask for a ref name: new branch, new tag, rename and branch from a stash.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_core::text::t;
use kira_core::view::dialog_host::DialogView;
use kira_git_state::ref_name::validate_ref_name;
use kira_git_state::session::GitSession;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::{field, form_checkbox, form_input, form_textarea};
use kira_ui::mark::text;
use kira_ui::overlay::dialog::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitpreflight::StashBranchPreflight;

use crate::ref_menu::Ask;
use crate::repo_settings::Closed;

const SHORT_SHA: usize = 7;

pub(crate) struct NameDialog {
    top: bool,
    session: Entity<GitSession>,
    ask: Ask,
    name: Entity<InputState>,
    message: Entity<TextareaState>,
    /// The name was edited, so an empty one is worth reporting.
    touched: bool,
    checkout: bool,
    annotated: bool,
    force: bool,
    preflight: Option<StashBranchPreflight>,
    preview: u64,
    _typed: [Subscription; 2],
}

impl EventEmitter<Closed> for NameDialog {}

/// What stands between the form and submitting it.
#[derive(Default)]
struct Verdict {
    ready: bool,
    error: Option<String>,
    existing_tag: Option<bool>,
}

impl NameDialog {
    pub(crate) fn new(
        session: Entity<GitSession>,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = match &ask {
            Ask::Rename(current) => current.clone(),
            _ => String::new(),
        };
        let name = cx.new(|cx| InputState::new(window, cx).default_value(current));
        let message = cx.new(|cx| TextareaState::new(window, cx));
        let typed = [
            cx.subscribe(&name, |this: &mut Self, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.touched = true;
                    this.preview_stash(cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&message, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            top: true,
            session,
            ask,
            name,
            message,
            touched: false,
            checkout: true,
            annotated: false,
            force: false,
            preflight: None,
            preview: 0,
            _typed: typed,
        }
    }

    fn preview_stash(&mut self, cx: &mut Context<Self>) {
        let Ask::StashBranch(entry) = &self.ask else {
            return;
        };
        self.preview += 1;
        self.preflight = None;
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let entry = entry.clone();
        let ops = self.session.read(cx).ops.clone();
        let Some(task) = ops.update(cx, |ops, cx| ops.preview_stash_branch(&entry, name, cx))
        else {
            return;
        };
        let asked = self.preview;
        cx.spawn(async move |this, cx| {
            let answer = task.await.ok();
            this.update(cx, |this, cx| {
                // A slow answer to an older name says nothing about this one.
                if this.preview == asked {
                    this.preflight = answer;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn verdict(&self, cx: &Context<Self>) -> Verdict {
        let raw = self.name.read(cx).value().to_string();
        let name = match &self.ask {
            Ask::StashBranch(_) => raw.trim(),
            _ => raw.as_str(),
        };
        let invalid = validate_ref_name(name)
            .err()
            .map(|e| t(cx, e.message(), &[]));
        let mut verdict = Verdict {
            ready: invalid.is_none(),
            ..Verdict::default()
        };
        match &self.ask {
            Ask::NewTag(_) => {
                verdict.error = invalid.filter(|_| self.touched);
                let refs = self.session.read(cx).refs.read(cx);
                let existing = refs.listed().tags.iter().find(|tag| tag.short_name == name);
                verdict.existing_tag = existing.map(|tag| tag.annotation.is_some());
                let annotation = self.annotated && !self.message.read(cx).value().trim().is_empty();
                verdict.ready &= (verdict.existing_tag.is_none() || self.force)
                    && (!self.annotated || annotation)
                    && (verdict.existing_tag != Some(true) || annotation);
            }
            ask => {
                verdict.error = invalid.filter(|_| !name.is_empty());
                if let Ask::Rename(current) = ask {
                    verdict.ready &= name != current;
                }
                if matches!(ask, Ask::StashBranch(_)) {
                    let preflight = self.preflight.as_ref();
                    verdict.error = verdict
                        .error
                        .or_else(|| preflight.and_then(|p| p.name.error.clone()));
                    verdict.ready &= preflight.is_some_and(|p| p.verdict != "invalidName");
                }
            }
        }
        verdict
    }

    /// An operation that fails keeps the dialog, and what was typed.
    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.verdict(cx).ready {
            return;
        }
        let name = self.name.read(cx).value().to_string();
        let message = self
            .annotated
            .then(|| self.message.read(cx).value().to_string());
        let ops = self.session.read(cx).ops.clone();
        let ask = self.ask.clone();
        let (checkout, force) = (self.checkout, self.force);
        let done = ops.update(cx, |ops, cx| match ask {
            Ask::NewBranch(start) => ops.branch_create(name, start, checkout, None, cx),
            Ask::NewTag(target) => ops.tag_create(name, target, message, force, cx),
            Ask::Rename(current) => ops.branch_rename(current, name, cx),
            Ask::StashBranch(entry) => ops.run_stash_branch(entry, name.trim().to_owned(), cx),
        });
        cx.spawn(async move |this, cx| {
            if done.recv().await.is_ok_and(|result| result.ok) {
                this.update(cx, |_, cx| cx.emit(Closed)).ok();
            }
        })
        .detach();
    }

    fn toggle(
        &self,
        id: &'static str,
        label: String,
        checked: bool,
        set: fn(&mut Self, bool),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        form_checkbox(id, label)
            .checked(checked)
            .on_change(move |checked, _, cx| {
                this.update(cx, |this, cx| {
                    set(this, checked);
                    cx.notify();
                })
                .ok();
            })
    }
}

impl DialogView for NameDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Render for NameDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let verdict = self.verdict(cx);
        let short = |sha: &str| sha.chars().take(SHORT_SHA).collect::<String>();
        let one = |cx: &Context<Self>, message, key: &'static str, value: &str| {
            t(cx, message, &[(key, Arg::from(value))])
        };
        let (title, description, label) = match &self.ask {
            Ask::NewBranch(start) => (
                git::DIALOG_BRANCH_TITLE,
                one(
                    cx,
                    git::DIALOG_BRANCH_START_POINT_DESCRIPTION,
                    "sha",
                    &short(start),
                ),
                common::FIELD_NAME_LABEL,
            ),
            Ask::NewTag(target) => (
                git::DIALOG_TAG_TITLE,
                one(
                    cx,
                    git::DIALOG_TAG_TARGET_DESCRIPTION,
                    "sha",
                    &short(target),
                ),
                common::FIELD_NAME_LABEL,
            ),
            Ask::Rename(current) => (
                git::DIALOG_RENAME_TITLE,
                one(cx, git::DIALOG_RENAME_DESCRIPTION, "name", current),
                git::DIALOG_RENAME_NAME_LABEL,
            ),
            Ask::StashBranch(entry) => {
                let stash = format!("stash@{{{}}}", entry.index);
                let params = [
                    ("message", Arg::from(entry.message.as_str())),
                    ("stash", Arg::from(stash.as_str())),
                ];
                (
                    git::DIALOG_STASH_BRANCH_TITLE,
                    t(cx, git::DIALOG_STASH_FROM_LABEL, &params),
                    git::COMMON_BRANCH_NAME_LABEL,
                )
            }
        };
        let label = t(cx, label, &[]);
        let mut name =
            field(label.clone()).child(form_input("ref-name-input", &self.name).label(label));
        if let Some(error) = verdict.error {
            name = name.error(error);
        }
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(description)),
            )
            .child(name);
        let warn = |message: String| alert(AlertVariant::Warn).child(text(message));
        match &self.ask {
            Ask::NewBranch(_) => {
                let label = t(cx, git::DIALOG_BRANCH_CHECKOUT_LABEL, &[]);
                body = body.child(self.toggle(
                    "branch-checkout",
                    label,
                    self.checkout,
                    |this, on| this.checkout = on,
                    cx,
                ));
            }
            Ask::NewTag(_) => {
                if let Some(annotated) = verdict.existing_tag {
                    if !self.force {
                        let hint = if annotated {
                            git::DIALOG_TAG_EXISTS_ANNOTATED_HINT
                        } else {
                            git::DIALOG_TAG_EXISTS_HINT
                        };
                        let value = self.name.read(cx).value();
                        body = body.child(warn(one(cx, hint, "name", &value)));
                    } else if annotated {
                        body = body.child(warn(t(cx, git::DIALOG_TAG_DOWNGRADE_HINT, &[])));
                    }
                    let label = t(cx, git::DIALOG_TAG_REPLACE_LABEL, &[]);
                    body = body.child(self.toggle(
                        "tag-replace",
                        label,
                        self.force,
                        |this, on| this.force = on,
                        cx,
                    ));
                }
                let label = t(cx, git::TAG_ANNOTATED_STATUS, &[]);
                body = body.child(self.toggle(
                    "tag-annotated",
                    label,
                    self.annotated,
                    |this, on| this.annotated = on,
                    cx,
                ));
                if self.annotated {
                    let label = t(cx, common::MESSAGE_LABEL, &[]);
                    body = body.child(
                        field(label.clone())
                            .child(form_textarea("tag-message", &self.message).label(label)),
                    );
                }
            }
            Ask::StashBranch(_) => {
                if self
                    .preflight
                    .as_ref()
                    .is_some_and(|p| p.verdict == "blocked")
                {
                    body = body.child(warn(t(cx, git::DIALOG_STASH_BLOCKED_HINT, &[])));
                }
            }
            Ask::Rename(_) => {}
        }
        let value = self.name.read(cx).value();
        let dirty = match &self.ask {
            Ask::Rename(current) => value != current.as_str(),
            _ => !value.is_empty() || !self.message.read(cx).value().is_empty(),
        };
        let size = match &self.ask {
            Ask::Rename(_) => DialogSize::Sm,
            _ => DialogSize::Md,
        };
        let confirm = match &self.ask {
            Ask::Rename(_) => common::ACTION_RENAME_LABEL,
            _ => common::ACTION_CREATE_LABEL,
        };
        let closed = cx.entity().downgrade();
        let submit = cx.entity().downgrade();
        let discard = cx.entity().downgrade();
        dialog(
            "name-dialog",
            t(cx, title, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .top(self.top)
        .size(size)
        .dirty(dirty)
        .on_discard(crate::dialogs::ask_then(move |cx| {
            discard.update(cx, |_, cx| cx.emit(Closed)).ok();
        }))
        .on_close(move |_, cx| {
            closed.update(cx, |_, cx| cx.emit(Closed)).ok();
        })
        .body(body)
        .footer(
            action_button("ref-name-confirm")
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .label(t(cx, confirm, &[]))
                .disabled(!verdict.ready)
                .on_press(move |_, cx| {
                    submit.update(cx, |this, cx| this.submit(cx)).ok();
                }),
        )
    }
}
