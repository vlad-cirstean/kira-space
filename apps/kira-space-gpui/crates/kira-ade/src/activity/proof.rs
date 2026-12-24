//! A proof session in the task chain: its summary, then its steps, markdown drawn in place.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, WindowId,
    div,
};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::toasts::toast_error;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_markdown::{Fit, Flavour, Markdown};
use kira_query::client;
use kira_query::client::Keep;
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::key::Prefix;
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, focus_for, pressable};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::{colours, lengths};
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{TaskProof, TaskProofStep};
use kira_wire::bridge::{self, ProofOpenArgs, ProofSessionArgs, ProofStepArgs};
use kira_wire::proof::StepDetail;

use super::relative;
use crate::plan::{PlanView, watched};
use crate::text::keyed;

struct Step {
    query: Option<(Query<StepDetail>, Subscription)>,
    body: Entity<Markdown>,
}

/// The markdown steps of the expanded proofs, by proof, revision and ordinal.
#[derive(Default)]
pub(super) struct ProofSteps(HashMap<String, Step>);

fn step_key(proof: &TaskProof, step: &TaskProofStep) -> String {
    format!("{}:{}:{}", proof.proof_id, proof.rev, step.ordinal)
}

pub(super) fn expand_key(proof: &TaskProof) -> String {
    format!("proof:{}", proof.proof_id)
}

fn view_icon(view: &str) -> &'static str {
    match view {
        "table" => "table",
        "document" => "json",
        "keyvalue" => "symbol-key",
        "image" => "file-media",
        _ => "markdown",
    }
}

impl ProofSteps {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// Reads the text of every markdown step now on screen.
    pub(super) fn ensure(
        &mut self,
        open: &[TaskProof],
        window: &mut Window,
        cx: &mut Context<PlanView>,
    ) {
        for proof in open {
            for step in proof.steps.iter().filter(|s| s.view == "markdown") {
                let slot = self.0.entry(step_key(proof, step)).or_insert_with(|| {
                    let args = ProofStepArgs {
                        session_id: proof.proof_id.clone(),
                        rev: proof.rev,
                        ordinal: step.ordinal,
                    };
                    let query = watched!(bridge::PROOF_SERVICE_STEP, &(args,), cx);
                    let description = step.description.clone();
                    let body = cx
                        .new(|_| Markdown::new("proof", description, Flavour::Proof, Fit::Content));
                    Step { query, body }
                });
                let source = slot
                    .query
                    .as_ref()
                    .and_then(|q| q.0.state(cx).data)
                    .and_then(|d| d.data["text"].as_str().map(str::to_string));
                if let Some(source) = source {
                    slot.body
                        .update(cx, |body, cx| body.set_text(source, window, cx));
                }
            }
        }
    }

    fn body(&self, proof: &TaskProof, step: &TaskProofStep, cx: &App) -> AnyElement {
        let Some(slot) = self.0.get(&step_key(proof, step)) else {
            return div().into_any_element();
        };
        let state = slot.query.as_ref().map(|q| q.0.state(cx));
        let note = |words: String| {
            div()
                .p_2()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(words))
                .into_any_element()
        };
        match state {
            Some(state)
                if state
                    .data
                    .as_ref()
                    .is_some_and(|d| d.data["text"].is_string()) =>
            {
                slot.body.clone().into_any_element()
            }
            Some(state) if state.error.is_some() => note(
                state
                    .error
                    .as_ref()
                    .map(|e| error_text(e))
                    .unwrap_or_default(),
            ),
            Some(state) if state.data.is_some() => {
                note(t(cx, studio::PROOF_MARKDOWN_INVALID_TITLE, &[]))
            }
            _ => div().into_any_element(),
        }
    }
}

fn open_window(task_id: String, slug: String, window: WindowId, cx: &mut App) {
    let args = ProofOpenArgs { task_id, slug };
    let call = client::call(bridge::PROOF_SERVICE_OPEN_WINDOW, (args,), cx);
    cx.spawn(async move |cx| {
        if let Err(error) = call.await {
            cx.update(|cx| toast_error(window, error_text(&error), cx));
        }
    })
    .detach();
}

fn ask_delete(proof: &TaskProof, window: &Window, cx: &mut App) {
    let name = [("name", Arg::Text(proof.name.clone()))];
    let id = proof.proof_id.clone();
    let question = Question {
        title: t(cx, studio::PROOF_DELETE_TITLE, &[]),
        message: t(cx, studio::PROOF_DELETE_BODY, &name),
        confirm_label: t(cx, common::ACTION_DELETE_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    let window_id = window.window_handle().window_id();
    let answer = move |choice: Choice, cx: &mut App| {
        if choice != Choice::Confirm {
            return;
        }
        let args = ProofSessionArgs { session_id: id };
        let call = client::call(bridge::PROOF_SERVICE_DELETE, (args,), cx);
        cx.spawn(async move |cx| {
            let done = call.await;
            cx.update(|cx| match done {
                Ok(()) => {
                    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_TASK_PROOFS), cx)
                }
                Err(error) => toast_error(window_id, error_text(&error), cx),
            });
        })
        .detach();
    };
    if let Some(overlays) = OverlayRegistry::of(window_id, cx) {
        overlays
            .confirm
            .update(cx, |confirm, cx| confirm.ask(question, answer, cx));
    }
}

