//! Parameters, the preview of what would run, and Start.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_core::clock::Clock;
use kira_core::scripts::CustomScripts;
use kira_core::stores::Shared;
use kira_core::tabs::repo::TerminalLaunch;
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::{
    ToggleItem, form_checkbox, form_input, form_textarea, secret_input, toggle_group,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge as b;
use kira_wire::scriptruns::{Preview, RunArgs, StartArgs, Started};
use kira_wire::scripts::{CustomScript, Param};

use super::data::Automations;
use super::dialogs::{Dialogs, RunRequest};
use super::flow::{TabKey, Win, focus_live, open_run, open_terminal};
use super::host::{DialogView, Host};

const PREVIEW_DELAY: Duration = Duration::from_millis(250);

struct Field {
    state: Entity<InputState>,
    visible: bool,
    _subscription: Subscription,
}

struct OneOff {
    state: Entity<TextareaState>,
    _subscription: Subscription,
}

pub(crate) struct RunDialog {
    win: Win,
    request: RunRequest,
    host: WeakEntity<Host<RunDialog>>,
    values: BTreeMap<String, Vec<String>>,
    initial: BTreeMap<String, Vec<String>>,
    task_id: String,
    branch_id: String,
    /// This run's own prompt; the saved one while absent. Never saved.
    one_off: Option<OneOff>,
    fields: HashMap<String, Field>,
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
    type Key = RunRequest;

    fn wanted(dialogs: &Dialogs) -> Option<RunRequest> {
        dialogs.run.clone()
    }

    fn clear(dialogs: &mut Dialogs) {
        dialogs.run = None;
    }

    fn build(
        request: RunRequest,
        win: &Win,
        host: WeakEntity<Host<Self>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = Automations::of(cx);
        let subscriptions = vec![cx.observe(&store, |this, _, cx| {
            this.previewed = None;
            this.ask_preview(cx);
        })];
        let values: BTreeMap<String, Vec<String>> = Shared::<CustomScripts>::try_get(cx)
            .and_then(|s| {
                s.read(cx)
                    .scripts()
                    .iter()
                    .find(|s| s.id == request.script_id)
                    .map(|s| s.params.clone())
            })
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let value = request.prefill.get(&p.name).cloned().unwrap_or(p.default);
                (p.name, value)
            })
            .collect();
        cx.defer_in(window, |this, _, cx| this.ask_preview(cx));
        Self {
            win: win.clone(),
            task_id: request.task_id.clone(),
            branch_id: request.branch_id.clone(),
            request,
            host,
            initial: values.clone(),
            values,
            one_off: None,
            fields: HashMap::new(),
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

    fn set_top(&mut self, top: bool) {
        self.top = top;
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
            params: self.values.clone(),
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

    fn close(&mut self, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.close(cx)).ok();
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
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                this.starting = false;
                match result {
                    Ok(started) => this.started(started, cx),
                    Err(error) => {
                        this.error = Some(error_text(&error));
                        // What would run may have moved; show it again before another try.
                        this.previewed = None;
                        this.ask_preview(cx);
                    }
                }
                cx.notify();
            })
            .ok();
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

    fn set_value(&mut self, name: &str, value: Vec<String>, cx: &mut Context<Self>) {
        self.values.insert(name.to_owned(), value);
        self.changed(cx);
    }

    fn input(&mut self, p: &Param, window: &mut Window, cx: &mut Context<Self>) -> &Field {
        if !self.fields.contains_key(&p.name) {
            let was = self.values.get(&p.name).and_then(|v| v.first().cloned());
            let state = cx.new(|cx| InputState::new(window, cx));
            if let Some(was) = was {
                state.update(cx, |s, cx| s.set_value(was, window, cx));
            }
            let name = p.name.clone();
            let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    let value = if value.is_empty() {
                        Vec::new()
                    } else {
                        vec![value]
                    };
                    this.set_value(&name, value, cx);
                }
            });
            self.fields.insert(
                p.name.clone(),
                Field {
                    state,
                    visible: false,
                    _subscription: subscription,
                },
            );
        }
        &self.fields[&p.name]
    }

    fn param(
        &mut self,
        p: &Param,
        saved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = p.name.clone();
        let current = self.values.get(&name).cloned().unwrap_or_default();
        let input_id = format!("run-param-input-{name}");
        let control = match p.r#type.as_str() {
            "text" if p.secret => {
                let field = self.input(p, window, cx);
                let (state, visible) = (field.state.clone(), field.visible);
                let toggle = cx.weak_entity();
                let key = name.clone();
                let mut input =
                    secret_input(input_id, &state, t(cx, common::ACTION_SHOW_LABEL, &[]))
                        .visible(visible)
                        .on_toggle(move |_, cx| {
                            toggle
                                .update(cx, |this, cx| {
                                    if let Some(field) = this.fields.get_mut(&key) {
                                        field.visible = !field.visible;
                                    }
                                    cx.notify();
                                })
                                .ok();
                        });
                if saved {
                    input = input.label(t(cx, msg::RUN_SECRET_SAVED_PLACEHOLDER, &[]));
                }
                input.into_any_element()
            }
            "text" => {
                let state = self.input(p, window, cx).state.clone();
                form_input(input_id, &state).into_any_element()
            }
            "select" => {
                let none = t(cx, common::STATE_NONE_OPTION, &[]);
                let options = (!p.required)
                    .then(String::new)
                    .into_iter()
                    .chain(p.options.iter().cloned());
                let items = options
                    .map(|o| ToggleItem {
                        label: if o.is_empty() {
                            none.clone().into()
                        } else {
                            o.clone().into()
                        },
                        value: o.into(),
                        icon: None,
                    })
                    .collect();
                let selected = current.first().cloned().unwrap_or_default();
                let pick = cx.weak_entity();
                let key = name.clone();
                let group = toggle_group(
                    format!("run-param-option-{name}"),
                    items,
                    vec![selected.into()],
                )
                .on_change(move |chosen: Vec<SharedString>, _, cx| {
                    let value = chosen
                        .first()
                        .filter(|v| !v.is_empty())
                        .map(ToString::to_string);
                    pick.update(cx, |this, cx| {
                        this.set_value(&key, value.into_iter().collect(), cx);
                    })
                    .ok();
                });
                mark(input_id, div().child(group)).into_any_element()
            }
            _ => {
                let mut column = div().flex().flex_col().gap(px(lengths::S_1));
                for option in &p.options {
                    let on = current.contains(option);
                    let pick = cx.weak_entity();
                    let (key, value, options) = (name.clone(), option.clone(), p.options.clone());
                    column = column.child(
                        form_checkbox(format!("run-param-option-{name}-{option}"), option.clone())
                            .checked(on)
                            .on_change(move |checked, _, cx| {
                                pick.update(cx, |this, cx| {
                                    let now = this.values.get(&key).cloned().unwrap_or_default();
                                    let next = options
                                        .iter()
                                        .filter(|o| {
                                            if **o == value {
                                                checked
                                            } else {
                                                now.contains(o)
                                            }
                                        })
                                        .cloned()
                                        .collect();
                                    this.set_value(&key, next, cx);
                                })
                                .ok();
                            }),
                    );
                }
                mark(input_id, column).into_any_element()
            }
        };
        let label = if p.required && !saved {
            format!("{name} *")
        } else {
            name.clone()
        };
        mark(
            format!("run-param-{name}"),
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(text(label))
                .child(control),
        )
        .into_any_element()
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
                let words: String = preview
                    .prompt
                    .iter()
                    .map(|p| {
                        if p.var.is_empty() {
                            p.text.as_str()
                        } else {
                            p.value.as_str()
                        }
                    })
                    .collect();
                let edit = cx.weak_entity();
                block
                    .child(mark("run-prompt-text", div().child(text(words))))
                    .child(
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

    /// The task and branch a script with task variables runs for.
    fn context(&self, preview: &Preview, cx: &mut Context<Self>) -> Option<AnyElement> {
        let needs = &preview.needs;
        if needs.tasks.is_empty() && needs.branches.is_empty() && preview.ade.is_none() {
            return None;
        }
        let mut block = div().flex().flex_col().gap(px(lengths::S_2));
        if !needs.tasks.is_empty() {
            let mut row = div().flex().flex_wrap().gap(px(lengths::S_1)).child(text(t(
                cx,
                common::TASK_LABEL,
                &[],
            )));
            for task in &needs.tasks {
                let pick = cx.weak_entity();
                let id = task.id.clone();
                row = row.child(
                    action_button(format!("run-task-option-{id}"))
                        .label(task.title.clone())
                        .variant(ButtonVariant::Toolbar)
                        .pressed(self.task_id == id)
                        .on_press(move |_, cx| {
                            pick.update(cx, |this, cx| {
                                if this.task_id != id {
                                    this.branch_id.clear();
                                }
                                this.task_id.clone_from(&id);
                                this.changed(cx);
                            })
                            .ok();
                        }),
                );
            }
            block = block.child(mark("run-task", row));
        }
        if !needs.branches.is_empty() {
            let mut row = div().flex().flex_wrap().gap(px(lengths::S_1)).child(text(t(
                cx,
                common::FIELD_BRANCH_LABEL,
                &[],
            )));
            for branch in &needs.branches {
                let pick = cx.weak_entity();
                let id = branch.id.clone();
                row = row.child(
                    action_button(format!("run-branch-option-{id}"))
                        .label(branch.label.clone())
                        .variant(ButtonVariant::Toolbar)
                        .pressed(self.branch_id == id)
                        .disabled(branch.disabled)
                        .on_press(move |_, cx| {
                            pick.update(cx, |this, cx| {
                                this.branch_id.clone_from(&id);
                                this.changed(cx);
                            })
                            .ok();
                        }),
                );
            }
            block = block.child(mark("run-branch", row));
        }
        if let Some(ade) = &preview.ade {
            let words = if ade.branch_label.is_empty() {
                t(
                    cx,
                    msg::RUN_TASK_ONLY_LABEL,
                    &[("task", ade.task_title.clone().into())],
                )
            } else {
                t(
                    cx,
                    msg::RUN_TASK_ON_BRANCH_LABEL,
                    &[
                        ("task", ade.task_title.clone().into()),
                        ("branch", ade.branch_label.clone().into()),
                    ],
                )
            };
            block = block.child(mark("run-ade-context", div().child(text(words))));
        }
        Some(mark("run-ade", block).into_any_element())
    }

    fn summary(preview: &Preview, agent: String, cx: &gpui::App) -> AnyElement {
        let dir = &preview.dir;
        let folder = if dir.mode == "worktree" {
            let key = if dir.pending {
                msg::RUN_WORKTREE_PENDING_LABEL
            } else {
                msg::RUN_WORKTREE_LABEL
            };
            t(
                cx,
                key,
                &[
                    ("branch", dir.branch.clone().into()),
                    ("folder", dir.path.clone().into()),
                ],
            )
        } else {
            let mode = match dir.mode.as_str() {
                "fixed" => msg::DIR_CHOSEN_LABEL,
                "home" => msg::DIR_HOME_LABEL,
                _ => msg::DIR_KIRA_LABEL,
            };
            let mode = t(cx, mode, &[]);
            t(
                cx,
                msg::RUN_FOLDER_LABEL,
                &[("mode", mode.into()), ("folder", dir.path.clone().into())],
            )
        };
        let line = |id: &'static str, words: String| mark(id, div().child(text(words)));
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(line("run-folder", folder));
        let smart = preview.kind == "smart";
        if smart {
            let model = ("model", preview.model.clone().into());
            let timeout = ("timeout", preview.timeout.clone().into());
            let limits = if preview.max_budget_usd > 0.0 {
                let budget = kira_i18n::format::currency(Clock::locale(cx), preview.max_budget_usd);
                t(
                    cx,
                    msg::RUN_LIMITS_LABEL,
                    &[model, ("budget", budget.into()), timeout],
                )
            } else {
                t(cx, msg::RUN_LIMITS_NO_CAP_LABEL, &[model, timeout])
            };
            card = card
                .child(line("run-limits", limits))
                .child(line(
                    "run-tools",
                    format!("--tools {}", preview.tools.join(",")),
                ))
                .child(line(
                    "run-allowed-tools",
                    format!("--allowedTools {}", preview.allowed_tools.join(" ")),
                ));
            if !preview.mcp_servers.is_empty() {
                let servers = preview.mcp_servers.join(", ");
                card = card.child(line(
                    "run-mcp",
                    t(
                        cx,
                        msg::RUN_MCP_SERVERS_LABEL,
                        &[("servers", servers.into())],
                    ),
                ));
            }
        } else {
            card = card.child(line("run-command", preview.command.clone()));
        }
        if !preview.env.is_empty() {
            let mut env = div().flex().flex_col();
            for e in &preview.env {
                let value = if !e.secret {
                    e.value.clone()
                } else if e.saved {
                    let saved = t(cx, msg::PARAMS_SECRET_VALUE_SAVED_STATUS, &[]);
                    t(
                        cx,
                        common::WITH_DETAIL_LABEL,
                        &[
                            ("first", MASKED.to_owned().into()),
                            ("second", saved.into()),
                        ],
                    )
                } else {
                    MASKED.to_owned()
                };
                let from = if e.from_var.starts_with("env:") {
                    "environment"
                } else {
                    "param"
                };
                env = env.child(
                    mark(
                        "run-env-row",
                        div().child(text(format!("{}={value}", e.name))),
                    )
                    .data("from", from),
                );
            }
            card = card.child(mark("run-env", env));
        }
        if !preview.env_skipped.is_empty() {
            let names = preview.env_skipped.join(", ");
            card = card.child(line(
                "run-env-skipped",
                t(cx, msg::RUN_ENV_SKIPPED_LABEL, &[("names", names.into())]),
            ));
        }
        if !preview.secret_issue.is_empty() {
            card = card.child(mark(
                "run-secret-issue",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(preview.secret_issue.clone())),
            ));
        }
        if smart {
            card = card.child(line(
                "run-isolated",
                t(cx, msg::RUN_ISOLATED_BODY, &[("agent", agent.into())]),
            ));
        }
        mark("run-preview", card).into_any_element()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(script) = self.script(cx) else {
            return vec![
                alert(AlertVariant::Error)
                    .child(text(t(cx, msg::SCRIPT_GONE_ERROR, &[])))
                    .into_any_element(),
            ];
        };
        let mut out = Vec::new();
        if !script.params.is_empty() {
            let mut params = div().flex().flex_col().gap(px(lengths::S_3));
            for p in &script.params {
                let saved = p.secret && script.saved_secrets.contains(&p.name);
                params = params.child(self.param(p, saved, window, cx));
            }
            out.push(mark("run-params", params).into_any_element());
        }
        let preview = self.preview.clone();
        if let Some(preview) = &preview {
            if script.kind == "smart" {
                out.extend(self.prompt(preview, cx));
            }
            out.extend(self.context(preview, cx));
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
            out.push(Self::summary(preview, agent, cx));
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

const MASKED: &str = "••••••";

impl Render for RunDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let body = self.body(window, cx);
        let dirty = self.one_off.is_some() || self.values != self.initial;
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
