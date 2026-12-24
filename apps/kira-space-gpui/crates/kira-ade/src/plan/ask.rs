//! The one dialog that asks an agent: rebase, change base, merge, start and archive.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, TextareaState};
use kira_ade_state::activity::short_id;
use kira_ade_state::board::graph::BranchGraph;
use kira_ade_state::board::rebase::Act;
use kira_ade_state::dialog::{
    self as rules, Answers, Kind, NEW_SESSION, Prompts, RepoFacts, Spec, blockers, busy, no_op,
};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client::Keep, key::Key, query::Query};
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert, badge};
use kira_ui::forms::{ToggleItem, form_checkbox, form_textarea, toggle_group};
use kira_ui::overlay::{DialogSize, dialog, tooltip_card};
use kira_ui::picker::{PickerGroup, PickerOption, combobox, picker_popover};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::{
    BaseChoice, Board, BranchRisk, OntoArgs, RebasePreview, RepoBranches, RepoBranchesArgs,
};
use kira_wire::bridge;
use kira_wire::llmprompts::{PreviewArgs, PromptPreview};
use serde_json::{Value, json};

use super::PlanView;
use super::add::{combobox_labels, watched};
use super::model::repo_label;
use crate::text::count;

type Names = [(&'static str, Arg); 2];

type Read<A, T> = Option<(A, Query<T>, Subscription)>;

pub(super) struct Asking {
    pub(super) spec: Spec,
    /// The label of the act that opened it, its title.
    act_title: String,
    /// Told apart from the dialog before it, so it draws fresh.
    pub(super) instance: u64,
    /// `None` while the message is the unedited template.
    pub(super) message: Option<String>,
    pub(super) push: bool,
    pub(super) autostash: bool,
    overridden: bool,
    area: Entity<TextareaState>,
    /// The text last put into the area, so a template that arrives replaces it.
    shown: String,
    preview: Read<OntoArgs, RebasePreview>,
    prompt: Read<Value, PromptPreview>,
    note: Read<Value, PromptPreview>,
    branches: Option<(Query<RepoBranches>, Subscription)>,
    pub(super) pending: bool,
    pub(super) error: Option<String>,
    /// A launch refused until the worktree's setup ends.
    pub(super) waiting_setup: bool,
    _edited: Subscription,
}

/// What the dialog reads of the board, borrowed for one draw or one send.
struct Facts {
    board: Board,
    repos: Vec<kira_wire::adewire::Repo>,
}

impl Facts {
    fn repo(&self, code_repo_id: &str) -> RepoFacts {
        let repo = self.repos.iter().find(|r| r.code_repo_id == code_repo_id);
        RepoFacts {
            nick: repo_label(&self.repos, code_repo_id),
            name: repo.map_or_else(String::new, |r| r.name.clone()),
            root: repo.map_or_else(String::new, |r| r.path.clone()),
        }
    }
}

fn preview_text(preview: &PromptPreview) -> String {
    preview
        .parts
        .iter()
        .map(|p| {
            if p.var.is_empty() {
                p.text.as_str()
            } else {
                p.value.as_str()
            }
        })
        .collect()
}

fn prompt_args(id: &str, vars: Value) -> Value {
    json!({ "id": id, "vars": vars })
}

fn prompt_query(args: &Value, cx: &mut Context<PlanView>) -> Read<Value, PromptPreview> {
    let id = args["id"].as_str().unwrap_or_default().to_string();
    let call = PreviewArgs {
        id,
        text: None,
        vars: args["vars"].clone(),
    };
    let (query, subscription) = watched!(bridge::LLM_PROMPTS_SERVICE_PREVIEW, &(call,), cx)?;
    Some((args.clone(), query, subscription))
}

impl PlanView {
    pub(super) fn ask_act(&mut self, act: &Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.board(cx) else { return };
        let spec = Spec::act(act, &BranchGraph::new(&board));
        let title = super::acts::label(act, cx);
        self.open_asking(spec, window, cx);
        if let Some(asking) = self.asking.as_mut() {
            asking.act_title = title;
        }
    }

    pub(super) fn ask_merge(
        &mut self,
        branch_id: &str,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stale = self.board(cx).is_some_and(|board| {
            board
                .branches
                .iter()
                .filter(|b| b.id == branch_id)
                .flat_map(|b| &b.integration)
                .any(|i| i.target == target && i.status == "stale")
        });
        let spec = Spec::merge(&self.sessions(cx), branch_id, target, stale);
        self.open_asking(spec, window, cx);
    }

    pub(super) fn ask_start(
        &mut self,
        branch_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_asking(Spec::start(branch_id), window, cx);
    }

    pub(super) fn ask_archive(
        &mut self,
        task_id: &str,
        risk: &[BranchRisk],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = Spec::archive(&self.sessions(cx), task_id, risk);
        self.open_asking(spec, window, cx);
    }

    fn open_asking(&mut self, spec: Spec, window: &mut Window, cx: &mut Context<Self>) {
        let area = cx.new(|cx| TextareaState::new(window, cx));
        let edited = cx.subscribe(&area, |this, area, event, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let value = area.read(cx).value().to_string();
            if let Some(asking) = this.asking.as_mut()
                && asking.shown != value
            {
                asking.shown.clone_from(&value);
                asking.message = Some(value);
                cx.notify();
            }
        });
        self.asked += 1;
        self.asking = Some(Box::new(Asking {
            spec,
            act_title: String::new(),
            instance: self.asked,
            message: None,
            push: false,
            autostash: false,
            overridden: false,
            area,
            shown: String::new(),
            preview: None,
            prompt: None,
            note: None,
            branches: None,
            pending: false,
            error: None,
            waiting_setup: false,
            _edited: edited,
        }));
        self.read_asking(cx);
        cx.notify();
    }

    pub(super) fn close_asking(&mut self, cx: &mut Context<Self>) {
        self.asking = None;
        cx.notify();
    }

    /// Makes the reads the open dialog needs match what is picked and switched on.
    fn read_asking(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board(cx) else { return };
        let repos = self.repos(cx);
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        let spec = &asking.spec;
        let branch = board.branches.iter().find(|b| b.id == spec.branch_id);
        let previewed = spec.kind.is_rebase() && spec.kind != (Kind::ChangeBase { draft: true });
        let onto = previewed.then(|| OntoArgs {
            branch_id: spec.branch_id.clone(),
            onto: spec.onto.clone(),
            queue_with: spec.queue_with.clone(),
            push: asking.push,
            autostash: asking.autostash,
        });
        let merge = match (&spec.kind, branch) {
            (Kind::Merge { target, .. }, Some(branch)) => {
                let remote = board
                    .repos
                    .iter()
                    .find(|r| r.code_repo_id == branch.code_repo_id)
                    .map(|r| r.remote.as_str())
                    .filter(|r| !r.is_empty())
                    .unwrap_or("origin");
                let vars = json!({
                    "branch": branch.name,
                    "push": asking.push,
                    "remote": remote,
                    "repo": repo_label(&repos, &branch.code_repo_id),
                    "target": target,
                });
                Some(prompt_args("ade.merge.prompt", vars))
            }
            _ => None,
        };
        let note =
            (spec.kind == Kind::Start).then(|| prompt_args("headless.space.suffix", json!({})));
        let repo = (matches!(spec.kind, Kind::ChangeBase { .. }))
            .then_some(branch)
            .flatten()
            .map(|b| RepoBranchesArgs {
                code_repo_id: b.code_repo_id.clone(),
                branch_id: b.id.clone(),
            });

        if asking.preview.as_ref().map(|(a, ..)| a) != onto.as_ref() {
            asking.preview = onto.and_then(|args| {
                let (query, subscription) = watched!(
                    bridge::ADE_TASK_SERVICE_REBASE_PREVIEW,
                    &(args.clone(),),
                    cx
                )?;
                Some((args, query, subscription))
            });
        }
        if asking.prompt.as_ref().map(|(a, ..)| a) != merge.as_ref() {
            asking.prompt = merge.and_then(|args| prompt_query(&args, cx));
        }
        if asking.note.as_ref().map(|(a, ..)| a) != note.as_ref() {
            asking.note = note.and_then(|args| prompt_query(&args, cx));
        }
        if asking.branches.is_none() {
            asking.branches = repo
                .and_then(|args| watched!(bridge::ADE_TASK_SERVICE_REPO_BRANCHES, &(args,), cx));
        }
    }

    /// The unedited message of the open dialog.
    fn template(&self, facts: &Facts, cx: &Context<Self>) -> String {
        let Some(asking) = self.asking.as_deref() else {
            return String::new();
        };
        let spec = &asking.spec;
        let held = |read: &Read<Value, PromptPreview>| {
            read.as_ref()
                .and_then(|(_, q, _)| q.state(cx).data.map(preview_text))
                .unwrap_or_default()
        };
        let graph = BranchGraph::new(&facts.board);
        let repo = |id: &str| facts.repo(id);
        let prompts = Prompts {
            graph: &graph,
            worktree_base_path: &facts.board.worktree_base_path,
            repo: &repo,
        };
        match spec.kind {
            Kind::Merge { .. } => held(&asking.prompt),
            Kind::Start => {
                let task = graph
                    .by_branch
                    .get(spec.branch_id.as_str())
                    .map_or("", |b| b.task_id.as_str());
                prompts.start(
                    &spec.branch_id,
                    &self.task_title(task, cx),
                    &held(&asking.note),
                )
            }
            Kind::Archive => prompts.archive(&self.task_title(&spec.task_id, cx), &spec.risk),
            _ => asking
                .preview
                .as_ref()
                .and_then(|(_, q, _)| q.state(cx).data.map(|p| p.prompt.clone()))
                .unwrap_or_default(),
        }
    }

    fn task_title(&self, task_id: &str, cx: &Context<Self>) -> String {
        self.model(cx)
            .and_then(|m| m.card(task_id).map(|(_, card)| card.title.clone()))
            .unwrap_or_default()
    }

    fn facts(&self, cx: &Context<Self>) -> Option<Facts> {
        Some(Facts {
            board: self.board(cx)?,
            repos: self.repos(cx),
        })
    }

    /// The message as Send would send it.
    pub(super) fn message_of_asking(&self, cx: &Context<Self>) -> String {
        let Some(asking) = self.asking.as_deref() else {
            return String::new();
        };
        asking.message.clone().unwrap_or_else(|| {
            self.facts(cx)
                .map_or_else(String::new, |facts| self.template(&facts, cx))
        })
    }

    pub(super) fn agent_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.asking.as_ref()?;
        self.read_asking(cx);
        let facts = self.facts(cx)?;
        let template = self.template(&facts, cx);
        let sessions = self.sessions(cx);
        let agent = self.agent_label(cx);
        let names = self.agent_args(cx);
        let graph = BranchGraph::new(&facts.board);
        let asking = self.asking.as_mut()?;
        let message = asking.message.clone().unwrap_or(template);
        if message != asking.shown {
            asking.shown.clone_from(&message);
            let value = message.clone();
            asking
                .area
                .update(cx, |area, cx| area.set_value(value, window, cx));
        }
        let asking = self.asking.as_deref()?;
        let spec = &asking.spec;
        let preview = asking
            .preview
            .as_ref()
            .and_then(|(_, q, _)| q.state(cx).data.cloned());
        let preview = preview.as_ref();
        let preview_error = asking
            .preview
            .as_ref()
            .and_then(|(_, q, _)| q.state(cx).error.map(kira_query::error::error_text));
        let busy_rows: Vec<String> = busy(spec, &graph, &sessions)
            .iter()
            .map(|b| {
                format!(
                    "{} · {} · {agent} {} · {}",
                    repo_label(&facts.repos, &b.branch.code_repo_id),
                    b.branch.name,
                    b.session,
                    crate::text::keyed(b.kind.label_key(), cx),
                )
            })
            .collect();
        let overridden = !busy_rows.is_empty() && asking.overridden;
        let blocked = !busy_rows.is_empty() && !asking.overridden;
        let draft = spec.kind == (Kind::ChangeBase { draft: true });
        let noop = no_op(&spec.kind, preview);
        let show_message = !draft && !noop;
        let disabled = rules::send_disabled(
            &spec.kind,
            preview,
            &Answers {
                message: &message,
                autostash: asking.autostash,
                picked: spec.onto.is_some(),
            },
        );

        let mut body = div().w_full().flex().flex_col().gap_3();
        if !busy_rows.is_empty() {
            body = body.child(self.busy_alert(&busy_rows, overridden, cx));
        }
        if matches!(spec.kind, Kind::ChangeBase { .. }) {
            body = body.child(self.base_field(cx));
        }
        for blocker in blockers(&spec.kind, preview) {
            let line = alert(AlertVariant::Warn).child(text(blocker.text.clone()));
            body = body.child(
                mark("ade-dialog-blocker", div().child(line)).data("kind", blocker.kind.clone()),
            );
        }
        if blockers(&spec.kind, preview)
            .iter()
            .any(|b| b.kind == "dirty")
        {
            let view = cx.entity();
            body = body.child(
                form_checkbox(
                    "ade-dialog-autostash",
                    t(cx, space::ADE_AGENT_DIALOG_AUTOSTASH_LABEL, &[]),
                )
                .checked(asking.autostash)
                .on_change(move |on, _, cx| {
                    view.update(cx, |this, cx| this.switch_asking(Switch::Autostash, on, cx));
                }),
            );
        }
        if noop {
            let hint = t(cx, space::ADE_AGENT_DIALOG_NO_OP_HINT, &[]);
            body = body.child(mark("ade-dialog-noop", div().child(text(hint))));
        }
        if spec.kind == Kind::Archive {
            body = body.child(mark(
                "ade-dialog-risk",
                div().child(
                    alert(AlertVariant::Warn).child(text(risk_line(&facts, spec, &names, cx))),
                ),
            ));
        }
        for (index, target) in spec.targets.iter().enumerate() {
            body = body.child(self.target_row(index, target, &facts, &sessions, &agent, cx));
        }
        let merge = matches!(spec.kind, Kind::Merge { .. });
        if merge || (spec.kind.is_rebase() && !draft && !noop) {
            body = body.child(self.push_field(cx));
        }
        if show_message {
            let view = cx.entity();
            let reset = asking.message.is_some().then(|| {
                action_button("ade-dialog-reset")
                    .label(t(cx, common::ACTION_RESET_LABEL, &[]))
                    .on_press(move |_, cx| {
                        view.update(cx, |this, cx| {
                            if let Some(asking) = this.asking.as_mut() {
                                asking.message = None;
                                cx.notify();
                            }
                        });
                    })
            });
            let label = t(cx, space::ADE_AGENT_DIALOG_MESSAGE_LABEL, &names);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(text(label.clone()))
                            .children(reset),
                    )
                    .child(form_textarea("ade-dialog-message", &asking.area).label(label)),
            );
        }
        let error_line = |id: &'static str, message: String| {
            mark(
                id,
                div().text_color(colours::ERROR.hsla()).child(text(message)),
            )
        };
        if let Some(message) = preview_error {
            body = body.child(error_line("ade-dialog-preview-error", message));
        }
        if let Some(message) = asking.error.clone() {
            body = body.child(error_line("ade-dialog-error", message));
        }

        let title = dialog_title(spec, &asking.act_title, &names, cx);
        let send = if asking.waiting_setup {
            t(cx, space::ADE_AGENT_DIALOG_STARTS_WHEN_READY_LOADING, &[])
        } else {
            send_label(spec, overridden, noop, &names, cx)
        };
        let view = cx.entity();
        let footer_send = action_button("ade-dialog-send")
            .label(send)
            .variant(if overridden {
                ButtonVariant::DialogDanger
            } else {
                ButtonVariant::DialogPrimary
            })
            .disabled(blocked || disabled || asking.waiting_setup)
            .pending(asking.pending)
            .focus_key("ade-dialog-send")
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| this.send_asking(window, cx));
            });
        let delete = (spec.kind == Kind::Archive).then(|| {
            let view = cx.entity();
            action_button("ade-dialog-delete")
                .label(t(cx, space::ADE_AGENT_DIALOG_DELETE_ANYWAY_LABEL, &[]))
                .variant(ButtonVariant::DialogDanger)
                .tooltip(tooltip_card(t(
                    cx,
                    space::ADE_AGENT_DIALOG_DELETE_ANYWAY_TOOLTIP,
                    &names,
                )))
                .on_press(move |window, cx| {
                    view.update(cx, |this, cx| this.delete_anyway(window, cx));
                })
        });
        let close = cx.entity();
        let discard = cx.entity();
        let shell = dialog("ade-dialog", title, t(cx, common::ACTION_CLOSE_LABEL, &[]))
            .size(DialogSize::Lg)
            .dirty(asking.message.is_some())
            .top(self.is_top(&self.asking_layer, cx))
            .close_testid("ade-dialog-close")
            .instance(asking.instance)
            .on_close(move |_, cx| close.update(cx, |this, cx| this.close_asking(cx)))
            .on_discard(move |window, cx| ask_discard(&discard, window, cx))
            .body(body)
            .footer(
                div()
                    .flex()
                    .w_full()
                    .justify_between()
                    .child(div().children(delete))
                    .child(footer_send),
            );
        Some(shell.into_any_element())
    }

    fn busy_alert(&self, rows: &[String], overridden: bool, cx: &mut Context<Self>) -> AnyElement {
        let (hint, label) = if overridden {
            (
                space::ADE_AGENT_DIALOG_BUSY_OVERRIDDEN_HINT,
                space::ADE_AGENT_DIALOG_UNDO_OVERRIDE_LABEL,
            )
        } else {
            (
                space::ADE_AGENT_DIALOG_BUSY_HINT,
                space::ADE_AGENT_DIALOG_OVERRIDE_LABEL,
            )
        };
        let view = cx.entity();
        let button = action_button("ade-dialog-override")
            .label(t(cx, label, &[]))
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.switch_asking(Switch::Override, !overridden, cx);
                });
            });
        let list = rows
            .iter()
            .map(|row| mark("ade-dialog-busy-row", div().child(text(row.clone()))));
        let card = alert(AlertVariant::Warn).child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(text(t(cx, hint, &[])))
                .children(list)
                .child(div().child(button)),
        );
        mark("ade-dialog-busy", div().child(card)).into_any_element()
    }

    fn push_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(asking) = self.asking.as_deref() else {
            return div().into_any_element();
        };
        let label = match &asking.spec.kind {
            Kind::Merge { target, .. } => t(
                cx,
                space::ADE_AGENT_DIALOG_PUSH_MERGE_LABEL,
                &[("target", Arg::Text(target.clone()))],
            ),
            _ => t(cx, space::ADE_AGENT_DIALOG_PUSH_REBASE_LABEL, &[]),
        };
        let view = cx.entity();
        let checkbox = form_checkbox("ade-dialog-push", label.clone())
            .checked(asking.push)
            .on_change(move |on, _, cx| {
                view.update(cx, |this, cx| this.switch_asking(Switch::Push, on, cx));
            });
        let off = (!asking.push).then(|| {
            div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                cx,
                space::ADE_AGENT_DIALOG_PUSH_OFF_HINT,
                &[],
            )))
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(mark("ade-dialog-push-label", div().child(checkbox)).data("text", label))
            .children(off)
            .into_any_element()
    }

    fn switch_asking(&mut self, switch: Switch, on: bool, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        match switch {
            Switch::Push => asking.push = on,
            Switch::Autostash => asking.autostash = on,
            Switch::Override => asking.overridden = on,
        }
        self.read_asking(cx);
        cx.notify();
    }

    fn target_row(
        &self,
        index: usize,
        target: &rules::Target,
        facts: &Facts,
        sessions: &[kira_wire::adewire::Session],
        agent: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let branch = facts
            .board
            .branches
            .iter()
            .find(|b| b.id == target.branch_id);
        let repo = branch.map_or_else(String::new, |b| repo_label(&facts.repos, &b.code_repo_id));
        let name = branch.map_or_else(|| target.branch_id.clone(), |b| b.name.clone());
        let running: Vec<String> = rules::running_tui(sessions, &target.branch_id)
            .map(|s| s.id.clone())
            .collect();
        let session = |id: &str| format!("{agent} {}", short_id(id));
        let items: Vec<ToggleItem> = match running.as_slice() {
            [] => vec![ToggleItem {
                value: NEW_SESSION.into(),
                label: t(cx, common::NEW_SESSION_LABEL, &[]).into(),
                icon: None,
            }],
            [only] => vec![ToggleItem {
                value: only.clone().into(),
                label: t(
                    cx,
                    space::ADE_AGENT_DIALOG_ONLY_AGENT_LABEL,
                    &[("session", Arg::Text(session(only)))],
                )
                .into(),
                icon: None,
            }],
            many => many
                .iter()
                .map(|id| ToggleItem {
                    value: id.clone().into(),
                    label: session(id).into(),
                    icon: None,
                })
                .collect(),
        };
        let chosen = SharedString::from(rules::resolved_choice(sessions, target));
        let testid = SharedString::from(format!("ade-dialog-target-{index}"));
        let view = cx.entity();
        let group = toggle_group(format!("{testid}-group"), items, vec![chosen]).on_change(
            move |picked, _, cx| {
                let Some(choice) = picked.first().map(ToString::to_string) else {
                    return;
                };
                view.update(cx, |this, cx| {
                    if let Some(t) = this
                        .asking
                        .as_mut()
                        .and_then(|a| a.spec.targets.get_mut(index))
                    {
                        t.choice = choice;
                        cx.notify();
                    }
                });
            },
        );
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(badge(format!("{testid}-repo")).label(repo))
            .child(div().flex_1().truncate().child(text(name)))
            .child(mark(testid, div().child(group)).data("slot", "secondary-tabs"));
        mark("ade-dialog-target", row).into_any_element()
    }

    fn base_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(asking) = self.asking.as_deref() else {
            return div().into_any_element();
        };
        let branches = asking.branches.as_ref().and_then(|(q, _)| q.state(cx).data);
        let (options, groups) = base_options(branches, cx);
        let chosen = asking.spec.onto.as_ref().and_then(|onto| {
            options
                .iter()
                .find(|(_, choice)| choice == onto)
                .map(|(option, _)| option.label.to_string())
        });
        let label = t(cx, space::COMMON_BASE_LABEL, &[]);
        let choices: Vec<(SharedString, BaseChoice)> = options
            .iter()
            .map(|(o, choice)| (o.value.clone(), choice.clone()))
            .collect();
        let options = Rc::new(options.into_iter().map(|(o, _)| o).collect::<Vec<_>>());
        let labels = combobox_labels(cx);
        let view = cx.entity();
        let picker = picker_popover(
            "ade-base-picker",
            chosen.unwrap_or_else(|| label.clone()),
            move |close, _, _| {
                let (close, view, choices) = (close.clone(), view.clone(), choices.clone());
                combobox("ade-base-picker", options.clone(), labels.clone())
                    .groups(groups.clone())
                    .on_select(move |value, window, cx| {
                        close.close(window, cx);
                        let Some((_, choice)) = choices.iter().find(|(v, _)| v == value) else {
                            return;
                        };
                        let choice = choice.clone();
                        view.update(cx, |this, cx| this.pick_base(choice, cx));
                    })
                    .into_any_element()
            },
        );
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(text(label))
            .child(picker)
            .into_any_element()
    }

    /// A new base starts from its own template again.
    fn pick_base(&mut self, onto: BaseChoice, cx: &mut Context<Self>) {
        if let Some(asking) = self.asking.as_mut() {
            asking.spec.onto = Some(onto);
            asking.message = None;
            self.read_asking(cx);
            cx.notify();
        }
    }
}

