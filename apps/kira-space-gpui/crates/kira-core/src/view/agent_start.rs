//! Starting a task agent, shared by the ADE views and the review window: the ask before a start
//! whose repositories need services Kira does not run, and the repeat while a worktree prepares.

use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::cell::Cell;
use std::collections::HashSet;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AsyncApp, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, Subscription, WeakEntity, Window, div,
};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, CallError, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, muted};
use kira_ui::forms::error_text;
use kira_ui::overlay::DialogSize;
use kira_ui::{mark, text};
use kira_wire::adewire::{Launch, RequiredService, RequiredServices, TaskArgs};
use kira_wire::bridge;

use super::dialog_host::{framed, submit_footer_without_chip, submits};
use super::layers::{HostLayers, LayerSlot};
use crate::actions::{Actions, RunAutomation};
use crate::dialogs::confirm::Tone;
use crate::terminals::{Launch as TerminalLaunch, START_SIZE, TerminalStore};
use crate::text::t;
use crate::windows::Done;

/// Between asks of a launch a fresh worktree's prepare script holds.
pub const PREPARE_RETRY: Duration = Duration::from_secs(2);

/// The refusal that says the worktree still prepares; the code leads the shown form.
pub fn is_preparing(error: &CallError) -> bool {
    error.to_string().starts_with("E_PREPARING:")
}

/// Repeats a launch while a fresh worktree's prepare script holds it.
pub async fn when_prepared<F>(
    cx: &mut AsyncApp,
    mut call: impl FnMut(&mut App) -> F,
) -> Result<Launch, CallError>
where
    F: Future<Output = Result<Launch, CallError>>,
{
    loop {
        let call = cx.update(&mut call);
        match call.await {
            Err(error) if is_preparing(&error) => {
                cx.background_executor().timer(PREPARE_RETRY).await;
            }
            launched => return launched,
        }
    }
}

/// The terminal a launch describes, before a window takes it.
pub fn agent_terminal(launch: &Launch) -> TerminalLaunch {
    TerminalLaunch {
        tab_id: launch.terminal_id.clone(),
        cwd: launch.cwd.clone(),
        command: launch.command.clone(),
        launch_kind: "agent".to_owned(),
        ..TerminalLaunch::default()
    }
}

/// Starts the agent terminal a launch describes.
pub fn open_agent_terminal(launch: &Launch, window_key: &str, cx: &mut App) {
    let (cols, rows) = START_SIZE;
    let terminal = TerminalLaunch {
        cols,
        rows,
        window_key: window_key.to_owned(),
        ..agent_terminal(launch)
    };
    TerminalStore::shared(cx).update(cx, |store, cx| store.open(terminal, cx));
}

/// How the window showing the ask words its task, branches and repositories.
pub trait ServiceNames: Sized + 'static {
    fn task_title(&self, task_id: &str, cx: &Context<Self>) -> String;
    fn branch_name(&self, branch_id: &str, cx: &Context<Self>) -> Option<String>;
    fn repo_name(&self, code_repo_id: &str, cx: &Context<Self>) -> String;
}

/// One open ask. Dropping it cancels the start.
struct Ask {
    task_id: String,
    services: Option<Query<RequiredServices>>,
    proceed: Rc<Cell<bool>>,
    answered: Done,
    _changed: Option<Subscription>,
}

impl Drop for Ask {
    fn drop(&mut self) {
        self.answered.finish();
    }
}

fn needs_start(service: &RequiredService) -> bool {
    matches!(service.state.as_str(), "stopped" | "invalid")
}

/// The required-services ask of one window. The host observes it and draws `services_dialog`.
pub struct ServicesGate {
    ask: Option<Ask>,
    skipped: HashSet<String>,
    layers: HostLayers,
    layer: LayerSlot,
    _sync: Subscription,
}

/// `true` to go on with the start. A failed read of the services never blocks it.
pub async fn ensure_services(
    gate: &WeakEntity<ServicesGate>,
    task_id: &str,
    cx: &mut AsyncApp,
) -> bool {
    let skipped = gate
        .update(cx, |this, _| this.skipped.contains(task_id))
        .unwrap_or(true);
    if task_id.is_empty() || skipped {
        return true;
    }
    let args = TaskArgs {
        task_id: task_id.to_string(),
    };
    let call =
        cx.update(|cx| client::call(bridge::ADE_TASK_SERVICE_REQUIRED_SERVICES, (args,), cx));
    let Ok(found) = call.wait().await else {
        return true;
    };
    if !found.items.iter().any(needs_start) {
        return true;
    }
    let Ok((proceed, answered)) = gate.update(cx, |this, cx| this.open(task_id, cx)) else {
        return false;
    };
    answered.await;
    proceed.get()
}

impl ServicesGate {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let me = cx.entity();
        let sync = cx.observe_in(&me, window, |this, _, window, cx| {
            let open = this.ask.is_some();
            this.layers.sync(&mut this.layer, open, window, cx);
        });
        Self {
            ask: None,
            skipped: HashSet::new(),
            layers: HostLayers::of(window, cx),
            layer: LayerSlot::default(),
            _sync: sync,
        }
    }

    /// A second ask replaces the open one.
    fn open(&mut self, task_id: &str, cx: &mut Context<Self>) -> (Rc<Cell<bool>>, Done) {
        let method: kira_wire::Method<(TaskArgs,), RequiredServices> =
            bridge::ADE_TASK_SERVICE_REQUIRED_SERVICES;
        let args = (TaskArgs {
            task_id: task_id.to_string(),
        },);
        let services = Key::new(method, &args)
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let changed = services.as_ref().map(|query| query.observe(cx));
        let (proceed, answered) = (Rc::new(Cell::new(false)), Done::new());
        self.ask = Some(Ask {
            task_id: task_id.to_string(),
            services,
            proceed: proceed.clone(),
            answered: answered.clone(),
            _changed: changed,
        });
        cx.notify();
        (proceed, answered)
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.ask = None;
        cx.notify();
    }

    fn items(&self, cx: &App) -> Vec<RequiredService> {
        self.ask
            .as_ref()
            .and_then(|ask| ask.services.as_ref())
            .and_then(|query| query.state(cx).data.map(|found| found.items.clone()))
            .unwrap_or_default()
    }

    /// The start goes on; this task is not asked about missing services again.
    fn pass(&mut self, cx: &mut Context<Self>) {
        let missing = self.items(cx).iter().any(needs_start);
        let Some(ask) = &self.ask else {
            return;
        };
        if missing {
            self.skipped.insert(ask.task_id.clone());
        }
        ask.proceed.set(true);
        self.close(cx);
    }
}

