//! The task's plus on the session bar: a terminal, an agent session, or the task's sandbox.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, IntoElement as _,
    ParentElement as _, Pixels, SharedString, Subscription, Window, WindowId,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::dialogs::confirm::Tone as SubmitTone;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::tabs::repo::{OpenTerminal, TerminalLaunch};
use kira_core::text::t;
use kira_core::view::dialog_host::{framed, guarded, submit_footer_without_chip, submits};
use kira_core::view::overlays::open_menu;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_ui::column;
use kira_ui::controls::tool_button;
use kira_ui::forms::{field_error, form_input, tags_input};
use kira_ui::overlay::DialogSize;
use kira_ui::scale::Space;
use kira_wire::adewire::{
    Board, Launch, LaunchSandbox, Session, StartAdHocArgs, StartTaskArgs, TaskPatch, UpdateTaskArgs,
};
use kira_wire::bridge;

use crate::ops::OpKind;
use crate::plan::{PlanView, open_agent_terminal};
use crate::services::ensure_services;
use crate::sessions::refused;
use kira_core::view::agent_start::when_prepared;

const HOSTS_SHOWN: usize = 3;

/// The open host allowlist editor.
pub(crate) struct HostsEditor {
    task_id: String,
    saved: LaunchSandbox,
    hosts: Vec<String>,
    input: Entity<InputState>,
    _typed: Subscription,
}

/// `None` is offered; a reason disables the item and explains why.
type Gate = Option<String>;

struct Target {
    branch_id: String,
    code_repo_id: String,
    repo: String,
    branch: String,
    worktree: String,
    terminal: Gate,
    agent: Gate,
}

#[derive(Clone)]
struct Launcher {
    view: gpui::WeakEntity<PlanView>,
    task_id: String,
}

impl PlanView {
    /// The terminal needs a worktree. The agent does not: a draft row gets one on start. It needs
    /// setup done, no terminal agent on the branch and no orchestrator running on another one.
    fn launch_targets(&self, task_id: &str, board: &Board, cx: &Context<Self>) -> Vec<Target> {
        let Some(task) = board.tasks.iter().find(|task| task.id == task_id) else {
            return Vec::new();
        };
        let orchestrator = matches!(task.orchestrator.state.as_str(), "live" | "busy");
        let sessions: Vec<Session> = self.sessions(cx);
        let order = self.branch_order(task_id, cx);
        let gate = |message: Message| Some(t(cx, message, &[]));
        order
            .iter()
            .filter_map(|id| board.branches.iter().find(|b| &b.id == id))
            .map(|branch| {
                let terminal = branch
                    .worktree
                    .is_empty()
                    .then(|| t(cx, space::ADE_TASK_LAUNCH_REASON_NO_WORKTREE_LABEL, &[]));
                let setup = branch.setup.as_ref().map(|setup| setup.state.as_str());
                let open = sessions
                    .iter()
                    .any(|s| s.mode == "tui" && s.state == "running" && s.branch_id == branch.id);
                let agent = match setup {
                    Some("running") => gate(space::ADE_BOARD_SETUP_RUNNING_TITLE),
                    Some("failed") => gate(space::ADE_NEEDS_KIND_SETUP_FAILED_LABEL),
                    _ if open => gate(space::ADE_TASK_LAUNCH_REASON_SESSION_OPEN_LABEL),
                    _ if orchestrator => {
                        gate(space::ADE_TASK_LAUNCH_REASON_ORCHESTRATOR_OPEN_LABEL)
                    }
                    _ => None,
                };
                Target {
                    branch_id: branch.id.clone(),
                    code_repo_id: branch.code_repo_id.clone(),
                    repo: self.repo_name(&branch.code_repo_id, cx),
                    branch: branch.name.clone(),
                    worktree: branch.worktree.clone(),
                    terminal,
                    agent,
                }
            })
            .collect()
    }

    /// A task with no branch has nowhere to launch into.
    pub(crate) fn launch_usable(&self, task_id: &str, cx: &Context<Self>) -> bool {
        self.board(cx)
            .is_some_and(|board| board.branches.iter().any(|b| b.task_id == task_id))
    }