enum Switch {
    Push,
    Autostash,
    Override,
}

/// Every base a branch can move to, grouped. Each value is what a row's test id ends with.
fn base_options(
    data: Option<&RepoBranches>,
    cx: &App,
) -> (Vec<(PickerOption, BaseChoice)>, Vec<PickerGroup>) {
    let Some(data) = data else {
        return (Vec::new(), Vec::new());
    };
    let group = |id: &'static str, label: String| PickerGroup {
        id: id.into(),
        label: label.into(),
    };
    let groups = vec![
        group(
            "previous",
            t(cx, space::ADE_BASE_PICKER_PREVIOUS_LABEL, &[]),
        ),
        group("main", t(cx, common::MAIN_LABEL, &[])),
        group("planner", t(cx, space::ADE_BASE_PICKER_PLANNER_LABEL, &[])),
        group("branches", t(cx, common::MODULE_BRANCHES_LABEL, &[])),
    ];
    let named = |name: &str| BaseChoice {
        r#ref: name.to_string(),
        branch_id: String::new(),
    };
    let mut out = Vec::new();
    if !data.previous.is_empty() {
        out.push((
            PickerOption::new("previous", data.previous.clone()).group("previous"),
            named(&data.previous),
        ));
    }
    if !data.main_name.is_empty() {
        out.push((
            PickerOption::new(data.main_name.clone(), data.main_name.clone()).group("main"),
            named(&data.main_name),
        ));
    }
    for pick in &data.branches {
        let reason = match pick.excluded.as_str() {
            "self" => Some(space::ADE_BASE_PICKER_EXCLUDED_SELF_HINT),
            "stacked" => Some(space::ADE_BASE_PICKER_EXCLUDED_STACKED_HINT),
            _ => None,
        };
        let planned = !pick.branch_id.is_empty();
        if !planned && pick.name == data.main_name {
            continue;
        }
        let label = if pick.name.is_empty() {
            t(cx, space::ADE_BOARD_BRANCH_TAG_NOT_CREATED_LABEL, &[])
        } else {
            pick.name.clone()
        };
        let value = if pick.name.is_empty() {
            pick.task_title.clone()
        } else {
            pick.name.clone()
        };
        let choice = if planned {
            BaseChoice {
                r#ref: String::new(),
                branch_id: pick.branch_id.clone(),
            }
        } else {
            named(&pick.name)
        };
        let detail = reason.map(|r| t(cx, r, &[])).or_else(|| {
            if planned {
                Some(pick.task_title.clone())
            } else {
                (!pick.local).then(|| t(cx, common::PICKER_REMOTE_STATUS, &[]))
            }
        });
        let option = PickerOption::new(value, label)
            .group(if planned { "planner" } else { "branches" })
            .disabled(!pick.excluded.is_empty());
        let option = match detail {
            Some(detail) => option.detail(detail),
            None => option,
        };
        out.push((option, choice));
    }
    (out, groups)
}