/// Closes the ask without starting and asks for the script's run dialog for the task.
fn run_service(
    gate: &Entity<ServicesGate>,
    service: &RequiredService,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(task_id) = gate.read(cx).ask.as_ref().map(|ask| ask.task_id.clone()) else {
        return;
    };
    gate.update(cx, |this, cx| this.close(cx));
    let run = RunAutomation {
        script_id: service.script_id.clone(),
        task_id,
        branch_id: service.branch_id.clone(),
        prefill: Some(service.params.clone()),
    };
    Actions::run(run, window.window_handle(), cx);
}

fn service_row<N: ServiceNames>(
    ix: usize,
    service: &RequiredService,
    gate: &Entity<ServicesGate>,
    names: &N,
    cx: &Context<N>,
) -> AnyElement {
    let (tone, status) = match service.state.as_str() {
        "running" => (BadgeVariant::Ok, common::STATE_RUNNING_STATUS),
        "stopped" => (
            BadgeVariant::Warn,
            space::ADE_SERVICES_GATE_STATE_STOPPED_STATUS,
        ),
        "noWorktree" => (
            BadgeVariant::Default,
            space::ADE_SERVICES_GATE_STATE_NO_WORKTREE_STATUS,
        ),
        _ => (
            BadgeVariant::Error,
            space::ADE_SERVICES_GATE_STATE_INVALID_STATUS,
        ),
    };
    let branch = names.branch_name(&service.branch_id, cx);
    let head = div()
        .flex()
        .items_center()
        .gap_by(Space::S4)
        .child(text(names.repo_name(&service.code_repo_id, cx)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(text(service.script.clone())),
        )
        .children(branch.map(|name| muted(name).truncate()))
        .child(
            badge("ade-services-gate-state")
                .variant(tone)
                .label(t(cx, status, &[])),
        )
        .children((service.state == "stopped").then(|| {
            let (gate, service) = (gate.clone(), service.clone());
            // The id scope keeps each row's button its own.
            div().id(("ade-service", ix)).child(
                action_button("ade-services-gate-run")
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::Kira)
                    .label(t(cx, common::ACTION_RUN_LABEL, &[]))
                    .on_press(move |window, cx| run_service(&gate, &service, window, cx)),
            )
        }));
    let mut row = div().flex().flex_col().gap_by(Space::S2).child(head);
    if service.state == "invalid" {
        let params = [
            ("script", Arg::Text(service.script.clone())),
            ("reason", Arg::Text(service.problem.clone())),
        ];
        let line = t(cx, space::ADE_SERVICES_GATE_STATE_INVALID_ERROR, &params);
        row = row.child(div().children(error_text([line])));
    }
    mark("ade-services-gate-row", row)
        .data("run-state", service.state.clone())
        .into_any_element()
}

/// The open ask as a dialog; `None` with none open.
pub fn services_dialog<N: ServiceNames>(
    gate: &Entity<ServicesGate>,
    names: &N,
    cx: &Context<N>,
) -> Option<AnyElement> {
    let state = gate.read(cx);
    let ask = state.ask.as_ref()?;
    let items = state.items(cx);
    let title = names.task_title(&ask.task_id, cx);
    let hint = if !items.is_empty() && !items.iter().any(needs_start) {
        space::ADE_SERVICES_GATE_ALL_RUNNING_HINT
    } else {
        space::ADE_SERVICES_GATE_ONLY_HINT
    };
    let body = div()
        .flex()
        .flex_col()
        .gap_by(Space::S5)
        .child(text(t(
            cx,
            space::ADE_SERVICES_GATE_BODY,
            &[("task", Arg::Text(title))],
        )))
        .children(
            items
                .iter()
                .enumerate()
                .map(|(ix, service)| service_row(ix, service, gate, names, cx)),
        )
        .child(mark("ade-services-gate-hint", muted(t(cx, hint, &[]))));
    let close = gate.clone();
    let surface = framed(
        "ade-services-gate",
        t(cx, common::REQUIRED_SERVICES_TITLE, &[]),
        cx,
    )
    .size(DialogSize::Sm)
    .top(state.layers.is_top(&state.layer, cx))
    .on_close(move |_, cx| close.update(cx, |this, cx| this.close(cx)))
    .body(body);
    let pass = gate.clone();
    let pass = move |_: &mut N, _: &mut Window, cx: &mut Context<N>| {
        pass.update(cx, |this, cx| this.pass(cx));
    };
    let surface = submit_footer_without_chip(
        surface,
        (
            "ade-services-gate-continue",
            t(cx, common::CONTINUE_LABEL, &[]),
            Tone::Primary,
        ),
        true,
        false,
        pass.clone(),
        cx,
    );
    Some(submits(surface, pass, cx).into_any_element())
}