    /// Opens the launch menu under the pressed control.
    pub(crate) fn launch_menu_press(
        &self,
        task_id: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static {
        let launcher = Launcher {
            view: cx.weak_entity(),
            task_id: task_id.to_string(),
        };
        move |bounds, window, cx| {
            let items = launcher
                .view
                .update(cx, |this, cx| this.task_launch_items(&launcher, cx))
                .unwrap_or_default();
            if !items.is_empty() {
                open_menu(window, bounds.bottom_left(), items, cx);
            }
        }
    }

    /// The plus of the session bar; disabled when the task has no branch.
    pub(crate) fn launch_button(&self, task_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let usable = self.launch_usable(task_id, cx);
        let label = if usable {
            t(cx, space::ADE_TASK_LAUNCH_TRIGGER_TOOLTIP, &[])
        } else {
            t(cx, space::ADE_TASK_LAUNCH_REASON_NO_WORKTREE_LABEL, &[])
        };
        tool_button("ade-task-launch", "add", label)
            .disabled(!usable)
            .data("haspopup", "menu")
            .on_press_at(self.launch_menu_press(task_id, cx))
            .into_any_element()
    }

    fn task_launch_items(&self, launcher: &Launcher, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let Some(board) = self.board(cx) else {
            return Vec::new();
        };
        let targets = self.launch_targets(&launcher.task_id, &board, cx);
        let providers = self.providers(cx);
        let product = self.product_label(cx);
        let agent_label = |cx: &App, product: &str| {
            t(
                cx,
                space::ADE_TASK_LAUNCH_AGENT_LABEL,
                &[("agent", Arg::Text(product.to_string()))],
            )
        };
        let choose = providers.len() > 1;
        let mut items = Vec::new();
        if let [only] = targets.as_slice() {
            let label = t(cx, common::MODULE_TERMINAL_LABEL, &[]);
            items.push(launcher.terminal(only, label));
            if choose {
                for (id, name) in &providers {
                    items.push(launcher.agent(only, agent_label(cx, name), id));
                }
            } else {
                items.push(launcher.agent(only, agent_label(cx, &product), ""));
            }
        } else if !targets.is_empty() {
            let place = |cx: &App, target: &Target| {
                let branch = if target.branch.is_empty() {
                    t(cx, common::NEW_BRANCH_LABEL, &[])
                } else {
                    target.branch.clone()
                };
                t(
                    cx,
                    common::DOT_PAIR_LABEL,
                    &[
                        ("first", Arg::Text(target.repo.clone())),
                        ("second", Arg::Text(branch)),
                    ],
                )
            };
            items.push(MenuItem::Label(
                t(cx, common::MODULE_TERMINAL_LABEL, &[]).into(),
            ));
            for target in &targets {
                items.push(launcher.terminal(target, place(cx, target)));
            }
            items.push(MenuItem::Separator);
            if choose {
                for (id, name) in &providers {
                    items.push(MenuItem::Submenu {
                        entry: Entry::new(
                            format!("ade-task-launch-provider-{id}"),
                            agent_label(cx, name),
                            "robot",
                        ),
                        items: targets
                            .iter()
                            .map(|target| launcher.agent(target, place(cx, target), id))
                            .collect(),
                    });
                }
            } else {
                items.push(MenuItem::Label(agent_label(cx, &product).into()));
                for target in &targets {
                    items.push(launcher.agent(target, place(cx, target), ""));
                }
            }
        }
        items.push(MenuItem::Separator);
        let sandbox = board
            .tasks
            .iter()
            .find(|task| task.id == launcher.task_id)
            .map(|task| task.sandbox.clone())
            .unwrap_or_default();
        items.push(launcher.sandbox(&sandbox, cx));
        items
    }

    /// The task's branches, a parent ahead of what stacks on it.
    fn branch_order(&self, task_id: &str, cx: &Context<Self>) -> Vec<String> {
        self.model(cx)
            .and_then(|model| model.card(task_id).map(|(_, card)| card.row_ids.clone()))
            .unwrap_or_default()
    }

    fn open_task_terminal(
        &mut self,
        task_id: &str,
        code_repo_id: &str,
        worktree: &str,
        branch: &str,
        cx: &mut Context<Self>,
    ) {
        let title = self
            .model(cx)
            .and_then(|model| {
                model
                    .card(task_id)
                    .map(|(_, card)| card.default_title.clone())
            })
            .unwrap_or_default();
        let label = t(
            cx,
            common::DOT_PAIR_LABEL,
            &[
                ("first", Arg::Text(title)),
                ("second", Arg::Text(branch.to_string())),
            ],
        );
        self.workspace.update(cx, |workspace, cx| {
            workspace.open_repo_workspace(code_repo_id, cx);
        });
        let open = OpenTerminal {
            workspace_id: code_repo_id.to_string(),
            cwd: worktree.to_string(),
            code_repo_id: code_repo_id.to_string(),
            launch: Some(TerminalLaunch {
                label,
                kind: Some("shell".into()),
                ..TerminalLaunch::default()
            }),
            replace: None,
        };
        self.tabs
            .update(cx, |tabs, cx| tabs.open_terminal(open, cx));
    }

    fn gated_start(
        &mut self,
        task_id: String,
        branch_id: String,
        provider: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            if ensure_services(&this, &task_id, cx).await {
                this.update_in(cx, |this, window, cx| {
                    this.start_ad_hoc(task_id, branch_id, provider, window, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Starts an agent session with no first message; `provider` "" runs the setting's.
    fn start_ad_hoc(
        &mut self,
        task_id: String,
        branch_id: String,
        provider: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let target = branch_id.clone();
        self.launch(
            task_id,
            &target,
            window.window_handle().window_id(),
            move |cx| {
                let args = StartAdHocArgs {
                    branch_id: branch_id.clone(),
                    provider: provider.clone(),
                };
                client::call(bridge::ADE_TASK_SERVICE_START_AD_HOC, (args,), cx).wait()
            },
            cx,
        );
    }

    /// Starts the task's orchestrator: no branch needed.
    pub(crate) fn start_orchestrator(
        &mut self,
        task_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            if !ensure_services(&this, &task_id, cx).await {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                let target = format!("task:{task_id}");
                let owner = task_id.clone();
                this.launch(
                    task_id,
                    &target,
                    window.window_handle().window_id(),
                    move |cx| {
                        let args = StartTaskArgs {
                            task_id: owner.clone(),
                            provider: String::new(),
                        };
                        client::call(bridge::ADE_TASK_SERVICE_START_TASK, (args,), cx).wait()
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// Runs `call` as the launch op of `target`, repeating while a worktree prepares, then shows
    /// the terminal; a refusal stays on the task's panel.
    fn launch<F>(
        &mut self,
        task_id: String,
        target: &str,
        window: WindowId,
        mut call: impl FnMut(&mut App) -> F + 'static,
        cx: &mut Context<Self>,
    ) where
        F: Future<Output = Result<Launch, CallError>> + 'static,
    {
        self.panel.sessions.clear_error(&task_id);
        self.run_op(
            OpKind::Launch,
            task_id.clone(),
            target,
            window,
            move |cx| {
                let this = cx.weak_entity();
                let mut app = cx.to_async();
                async move {
                    let launched = when_prepared(&mut app, &mut call)
                        .await
                        .map_err(|error| error_text(&error));
                    let launch = refused(launched, &this, &task_id, &mut app)?;
                    this.update(&mut app, |this, cx| {
                        open_agent_terminal(&launch, &this.window_key, cx);
                        this.panel.show_session(&task_id, &launch.session_id);
                        cx.notify();
                    })
                    .ok();
                    Ok(())
                }
            },
            cx,
        );
    }

    fn save_sandbox(&mut self, task_id: String, sandbox: LaunchSandbox, cx: &mut Context<Self>) {
        let call = update_sandbox(task_id, sandbox, cx);
        cx.spawn(async move |_, cx| {
            let Err(error) = call.await else {
                return;
            };
            let message = error_text(&error);
            cx.update(|cx| {
                if let Some(window) = cx.active_window() {
                    kira_core::view::toasts::toast_error(window.window_id(), message, cx);
                }
            });
        })
        .detach();
    }

    fn edit_hosts(&mut self, task_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.board(cx).and_then(|board| {
            board
                .tasks
                .iter()
                .find(|task| task.id == task_id)
                .map(|task| task.sandbox.clone())
        }) else {
            return;
        };
        let placeholder = t(cx, space::ADE_SANDBOX_HOSTS_PLACEHOLDER, &[]);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typed = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                return;
            }
            let host = input.read(cx).value().trim().to_string();
            if let Some(editor) = &mut this.hosts_editor
                && !host.is_empty()
            {
                if !editor.hosts.contains(&host) {
                    editor.hosts.push(host);
                }
                input.update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.hosts_save.reset();
        self.hosts_editor = Some(HostsEditor {
            task_id: task_id.to_string(),
            hosts: saved.hosts.clone(),
            saved,
            input,
            _typed: typed,
        });
        cx.notify();
    }

    pub(crate) fn hosts_editor_open(&self) -> bool {
        self.hosts_editor.is_some()
    }

    fn close_hosts(&mut self, cx: &mut Context<Self>) {
        self.hosts_editor = None;
        cx.notify();
    }

    fn save_hosts(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.hosts_editor else {
            return;
        };
        if self.hosts_save.pending() {
            return;
        }
        // Mod+Enter leaves the box without the blur a click gives it.
        let mut hosts = editor.hosts.clone();
        let typed = editor.input.read(cx).value().trim().to_string();
        if !typed.is_empty() && !hosts.contains(&typed) {
            hosts.push(typed);
        }
        let sandbox = LaunchSandbox {
            network: "allowlist".into(),
            hosts,
            ..editor.saved.clone()
        };
        let task_id = editor.task_id.clone();
        self.hosts_save.run(
            cx,
            |this: &mut Self| &mut this.hosts_save,
            move |cx| update_sandbox(task_id, sandbox, cx),
            |(), this, cx| this.close_hosts(cx),
        );
        cx.notify();
    }

    pub(crate) fn hosts_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.hosts_editor.as_ref()?;
        let remove = cx.entity();
        let input = form_input("ade-sandbox-hosts-field", &editor.input)
            .label(t(cx, space::ADE_SANDBOX_HOSTS_ARIA, &[]))
            .unboxed();
        let tags = tags_input(
            "ade-sandbox-hosts-input",
            editor.hosts.iter().cloned(),
            input,
            t(cx, common::ACTION_DELETE_LABEL, &[]),
        )
        .on_remove(move |at, _, cx| {
            remove.update(cx, |this, cx| {
                if let Some(editor) = &mut this.hosts_editor
                    && at < editor.hosts.len()
                {
                    editor.hosts.remove(at);
                    cx.notify();
                }
            });
        });
        let error = self
            .hosts_save
            .error()
            .map(|error| field_error("ade-sandbox-hosts-error", error.to_string()));
        let hint = t(
            cx,
            space::ADE_SANDBOX_HOSTS_HINT,
            &[
                ("host", Arg::Text("example.com".to_string())),
                ("wildcard", Arg::Text("*.example.com".to_string())),
            ],
        );
        let body = column(Space::S4)
            .child(tags)
            .children(error)
            .child(kira_ui::controls::muted(hint));
        let label = t(cx, common::ACTION_SAVE_LABEL, &[]);
        let shell = framed(
            "ade-sandbox-hosts-dialog",
            t(cx, space::ADE_SANDBOX_HOSTS_TITLE, &[]),
            cx,
        )
        .size(DialogSize::Sm)
        .dirty(editor.hosts != editor.saved.hosts)
        .top(self.is_top(&self.hosts_layer, cx))
        .body(body);
        let shell = submit_footer_without_chip(
            shell,
            ("ade-sandbox-hosts-save", label, SubmitTone::Primary),
            true,
            self.hosts_save.pending(),
            |this: &mut Self, _, cx| this.save_hosts(cx),
            cx,
        );
        let shell = guarded(shell, |this, _, cx| this.close_hosts(cx), cx);
        let shell = submits(shell, |this, _, cx| this.save_hosts(cx), cx);
        Some(shell.into_any_element())
    }
}

fn update_sandbox<T>(
    task_id: String,
    sandbox: LaunchSandbox,
    cx: &mut Context<T>,
) -> impl Future<Output = Result<(), kira_query::client::CallError>> + use<T> {
    let args = UpdateTaskArgs {
        task_id,
        patch: TaskPatch {
            sandbox: Some(sandbox),
            ..TaskPatch::default()
        },
    };
    let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx);
    async move { call.await.map(drop) }
}

impl Launcher {
    fn terminal(&self, target: &Target, label: String) -> MenuItem {
        let entry = Entry::new(
            format!("ade-task-launch-terminal-{}", target.branch_id),
            label,
            "terminal-bash",
        )
        .disabled(target.terminal.is_some())
        .when_some(target.terminal.clone(), Entry::hint);
        let launcher = self.clone();
        let (repo, worktree, branch) = (
            target.code_repo_id.clone(),
            target.worktree.clone(),
            target.branch.clone(),
        );
        MenuItem::item(entry, move |cx| {
            launcher
                .view
                .update(cx, |this, cx| {
                    this.open_task_terminal(&launcher.task_id, &repo, &worktree, &branch, cx);
                })
                .ok();
        })
    }

    fn agent(&self, target: &Target, label: String, provider: &str) -> MenuItem {
        let id = if provider.is_empty() {
            format!("ade-task-launch-agent-{}", target.branch_id)
        } else {
            format!("ade-task-launch-agent-{provider}-{}", target.branch_id)
        };
        let entry = Entry::new(id, label, "robot")
            .disabled(target.agent.is_some())
            .when_some(target.agent.clone(), Entry::hint);
        let launcher = self.clone();
        let (branch, provider) = (target.branch_id.clone(), provider.to_string());
        MenuItem::item(entry, move |cx| {
            let Some(window) = cx.active_window() else {
                return;
            };
            let (launcher, branch, provider) = (launcher.clone(), branch.clone(), provider.clone());
            cx.defer(move |cx| {
                window
                    .update(cx, |_, window, cx| {
                        launcher
                            .view
                            .update(cx, |this, cx| {
                                this.gated_start(
                                    launcher.task_id.clone(),
                                    branch,
                                    provider,
                                    window,
                                    cx,
                                );
                            })
                            .ok();
                    })
                    .ok();
            });
        })
    }

    fn save(&self, sandbox: LaunchSandbox) -> impl Fn(&mut App) + 'static {
        let launcher = self.clone();
        move |cx| {
            launcher
                .view
                .update(cx, |this, cx| {
                    this.save_sandbox(launcher.task_id.clone(), sandbox.clone(), cx);
                })
                .ok();
        }
    }

    fn hosts(&self) -> impl Fn(&mut App) + 'static {
        let launcher = self.clone();
        move |cx| {
            let Some(window) = cx.active_window() else {
                return;
            };
            let launcher = launcher.clone();
            cx.defer(move |cx| {
                window
                    .update(cx, |_, window, cx| {
                        launcher
                            .view
                            .update(cx, |this, cx| {
                                this.edit_hosts(&launcher.task_id, window, cx);
                            })
                            .ok();
                    })
                    .ok();
            });
        }
    }

    /// The owner's one sandbox for the task: every agent session started later reads it.
    fn sandbox(&self, current: &LaunchSandbox, cx: &App) -> MenuItem {
        let off = current.access == "off";
        let needs = off.then(|| {
            SharedString::from(t(
                cx,
                space::ADE_TASK_LAUNCH_SANDBOX_NETWORK_NEEDS_ACCESS_HINT,
                &[],
            ))
        });
        let row = |id: String, label: String, detail: Option<String>, disabled: bool| {
            Entry::plain(id, label)
                .when_some(detail, Entry::detail)
                .disabled(disabled)
                .when_some(disabled.then(|| needs.clone()).flatten(), Entry::hint)
        };
        let option = |entry: Entry, value: &str, run: std::rc::Rc<dyn Fn(&mut App)>| {
            RadioRow::Option(Box::new(RadioOption {
                entry,
                value: Some(value.to_string().into()),
                rerun: false,
                run,
            }))
        };
        let access = [
            ("off", common::OFF_STATUS),
            ("read", space::ADE_TASK_LAUNCH_SANDBOX_READ_LABEL),
            ("write", space::ADE_TASK_LAUNCH_SANDBOX_WRITE_LABEL),
        ]
        .map(|(value, label)| {
            let next = LaunchSandbox {
                access: value.into(),
                ..current.clone()
            };
            option(
                row(
                    format!("ade-task-launch-sandbox-{value}"),
                    t(cx, label, &[]),
                    None,
                    false,
                ),
                value,
                std::rc::Rc::new(self.save(next)),
            )
        });
        let shown = current
            .hosts
            .iter()
            .take(HOSTS_SHOWN)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let detail = match current.hosts.len() {
            0 => None,
            len if len > HOSTS_SHOWN => Some(t(
                cx,
                space::ADE_TASK_LAUNCH_SANDBOX_HOSTS_MORE_LABEL,
                &[
                    ("hosts", Arg::Text(shown)),
                    ("count", Arg::Count((len - HOSTS_SHOWN) as i64)),
                ],
            )),
            _ => Some(shown),
        };
        let network = [
            ("on", space::ADE_TASK_LAUNCH_SANDBOX_NETWORK_ON_LABEL, None),
            (
                "off",
                space::ADE_TASK_LAUNCH_SANDBOX_NETWORK_OFF_LABEL,
                None,
            ),
            (
                "allowlist",
                space::ADE_TASK_LAUNCH_SANDBOX_NETWORK_ALLOWLIST_LABEL,
                detail,
            ),
        ]
        .map(|(value, label, detail)| {
            let run: std::rc::Rc<dyn Fn(&mut App)> =
                if value == "allowlist" && current.hosts.is_empty() {
                    std::rc::Rc::new(self.hosts())
                } else {
                    let next = LaunchSandbox {
                        network: value.into(),
                        ..current.clone()
                    };
                    std::rc::Rc::new(self.save(next))
                };
            option(
                row(
                    format!("ade-task-launch-sandbox-network-{value}"),
                    t(cx, label, &[]),
                    detail,
                    off,
                ),
                value,
                run,
            )
        });
        let mut harden = row(
            "ade-task-launch-sandbox-harden".to_string(),
            t(cx, space::ADE_TASK_LAUNCH_SANDBOX_HARDEN_LABEL, &[]),
            None,
            off,
        );
        harden.hint = None;
        let hardened = LaunchSandbox {
            harden: !current.harden,
            ..current.clone()
        };
        let edit = Entry::new(
            "ade-task-launch-sandbox-hosts",
            t(cx, space::ADE_TASK_LAUNCH_SANDBOX_EDIT_HOSTS_LABEL, &[]),
            "edit",
        )
        .disabled(off)
        .when_some(needs.clone(), Entry::hint);
        MenuItem::Submenu {
            entry: Entry::new(
                "ade-task-launch-sandbox",
                t(cx, space::ADE_TASK_LAUNCH_SANDBOX_LABEL, &[]),
                "shield",
            ),
            items: vec![
                MenuItem::Radio {
                    id: "ade-task-launch-sandbox-access".into(),
                    value: Some(current.access.clone().into()),
                    items: access.into(),
                },
                MenuItem::Separator,
                MenuItem::Checkbox {
                    entry: harden,
                    checked: current.harden,
                    keep_open: false,
                    run: std::rc::Rc::new(self.save(hardened)),
                },
                MenuItem::Separator,
                MenuItem::Label(t(cx, common::FIELD_NETWORK_LABEL, &[]).into()),
                MenuItem::Radio {
                    id: "ade-task-launch-sandbox-network".into(),
                    value: Some(current.network.clone().into()),
                    items: network.into(),
                },
                MenuItem::item(edit, self.hosts()),
            ],
        }
    }
}