fn dialog_title(spec: &Spec, act_title: &str, names: &Names, cx: &App) -> String {
    match &spec.kind {
        Kind::Merge { target, stale } => t(
            cx,
            if *stale {
                space::ADE_AGENT_DIALOG_RE_MERGE_TITLE
            } else {
                space::ADE_BOARD_FIX_MENU_MERGE_LABEL
            },
            &[("target", Arg::Text(target.clone()))],
        ),
        Kind::Start => t(cx, space::ADE_AGENT_DIALOG_START_TITLE, names),
        Kind::Archive => t(cx, space::ADE_AGENT_DIALOG_ARCHIVE_TITLE, &[]),
        Kind::ChangeBase { .. } => t(cx, space::ADE_AGENT_DIALOG_CHANGE_BASE_TITLE, &[]),
        Kind::Rebase | Kind::Queue => act_title.to_string(),
    }
}

fn send_label(spec: &Spec, overridden: bool, noop: bool, names: &Names, cx: &App) -> String {
    let draft = spec.kind == (Kind::ChangeBase { draft: true });
    let message = if overridden {
        space::ADE_AGENT_DIALOG_SEND_ANYWAY_LABEL
    } else if matches!(spec.kind, Kind::ChangeBase { .. }) && (draft || noop) {
        space::ADE_AGENT_DIALOG_SAVE_BASE_LABEL
    } else {
        match spec.kind {
            Kind::Rebase | Kind::Queue | Kind::ChangeBase { .. } => {
                space::ADE_AGENT_DIALOG_ASK_ORCHESTRATOR_LABEL
            }
            Kind::Start => return t(cx, common::ACTION_START_LABEL, &[]),
            Kind::Archive => space::ADE_AGENT_DIALOG_SEND_AND_ARCHIVE_LABEL,
            Kind::Merge { .. } => space::ADE_AGENT_DIALOG_SEND_LABEL,
        }
    };
    t(cx, message, names)
}

