//! Parameters, the preview of what would run, and Start.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use kira_core::tabs::repo::TerminalLaunch;
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_core::view::dialog_host::DialogView;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::form_textarea;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge as b;
use kira_wire::scriptruns::{Preview, RunArgs, StartArgs, Started};
use kira_wire::scripts::CustomScript;

use super::ade::{Pick, ade_fields};
use super::data::Automations;
use super::dialogs::{Dialogs, RunRequest};
use super::flow::{TabKey, Win, focus_live, open_run, open_terminal};
use super::host::{Slot, close, lost};
use super::params::{Changed, ParamsForm};
use super::preview::{run_preview, var_chip};

const PREVIEW_DELAY: Duration = Duration::from_millis(250);

struct OneOff {
    state: Entity<TextareaState>,
    _subscription: Subscription,
}

pub(crate) struct RunDialog {
    win: Win,
    request: RunRequest,
    params: Entity<ParamsForm>,
    task_id: String,
    branch_id: String,
    /// This run's own prompt; the saved one while absent. Never saved.
    one_off: Option<OneOff>,
    preview: Option<Preview>,
    /// What `preview` was asked for; Start waits until it is what the form holds.
    previewed: Option<RunArgs>,
    preview_error: Option<String>,
    error: Option<String>,
    starting: bool,
    delay: Debounce<Self>,
    top: bool,
    _subscriptions: Vec<Subscription>,
}

impl DialogView for RunDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Slot for RunDialog {
    type Key = RunRequest;

    fn wanted(dialogs: &Dialogs) -> Option<RunRequest> {
        dialogs.run.clone()
    }

    fn clear(dialogs: &mut Dialogs) {
        dialogs.run = None;
    }

    fn build(request: RunRequest, win: &Win, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Automations::of(cx);
        let script = Automations::of(cx)
            .read(cx)
            .script(&request.script_id, cx)
            .cloned()
            .unwrap_or_default();
        let values = script
            .params
            .iter()
            .map(|p| {
                let value = request.prefill.get(&p.name).unwrap_or(&p.default).clone();
                (p.name.clone(), value)
            })
            .collect();
        let params = cx.new(|_| ParamsForm::new(script.params, script.saved_secrets, values));
        let subscriptions = vec![
            cx.observe(&store, |this, _, cx| {
                this.previewed = None;
                this.ask_preview(cx);
            }),
            cx.subscribe(&params, |this, _, _: &Changed, cx| this.changed(cx)),
        ];
        cx.defer_in(window, |this, _, cx| this.ask_preview(cx));
        Self {
            win: win.clone(),
            task_id: request.task_id.clone(),
            branch_id: request.branch_id.clone(),
            request,
            params,
            one_off: None,
            preview: None,
            previewed: None,
            preview_error: None,
            error: None,
            starting: false,
            delay: Debounce::new(PREVIEW_DELAY),
            top: true,
            _subscriptions: subscriptions,
        }
    }
}

impl RunDialog {
    fn script(&self, cx: &gpui::App) -> Option<CustomScript> {
        Automations::of_existing(cx)?
            .read(cx)
            .script(&self.request.script_id, cx)
            .cloned()
    }

