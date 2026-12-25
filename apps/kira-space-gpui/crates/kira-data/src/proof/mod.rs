//! The proof window: one closed proof, its steps as tabs, and whether it changed since.

mod page;
mod saved;
mod step;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::{Question, Run};
use kira_core::layout::LayoutStore;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::CallError;
use kira_query::error::error_text;
use kira_query::{client, hub};
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert, empty_state};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::{icon, mark, text};
use kira_wire::bridge::{
    PROOF_SERVICE_DELETE, PROOF_SERVICE_OPEN_FOLDER, PROOF_SERVICE_REVEAL_FOLDER,
    PROOF_SERVICE_SESSION, PROOF_SERVICE_WINDOW_TARGET, ProofSessionArgs, ProofWindowKeyArgs,
};
use kira_wire::channels::PROOF_CHANGED;
use kira_wire::proof::Detail;

use crate::view::say;
use saved::ViewStates;
use step::StepView;

pub(crate) fn window_content(win: &SliceWindow, cx: &mut App) -> AnyView {
    let (key, layout) = (win.key.clone(), win.stores.layout.clone());
    cx.new(|cx| ProofWindow::new(key, layout, cx)).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stale {
    Changed,
    Removed,
}

struct ProofWindow {
    /// `None` until the backend says which proof this window shows.
    target: Option<Option<String>>,
    session: Option<Result<Detail, String>>,
    /// The chosen step's number; `None` follows the first.
    chosen: Option<i64>,
    step: Option<(i64, i64, Entity<StepView>)>,
    /// The saved views of the shown revision.
    states: Option<(i64, Entity<ViewStates>)>,
    layout: Entity<LayoutStore>,
    stale: Option<Stale>,
    action: AsyncAction,
    _changed: Subscription,
}

impl ProofWindow {
    fn new(window_key: String, layout: Entity<LayoutStore>, cx: &mut Context<Self>) -> Self {
        let call = client::call(
            PROOF_SERVICE_WINDOW_TARGET,
            (ProofWindowKeyArgs { key: window_key },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let target = call.wait().await.ok().and_then(|t| t.session_id);
            this.update(cx, |this, cx| this.show(target, cx)).ok();
        })
        .detach();
        let me = cx.weak_entity();
        let changed = hub::subscribe(PROOF_CHANGED, cx, move |push, cx| {
            let Ok(event) = push.payload else {
                return;
            };
            me.update(cx, |this, cx| this.changed(&event.session_id, cx))
                .ok();
        });
        Self {
            target: None,
            session: None,
            chosen: None,
            step: None,
            states: None,
            layout,
            stale: None,
            action: AsyncAction::default(),
            _changed: changed,
        }
    }

    fn id(&self) -> Option<&str> {
        self.target.as_ref()?.as_deref()
    }

    fn show(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        self.target = Some(target);
        self.load(cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id() else {
            return;
        };
        let args = ProofSessionArgs {
            session_id: id.to_owned(),
        };
        let call = client::call(PROOF_SERVICE_SESSION, (args,), cx);
        cx.spawn(async move |this, cx| {
            let session = call.wait().await.map_err(|e| error_text(&e));
            this.update(cx, |this, cx| {
                this.session = Some(session);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn detail(&self) -> Option<&Detail> {
        self.session.as_ref()?.as_ref().ok()
    }

    /// Rereads the proof without showing it, to mark the window stale.
    fn changed(&mut self, session: &str, cx: &mut Context<Self>) {
        let Some(id) = self.id().map(str::to_owned) else {
            return;
        };
        if !session.is_empty() && session != id {
            return;
        }
        let args = ProofSessionArgs { session_id: id };
        let call = client::call(PROOF_SERVICE_SESSION, (args,), cx);
        cx.spawn(async move |this, cx| {
            let latest = call.wait().await;
            this.update(cx, |this, cx| {
                let shown = this.detail().map(|d| d.version.clone());
                this.stale = match latest {
                    Err(CallError::Remote(wire)) if wire.code == "E_NOT_FOUND" => {
                        Some(Stale::Removed)
                    }
                    Ok(latest) if shown.is_some_and(|v| v != latest.version) => {
                        Some(Stale::Changed)
                    }
                    Ok(_) => None,
                    Err(_) => return,
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.stale = None;
        self.step = None;
        self.states = None;
        self.load(cx);
        cx.notify();
    }

    fn open_folder(&mut self, reveal: bool, cx: &mut Context<Self>) {
        let Some(id) = self.id() else {
            return;
        };
        let method = if reveal {
            PROOF_SERVICE_REVEAL_FOLDER
        } else {
            PROOF_SERVICE_OPEN_FOLDER
        };
        let args = ProofSessionArgs {
            session_id: id.to_owned(),
        };
        let call = client::call(method, (args,), cx);
        self.action.run(
            cx,
            |this| &mut this.action,
            move |_| call.wait(),
            |(), _, _| {},
        );
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(name)) = (
            self.id().map(str::to_owned),
            self.detail().map(|d| d.name.clone()),
        ) else {
            return;
        };
        let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
            return;
        };
        let run: Run = Box::new(move |cx| {
            let args = ProofSessionArgs { session_id: id };
            let call = client::call(PROOF_SERVICE_DELETE, (args,), cx);
            cx.spawn(async move |_| call.wait().await.map_err(|e| e.to_string()))
        });
        let question = Question {
            run: Some(run),
            ..Question::delete(
                t(cx, studio::PROOF_DELETE_TITLE, &[]),
                t(cx, studio::PROOF_DELETE_BODY, &[("name", name.into())]),
                cx,
            )
        };
        overlays
            .confirm
            .update(cx, |dialog, cx| dialog.ask(question, |_, _| {}, cx));
    }

    fn header(&self, detail: Option<&Detail>, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .child(icon("checklist"))
            .child(text(say(studio::PROOF_KIND_LABEL, cx)));
        let Some(detail) = detail else {
            return mark("proof-header", row).into_any_element();
        };
        let date =
            kira_i18n::format::date_time(Clock::locale(cx), detail.closed_at, &Clock::zone(cx));
        let steps = t(
            cx,
            studio::PROOF_SESSION_STEPS_LABEL,
            &[("count", Arg::from(detail.current.steps.len() as i64))],
        );
        row = row
            .child(mark(
                "proof-title",
                div().min_w_0().child(text(detail.name.clone())),
            ))
            .child(mark("proof-steps", div().child(text(steps))))
            .children(date.map(|date| div().child(text(date))))
            .child(mark(
                "proof-path",
                div()
                    .min_w_0()
                    .child(text(format!("proofs/{}", detail.slug))),
            ))
            .child(div().flex_1());
        let button = |testid: &'static str, glyph: &'static str, tip| {
            action_button(testid)
                .icon(glyph)
                .variant(ButtonVariant::Toolbar)
                .tooltip(tooltip_card(say(tip, cx)))
        };
        let view = cx.entity().downgrade();
        let (open, reveal, delete) = (view.clone(), view.clone(), view);
        row = row
            .child(
                button(
                    "proof-folder-open",
                    "folder-opened",
                    studio::PROOF_FOLDER_OPEN_LABEL,
                )
                .on_press(move |_, cx| {
                    open.update(cx, |this, cx| this.open_folder(false, cx)).ok();
                }),
            )
            .child(
                button(
                    "proof-folder-reveal",
                    "folder",
                    studio::PROOF_FOLDER_REVEAL_LABEL,
                )
                .on_press(move |_, cx| {
                    reveal
                        .update(cx, |this, cx| this.open_folder(true, cx))
                        .ok();
                }),
            )
            .child(
                button("proof-delete", "trash", studio::PROOF_DELETE_TOOLTIP).on_press(
                    move |window, cx| {
                        delete
                            .update(cx, |this, cx| this.ask_delete(window, cx))
                            .ok();
                    },
                ),
            );
        mark("proof-header", row).into_any_element()
    }

    fn stale_strip(&self, stale: Stale, cx: &mut Context<Self>) -> AnyElement {
        let (state, message) = match stale {
            Stale::Changed => ("changed", studio::PROOF_STALE_CHANGED_STATUS),
            Stale::Removed => ("removed", studio::PROOF_STALE_REMOVED_STATUS),
        };
        let mut strip = alert(AlertVariant::Warn)
            .strip(true)
            .child(text(say(message, cx)));
        if stale == Stale::Changed {
            let view = cx.entity().downgrade();
            strip = strip.child(
                action_button("proof-stale-reload")
                    .label(say(common::ACTION_REFRESH_LABEL, cx))
                    .variant(ButtonVariant::DialogPrimary)
                    .on_press(move |_, cx| {
                        view.update(cx, Self::reload).ok();
                    }),
            );
        }
        mark("proof-stale", strip)
            .data("stale", state)
            .into_any_element()
    }

    fn centre(
        &mut self,
        detail: Option<&Detail>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex_1().min_h_0().flex().flex_col();
        if let Some(stale) = self.stale {
            column = column.child(self.stale_strip(stale, cx));
        }
        let Some(detail) = detail else {
            let empty = self.target.as_ref().is_some_and(Option::is_none);
            let error = self
                .session
                .as_ref()
                .and_then(|s| s.as_ref().err().cloned());
            let shown = match error {
                Some(error) => empty_state(say(common::STATE_LOAD_FAILED_TITLE, cx))
                    .icon("warning")
                    .description(error)
                    .fill(true)
                    .into_any_element(),
                None if empty => mark(
                    "proof-empty",
                    div().size_full().child(
                        empty_state(say(studio::PROOF_SESSION_EMPTY_EMPTY_HINT, cx))
                            .icon("checklist")
                            .fill(true),
                    ),
                )
                .into_any_element(),
                None => empty_state("").loading(true).fill(true).into_any_element(),
            };
            return mark("proof-centre", column.child(shown)).into_any_element();
        };
        if !detail.summary.is_empty() {
            let summary = div()
                .id("proof-summary-scroll")
                .max_h(px(240.0))
                .flex_none()
                .overflow_y_scroll()
                .px_3()
                .py_2()
                .child(text(detail.summary.clone()))
                .thumbs();
            column = column.child(mark("proof-summary", summary));
        }
        let steps = &detail.current.steps;
        let active = self
            .chosen
            .and_then(|n| steps.iter().find(|s| s.ordinal == n))
            .or_else(|| steps.first());
        let specs = steps
            .iter()
            .map(|s| {
                let label = format!("#{} {}", s.ordinal, s.description);
                TabSpec::new(s.ordinal.to_string(), label)
                    .testid("tab")
                    .icon(step::step_icon(&s.view))
            })
            .collect();
        let selected = active.map(|s| s.ordinal.to_string()).unwrap_or_default();
        let view = cx.entity().downgrade();
        let strip = tabs("proof-step-tabs", specs, selected).on_select(move |id, _, cx| {
            let chosen = id.parse().ok();
            view.update(cx, |this, cx| {
                this.chosen = chosen;
                cx.notify();
            })
            .ok();
        });
        column = column.child(mark("proof-tabs", div().flex_none().child(strip)));
        if let Some(active) = active {
            let (rev, ordinal) = (detail.current.rev, active.ordinal);
            if self
                .step
                .as_ref()
                .is_none_or(|(r, o, _)| (*r, *o) != (rev, ordinal))
            {
                let session = detail.id.clone();
                let states = match &self.states {
                    Some((of, states)) if *of == rev => states.clone(),
                    _ => ViewStates::load(&session, rev, cx),
                };
                self.states = Some((rev, states.clone()));
                let layout = self.layout.clone();
                let step =
                    cx.new(|cx| StepView::new(&session, rev, ordinal, states, layout, window, cx));
                self.step = Some((rev, ordinal, step));
            }
            if let Some((_, _, step)) = &self.step {
                let body = div().flex_1().min_h_0().child(step.clone());
                column = column.child(mark("proof-body", body));
            }
        }
        mark("proof-centre", column).into_any_element()
    }
}

impl Render for ProofWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let detail = self.detail().cloned();
        let header = self.header(detail.as_ref(), cx);
        let centre = self.centre(detail.as_ref(), window, cx);
        let column = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(centre);
        mark("proof-window", column)
    }
}