fn risk_line(facts: &Facts, spec: &Spec, names: &Names, cx: &App) -> String {
    let parts: Vec<String> = spec
        .risk
        .iter()
        .map(|r| {
            let mut facts_of = Vec::new();
            if !r.dirty.is_empty() {
                facts_of.push(t(
                    cx,
                    space::ADE_AGENT_DIALOG_RISK_UNCOMMITTED_LABEL,
                    &[("count", count(r.dirty.len()))],
                ));
            }
            if r.unmerged > 0 {
                facts_of.push(t(
                    cx,
                    space::ADE_AGENT_DIALOG_RISK_UNMERGED_LABEL,
                    &[(
                        "count",
                        count(usize::try_from(r.unmerged).unwrap_or_default()),
                    )],
                ));
            }
            let repo = facts
                .board
                .branches
                .iter()
                .find(|b| b.id == r.branch_id)
                .map_or_else(
                    || r.branch_id.clone(),
                    |b| repo_label(&facts.repos, &b.code_repo_id),
                );
            t(
                cx,
                space::ADE_AGENT_DIALOG_RISK_REPO_LABEL,
                &[
                    ("repo", Arg::Text(repo)),
                    ("facts", Arg::Text(facts_of.join(", "))),
                ],
            )
        })
        .collect();
    t(
        cx,
        space::ADE_AGENT_DIALOG_RISK_BODY,
        &[("risk", Arg::Text(parts.join(" · "))), names[0].clone()],
    )
}

/// The typed message is kept until the user agrees to lose it.
fn ask_discard(view: &Entity<PlanView>, window: &Window, cx: &mut App) {
    let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
        return;
    };
    let question = Question {
        title: t(cx, common::DISCARD_TITLE, &[]),
        message: t(cx, common::DISCARD_BODY, &[]),
        confirm_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    let view = view.clone();
    let answer = move |choice: Choice, cx: &mut App| {
        if choice == Choice::Confirm {
            // The confirm dialog is mid-update here.
            cx.defer(move |cx| view.update(cx, |this, cx| this.close_asking(cx)));
        }
    };
    overlays
        .confirm
        .update(cx, |dialog, cx| dialog.ask(question, answer, cx));
}