    fn args(&self, cx: &gpui::App) -> RunArgs {
        RunArgs {
            script_id: self.request.script_id.clone(),
            params: self.params.read(cx).values().clone(),
            prompt: self
                .one_off
                .as_ref()
                .map(|p| p.state.read(cx).value().to_string()),
            task_id: self.task_id.clone(),
            branch_id: self.branch_id.clone(),
            list_tasks: false,
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.delay.call(cx, Self::ask_preview);
        cx.notify();
    }

    fn ask_preview(&mut self, cx: &mut Context<Self>) {
        let args = self.args(cx);
        if self.previewed.as_ref() == Some(&args) {
            return;
        }
        let call = client::call(b::SCRIPT_RUNS_SERVICE_PREVIEW, (args.clone(),), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                // An answer to an older form is dropped.
                if this.args(cx) != args {
                    return;
                }
                match result {
                    Ok(preview) => {
                        this.preview = Some(preview);
                        this.preview_error = None;
                    }
                    Err(error) => this.preview_error = Some(error_text(&error)),
                }
                this.previewed = Some(args);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn can_start(&self, cx: &gpui::App) -> bool {
        !self.starting
            && self.preview_error.is_none()
            && self.previewed.as_ref() == Some(&self.args(cx))
            && self
                .preview
                .as_ref()
                .is_some_and(|p| p.missing.is_empty() && p.blocker.is_empty())
    }

    fn key(&self) -> TabKey {
        TabKey {
            script_id: self.request.script_id.clone(),
            task_id: self.task_id.clone(),
            branch_id: self.branch_id.clone(),
        }
    }

    fn shown(&self, cx: &mut App) -> bool {
        Dialogs::of(&self.win.key, cx).read(cx).run.as_ref() == Some(&self.request)
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        // A call may answer after the dialog was closed and another one opened.
        if self.shown(cx) {
            close::<Self>(&Dialogs::of(&self.win.key, cx), cx);
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if !self.can_start(cx) {
            return;
        }
        if focus_live(&self.win, &self.key(), cx) {
            self.close(cx);
            return;
        }
        let args = self.args(cx);
        let hash = self
            .preview
            .as_ref()
            .map(|p| p.hash.clone())
            .unwrap_or_default();
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_START,
            (StartArgs {
                script_id: args.script_id,
                params: args.params,
                prompt: args.prompt,
                task_id: args.task_id,
                branch_id: args.branch_id,
                list_tasks: args.list_tasks,
                hash,
            },),
            cx,
        );
        self.starting = true;
        self.error = None;
        // Held until the answer: closing the dialog must not lose the started run.
        let held = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = call.wait().await;
            held.update(cx, |this, cx| {
                this.starting = false;
                match result {
                    Ok(started) => this.started(started, cx),
                    Err(error) if !this.shown(cx) => lost(error_text(&error), cx),
                    Err(error) => {
                        this.error = Some(error_text(&error));
                        // What would run may have moved; show it again before another try.
                        this.previewed = None;
                        this.ask_preview(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn started(&mut self, started: Started, cx: &mut Context<Self>) {
        let Some(script) = self.script(cx) else {
            self.close(cx);
            return;
        };
        let key = self.key();
        match started.terminal {
            Some(terminal) => {
                self.win.show_automations(cx);
                let launch = TerminalLaunch {
                    command: script.command,
                    label: script.name,
                    color: Some(script.color),
                    kind: Some("script".into()),
                    script_id: script.id,
                    launch_token: terminal.token,
                    task_id: key.task_id,
                    branch_id: key.branch_id,
                    ..TerminalLaunch::default()
                };
                open_terminal(&self.win, terminal.cwd, launch, cx);
            }
            None => open_run(&self.win, &key, &started.run_id, &script.name, cx),
        }
        self.close(cx);
    }

    fn picked(&mut self, pick: Pick, cx: &mut Context<Self>) {
        match pick {
            Pick::Task(id) => {
                if self.task_id != id {
                    self.branch_id.clear();
                }
                self.task_id = id;
            }
            Pick::Branch(id) => self.branch_id = id,
        }
        self.changed(cx);
    }

    fn edit_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self
            .preview
            .as_ref()
            .map(|p| p.body.clone())
            .unwrap_or_default();
        let state = cx.new(|cx| TextareaState::new(window, cx));
        state.update(cx, |s, cx| s.set_value(body, window, cx));
        let subscription = cx.subscribe(&state, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.changed(cx);
            }
        });
        self.one_off = Some(OneOff {
            state,
            _subscription: subscription,
        });
        self.changed(cx);
    }

    fn prompt(&mut self, preview: &Preview, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut block = div().flex().flex_col().gap(px(lengths::S_1)).child(text(t(
            cx,
            common::PROMPT_LABEL,
            &[],
        )));
        block = match &self.one_off {
            None => {
                let mut words = div().flex().flex_wrap();
                for part in &preview.prompt {
                    words = words.child(if part.var.is_empty() {
                        text(part.text.clone()).into_any_element()
                    } else {
                        var_chip(&part.var, &part.value)
                    });
                }
                let edit = cx.weak_entity();
                block.child(mark("run-prompt-text", words)).child(
                    action_button("run-prompt-edit")
                        .label(t(cx, msg::DIALOG_RUN_EDIT_PROMPT_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .on_press(move |window, cx| {
                            edit.update(cx, |this, cx| this.edit_prompt(window, cx))
                                .ok();
                        }),
                )
            }
            Some(one_off) => {
                let reset = cx.weak_entity();
                block
                    .child(form_textarea("run-prompt-input", &one_off.state))
                    .child(
                        action_button("run-prompt-reset")
                            .label(t(cx, common::ACTION_RESET_LABEL, &[]))
                            .variant(ButtonVariant::Dialog)
                            .size(ButtonSize::KiraLg)
                            .on_press(move |_, cx| {
                                reset
                                    .update(cx, |this, cx| {
                                        this.one_off = None;
                                        this.changed(cx);
                                    })
                                    .ok();
                            }),
                    )
                    .child(div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                        cx,
                        msg::DIALOG_RUN_NOT_SAVED_HINT,
                        &[],
                    ))))
            }
        };
        let suffix = div()
            .flex()
            .flex_col()
            .child(text(t(cx, common::RUN_ADDED_BY_KIRA_LABEL, &[])))
            .child(mark(
                "run-suffix",
                div().child(text(preview.suffix.clone())),
            ));
        vec![
            mark("run-prompt", block).into_any_element(),
            suffix.into_any_element(),
        ]
    }

    fn body(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(script) = self.script(cx) else {
            return vec![
                alert(AlertVariant::Error)
                    .child(text(t(cx, msg::SCRIPT_GONE_ERROR, &[])))
                    .into_any_element(),
            ];
        };
        let mut out = Vec::new();
        if !self.params.read(cx).is_empty() {
            out.push(self.params.clone().into_any_element());
        }
        let preview = self.preview.clone();
        if let Some(preview) = &preview {
            if script.kind == "smart" {
                out.extend(self.prompt(preview, cx));
            }
            out.extend(ade_fields(
                &preview.needs,
                preview.ade.as_ref(),
                &self.task_id,
                &self.branch_id,
                Self::picked,
                cx,
            ));
        }
        if let Some(error) = &self.preview_error {
            out.push(
                mark(
                    "run-preview-error",
                    alert(AlertVariant::Error).child(text(error.clone())),
                )
                .into_any_element(),
            );
        } else if let Some(preview) = &preview {
            let agent = Automations::of(cx).read(cx).agent_label(cx);
            out.push(run_preview(preview, agent, cx));
        }
        if let Some(preview) = &preview {
            let line = |id: &'static str, words: String| {
                mark(
                    id,
                    div().text_color(colours::ERROR.hsla()).child(text(words)),
                )
                .into_any_element()
            };
            if !preview.missing.is_empty() {
                let names = preview.missing.join(", ");
                out.push(line(
                    "run-missing",
                    t(cx, msg::RUN_FILL_IN_ERROR, &[("names", names.into())]),
                ));
            }
            if !preview.blocker.is_empty() {
                out.push(line("run-blocker", preview.blocker.clone()));
            }
        }
        if let Some(error) = &self.error {
            out.push(
                mark(
                    "run-error",
                    alert(AlertVariant::Error).child(text(error.clone())),
                )
                .into_any_element(),
            );
        }
        out
    }
}

impl Render for RunDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let script = self.script(cx);
        let title = match &script {
            Some(s) => t(
                cx,
                msg::DIALOG_RUN_TITLE,
                &[("name", s.name.clone().into())],
            ),
            None => t(cx, common::RUN_UNTITLED_TITLE, &[]),
        };
        let smart = script.is_some_and(|s| s.kind == "smart");
        let body = self.body(cx);
        let dirty = self.one_off.is_some() || self.params.read(cx).dirty();
        let (close, asked, run) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let mut surface = dialog("run-dialog", title, t(cx, common::ACTION_CLOSE_LABEL, &[]))
            .close_testid("run-close")
            .size(DialogSize::Lg)
            .dirty(dirty)
            .top(self.top)
            .on_close(move |_, cx| {
                close.update(cx, |this, cx| this.close(cx)).ok();
            })
            .on_discard(move |window, cx| {
                let view = asked.clone();
                ask_discard(window, cx, move |cx| {
                    view.update(cx, |this, cx| this.close(cx)).ok();
                });
            })
            .when(smart, |d| {
                d.body(div().child(text(t(cx, common::SMART_LABEL, &[]))))
            });
        for child in body {
            surface = surface.body(child);
        }
        surface.footer(
            action_button("run-start")
                .label(t(cx, common::ACTION_RUN_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(!self.can_start(cx))
                .pending(self.starting)
                .on_press(move |_, cx| {
                    run.update(cx, |this, cx| this.start(cx)).ok();
                }),
        )
    }
}