impl PlanView {
    pub(super) fn proof_entry(
        &self,
        proof: &TaskProof,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = expand_key(proof);
        let open = self.panel.activity.expanded.contains(&key);
        let readonly = self.archived_task(task_id, cx).is_some();
        let id = SharedString::from(format!("ade-proof-toggle-{}", proof.proof_id));
        let focus = focus_for(&id, window, cx);
        let words = if open {
            common::ACTION_COLLAPSE_LABEL
        } else {
            common::ACTION_EXPAND_LABEL
        };
        let view = cx.weak_entity();
        let flip = key.clone();
        let press: kira_ui::controls::Press = std::rc::Rc::new(move |_, cx| {
            view.update(cx, |this, cx| {
                let expanded = &mut this.panel.activity.expanded;
                if !expanded.remove(&flip) {
                    expanded.insert(flip.clone());
                }
                cx.notify();
            })
            .ok();
        });
        let chevron = if open {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let toggle = pressable(id, &focus, false, Some(press))
            .role(Role::Button)
            .aria_expanded(open)
            .aria_label(SharedString::from(t(cx, words, &[])))
            .flex_none()
            .cursor_pointer()
            .text_color(colours::FG_MUTED.hsla())
            .child(icon(chevron).size(13.));

        let slug = proof.slug.clone();
        let task = task_id.to_string();
        let open_proof = action_button(SharedString::from(format!(
            "ade-proof-open-{}",
            proof.proof_id
        )))
        .content(mark(
            "ade-proof-name",
            div().child(text(proof.name.clone())),
        ))
        .name(proof.name.clone())
        .tooltip(kira_ui::overlay::tooltip_card(keyed(
            "space.ade.proof.entry.open.tooltip",
            cx,
        )))
        .variant(ButtonVariant::Link)
        .size(ButtonSize::Inline)
        .on_press(move |window, cx| {
            let id = window.window_handle().window_id();
            open_window(task.clone(), slug.clone(), id, cx);
        });
        let mut head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(mark("ade-proof-toggle", toggle).focus(&focus))
            .child(icon("beaker").size(12.))
            .child(mark("ade-proof-open", div().min_w_0().child(open_proof)))
            .child(mark(
                "ade-proof-path",
                div()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(format!("proofs/{}", proof.slug))),
            ))
            .child(div().flex_1())
            .child(
                div()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(relative(proof.closed_at, cx))),
            )
            .children(self.origin_session(&key, task_id, &proof.session_id, cx));
        if !readonly {
            let label = keyed("studio.proof.delete.tooltip", cx);
            let gone = proof.clone();
            let remove = action_button(SharedString::from(format!(
                "ade-proof-remove-{}",
                proof.proof_id
            )))
            .icon("trash")
            .name(label.clone())
            .tooltip(kira_ui::overlay::tooltip_card(label))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |window, cx| ask_delete(&gone, window, cx));
            head = head.child(mark("ade-proof-remove", div().flex_none().child(remove)));
        }
        let mut card = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap_1()
            .px(gpui::px(10.))
            .py(gpui::px(lengths::S_4))
            .radius()
            .bg(colours::BG_INPUT.hsla())
            .child(head);
        if !proof.summary.is_empty() {
            let summary = mark(
                "ade-proof-summary",
                div().child(text(proof.summary.clone())),
            )
            .role(Role::Paragraph, proof.summary.clone());
            card = card.child(summary);
        }
        if open {
            let steps = proof.steps.iter().map(|step| {
                let row = if step.view == "markdown" {
                    let body = self.panel.activity.proof_steps.body(proof, step, cx);
                    mark(
                        "ade-proof-markdown",
                        div()
                            .rounded_sm()
                            .border_1()
                            .border_color(colours::BORDER.hsla())
                            .child(body),
                    )
                    .data("ordinal", step.ordinal.to_string())
                    .into_any_element()
                } else {
                    self.proof_step(proof, step, task_id, cx)
                };
                mark("ade-proof-step", div().child(row)).data("view", step.view.clone())
            });
            card = card.child(div().flex().flex_col().gap_1().children(steps));
        }
        mark("ade-proof-entry", card)
            .data("kind", "proof")
            .data("slug", proof.slug.clone())
            .into_any_element()
    }

    /// A step the proof window draws: what it is and where its data came from.
    fn proof_step(
        &self,
        proof: &TaskProof,
        step: &TaskProofStep,
        task_id: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = keyed("space.ade.proof.entry.open.tooltip", cx);
        let (task, slug) = (task_id.to_string(), proof.slug.clone());
        let open = action_button(SharedString::from(format!(
            "ade-proof-step-open-{}-{}",
            proof.proof_id, step.ordinal
        )))
        .icon("link-external")
        .name(label.clone())
        .tooltip(kira_ui::overlay::tooltip_card(label))
        .variant(ButtonVariant::Toolbar)
        .on_press(move |window, cx| {
            let id = window.window_handle().window_id();
            open_window(task.clone(), slug.clone(), id, cx);
        });
        div()
            .flex()
            .items_start()
            .gap_1p5()
            .child(icon(view_icon(&step.view)).size(13.))
            .child(
                div()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(format!("#{}", step.ordinal))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(text(step.description.clone())),
            )
            .children((!step.source.is_empty()).then(|| {
                div()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(step.source.clone()))
            }))
            .child(mark("ade-proof-step-open", div().flex_none().child(open)))
            .into_any_element()
    }
}
