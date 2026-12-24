//! The task and branch context menus, and the writes their items send.

use kira_core::view::toasts::toast_error;
use std::future::IntoFuture;
use std::rc::Rc;

use gpui::{App, ClipboardItem, Context, Entity, Pixels, Point, SharedString, Window, WindowId};
use kira_ade_state::board::calendar::{Calendar, LATER};
use kira_ade_state::board::drop::shift_args;
use kira_ade_state::board::shelf::{Shelf, shelf_ids, shelf_of};
use kira_core::actions::{Actions, RunAutomation};
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::external;
use kira_core::scripts::CustomScripts;
use kira_core::settings::SettingsStore;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::adewire::{
    AddTaskRepoArgs, Board, Repo, ShelveTaskArgs, Task, TaskPatch, UpdateTaskArgs,
};
use kira_wire::bridge::{self, AdeTaskFileArgs};

use super::PlanView;
use super::model::{self, Card};
use crate::panel::PanelTab;
use kira_ade_state::board::rebase::RowAction;

pub(super) fn entry(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Entry {
    Entry {
        id: id.into(),
        label: label.into(),
        ..Entry::default()
    }
}

type Run = Box<dyn Fn(&mut PlanView, WindowId, &mut Context<PlanView>)>;

/// A menu item with its own action.
pub(super) fn plain(
    id: impl Into<SharedString>,
    label: &str,
    run: impl Fn(&mut gpui::App) + 'static,
) -> MenuItem {
    MenuItem::item(entry(id, label.to_string()), run)
}

/// [`plain`], greyed out unless `enabled`.
pub(super) fn choice(
    id: impl Into<SharedString>,
    label: &str,
    enabled: bool,
    run: impl Fn(&mut gpui::App) + 'static,
) -> MenuItem {
    let mut entry = entry(id, label.to_string());
    entry.disabled = !enabled;
    MenuItem::item(entry, run)
}

/// An item whose action runs on the view.
pub(super) fn item(
    view: &Entity<PlanView>,
    window: WindowId,
    entry: Entry,
    run: impl Fn(&mut PlanView, WindowId, &mut Context<PlanView>) + 'static,
) -> MenuItem {
    let view = view.clone();
    let run: Run = Box::new(run);
    MenuItem::item(entry, move |cx| {
        view.update(cx, |this, cx| run(this, window, cx));
    })
}

/// An item whose action needs the window itself, to open a dialog. It runs once the menu is gone.
pub(crate) fn windowed(
    view: &Entity<PlanView>,
    entry: Entry,
    run: impl Fn(&mut PlanView, &mut Window, &mut Context<PlanView>) + 'static,
) -> MenuItem {
    let (view, run) = (view.clone(), Rc::new(run));
    MenuItem::item(entry, move |cx| {
        let (view, run) = (view.clone(), run.clone());
        cx.defer(move |cx| {
            let handle = view.read(cx).window;
            // A window closed meanwhile has no dialog to open.
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |this, cx| run(this, window, cx));
                })
                .ok();
        });
    })
}

fn radio(
    view: &Entity<PlanView>,
    window: WindowId,
    entry: Entry,
    run: impl Fn(&mut PlanView, WindowId, &mut Context<PlanView>) + 'static,
) -> RadioRow {
    let value = entry.id.clone();
    let view = view.clone();
    RadioRow::Option(Box::new(RadioOption {
        entry,
        value: Some(value),
        rerun: false,
        run: std::rc::Rc::new(move |cx: &mut App| {
            view.update(cx, |this, cx| run(this, window, cx));
        }),
    }))
}

/// A menu action whose write takes its arguments from the board as it is when pressed.
fn from_board<T: 'static, E: 'static, C>(
    text: fn(&E) -> String,
    build: impl Fn(&Board, &Context<PlanView>) -> C + 'static,
) -> impl Fn(&mut PlanView, WindowId, &mut Context<PlanView>) + 'static
where
    C: IntoFuture<Output = Result<T, E>, IntoFuture: 'static> + 'static,
{
    move |this, window, cx| {
        let Some(board) = this.board(cx) else { return };
        let call = build(&board, cx);
        this.send(call, text, window, cx);
    }
}

fn submenu(id: &'static str, label: String, items: Vec<MenuItem>) -> MenuItem {
    MenuItem::Submenu {
        entry: entry(id, label),
        items,
    }
}

/// The scripts of the run files; picking one runs it for the task.
fn automation_menu(to: &Target, cx: &App) -> MenuItem {
    let scripts = Shared::<CustomScripts>::try_get(cx);
    let mut items: Vec<MenuItem> = scripts
        .iter()
        .flat_map(|store| store.read(cx).scripts())
        .map(|script| {
            let (script_id, task_id) = (script.id.clone(), to.task.id.clone());
            let entry = Entry {
                icon: (script.kind == "smart").then(|| "sparkle".into()),
                ..entry(format!("ade-automation-{}", script.id), script.name.clone())
            };
            windowed(to.view, entry, move |_, window, cx| {
                let run = RunAutomation {
                    script_id: script_id.clone(),
                    task_id: task_id.clone(),
                    branch_id: String::new(),
                };
                Actions::run(run, window.window_handle(), cx);
            })
        })
        .collect();
    if items.is_empty() {
        let label = t(cx, space::ADE_AUTOMATION_NONE_EMPTY, &[]);
        items.push(choice("ade-automation-none", &label, false, |_| {}));
    }
    let label = t(cx, space::ADE_BOARD_TASK_MENU_RUN_AUTOMATION_LABEL, &[]);
    submenu("ade-task-automation", label, items)
}

/// The patch that changes nothing; spread the fields to write over it.
fn patch() -> TaskPatch {
    TaskPatch::default()
}

/// What the menu of one task is built from.
struct Target<'a> {
    view: &'a Entity<PlanView>,
    window: WindowId,
    board: &'a Board,
    task: &'a Task,
    card: &'a Card,
    day: i64,
}

impl PlanView {
    /// Runs `call`; a refusal is a toast.
    pub(super) fn send<T: 'static, E: 'static>(
        &self,
        call: impl IntoFuture<Output = Result<T, E>, IntoFuture: 'static> + 'static,
        text: fn(&E) -> String,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            if let Err(error) = call.await {
                this.update(cx, |_, cx| {
                    toast_error(window, text(&error), cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn update_task(
        &self,
        task_id: &str,
        patch: TaskPatch,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let args = UpdateTaskArgs {
            task_id: task_id.to_string(),
            patch,
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx);
        self.send(call, error_text, window, cx);
    }

    fn copy(value: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(value));
    }

    pub(crate) fn open_card_menu(
        &mut self,
        task_id: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(model) = self.model(cx) else { return };
        let Some(board) = self.board(cx) else { return };
        let Some((day, card)) = model.card(task_id) else {
            return;
        };
        let Some(task) = board.tasks.iter().find(|t| t.id == task_id) else {
            return;
        };
        self.selected = Some(task_id.to_string());
        self.menu_at = at;
        let view = cx.entity();
        let target = Target {
            view: &view,
            window: window.window_handle().window_id(),
            board: &board,
            task,
            card,
            day,
        };
        let items = self.card_items(&target, &model.today, cx);
        open_menu(window, at, items, cx);
        cx.notify();
    }

    fn card_items(&self, to: &Target, today: &str, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let (view, window, task) = (to.view, to.window, to.task);
        let id = task.id.clone();
        let mut out = vec![MenuItem::Label(to.card.title.clone().into())];
        out.extend(self.launch_items(to, cx));

        let task_id = id.clone();
        out.push(item(
            view,
            window,
            entry("ade-task-rename", t(cx, common::ACTION_RENAME_LABEL, &[])),
            move |this, _, cx| this.begin_rename(task_id.clone(), cx),
        ));
        let task_id = id.clone();
        out.push(item(
            view,
            window,
            entry(
                "ade-task-estimate",
                t(cx, space::ADE_BOARD_TASK_MENU_ESTIMATE_LABEL, &[]),
            ),
            move |this, _, cx| {
                this.pending_estimate = Some(task_id.clone());
                cx.notify();
            },
        ));
        let task_id = id.clone();
        let done = !task.done;
        let label = if task.done {
            common::ACTION_REOPEN_LABEL
        } else {
            common::ACTION_MARK_DONE_LABEL
        };
        out.push(item(
            view,
            window,
            entry("ade-task-done", t(cx, label, &[])),
            move |this, window, cx| {
                let patch = TaskPatch {
                    done: Some(done),
                    ..patch()
                };
                this.update_task(&task_id, patch, window, cx);
            },
        ));
        out.extend(self.add_repo_menu(to, cx));
        out.push(MenuItem::Separator);
        out.extend(self.session_entries(to, cx));
        out.push(automation_menu(to, cx));
        out.push(self.plan_menu(to, today, cx));
        out.push(self.kind_menu(to, cx));
        let provider = to
            .task
            .host_link
            .as_ref()
            .map_or("", |l| l.provider.as_str());
        out.extend(link_items(to, self.host_label(provider, cx), cx));
        out.push(self.copy_menu(to, cx));
        out.push(MenuItem::Separator);
        out.push(self.shelve_item(to, cx));
        let task_id = id.clone();
        let title = to.card.title.clone();
        let mut archive = windowed(
            view,
            entry("ade-task-archive", t(cx, space::COMMON_ARCHIVE_LABEL, &[])),
            move |this, window, cx| {
                this.request_archive(task_id.clone(), title.clone(), true, window, cx);
            },
        );
        if let MenuItem::Item { danger, .. } = &mut archive {
            *danger = true;
        }
        out.push(archive);
        out
    }

    /// The running agents to jump to, then the task's Sessions tab.
    fn session_entries(&self, to: &Target, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let running: Vec<MenuItem> = self
            .sessions(cx)
            .iter()
            .filter(|s| s.task_id == to.task.id && s.state == "running" && s.mode == "tui")
            .map(|session| {
                let (task_id, session_id) = (to.task.id.clone(), session.id.clone());
                let label = self.tab_name(session, cx);
                item(
                    to.view,
                    to.window,
                    entry(format!("ade-task-open-session-{session_id}"), label),
                    move |this, _, cx| {
                        this.open_sessions(&task_id, cx);
                        this.panel.show_session(&task_id, &session_id);
                    },
                )
            })
            .collect();
        let mut out = Vec::new();
        if !running.is_empty() {
            let label = t(cx, space::ADE_BOARD_TASK_MENU_OPEN_SESSION_LABEL, &[]);
            out.push(submenu("ade-task-open-session", label, running));
        }
        let task_id = to.task.id.clone();
        let label = t(cx, space::ADE_BOARD_TASK_MENU_SHOW_SESSIONS_LABEL, &[]);
        out.push(item(
            to.view,
            to.window,
            entry("ade-task-sessions", label),
            move |this, _, cx| this.open_sessions(&task_id, cx),
        ));
        out
    }

    /// Selects the task on its Sessions tab.
    pub(crate) fn open_sessions(&mut self, task_id: &str, cx: &mut Context<Self>) {
        self.selected = Some(task_id.to_string());
        self.pick_tab(task_id, PanelTab::Sessions, cx);
    }

    /// Reveal and Open in VS Code per branch worktree; one with none targets the repo main.
    fn launch_items(&self, to: &Target, cx: &App) -> Vec<MenuItem> {
        let Some(launchers) = self
            .queries
            .as_ref()
            .and_then(|q| q.launchers.state(cx).data)
        else {
            return Vec::new();
        };
        let targets = branch_targets(to.card, to.board, cx);
        let entry_of = |id: &'static str, label: String, icon: &'static str, editor: bool| {
            let task = to.task.id.clone();
            let send = move |branch: String| {
                let task_id = task.clone();
                move |this: &mut PlanView, window: WindowId, cx: &mut Context<PlanView>| {
                    let args = AdeTaskFileArgs {
                        branch_id: branch.clone(),
                        ..AdeTaskFileArgs::default()
                    };
                    let method = if editor {
                        bridge::ADE_TASK_SERVICE_TASK_FILE_OPEN_IN_EDITOR
                    } else {
                        bridge::ADE_TASK_SERVICE_TASK_FILE_REVEAL
                    };
                    let call = client::call(method, (args,), cx);
                    this.run_for_task(Some(task_id.clone()), call, window, cx);
                }
            };
            let with_icon = |id: SharedString, label: SharedString| Entry {
                icon: Some(icon.into()),
                ..entry(id, label)
            };
            match targets.as_slice() {
                [] => None,
                [(branch, _)] => Some(item(
                    to.view,
                    to.window,
                    with_icon(id.into(), label.into()),
                    send(branch.clone()),
                )),
                many => {
                    let items = many
                        .iter()
                        .map(|(branch, name)| {
                            item(
                                to.view,
                                to.window,
                                with_icon(format!("{id}-{branch}").into(), name.clone().into()),
                                send(branch.clone()),
                            )
                        })
                        .collect();
                    Some(submenu(id, label, items))
                }
            }
        };
        let mut out = Vec::new();
        let reveal = match launchers.reveal.as_str() {
            "finder" => Some(space::ADE_FILES_REVEAL_FINDER_LABEL),
            "explorer" => Some(space::ADE_FILES_REVEAL_EXPLORER_LABEL),
            "" | "none" => None,
            _ => Some(space::ADE_FILES_REVEAL_FILE_MANAGER_LABEL),
        };
        if let Some(label) = reveal {
            let label = t(cx, label, &[]);
            out.extend(entry_of("ade-task-reveal", label, "folder-opened", false));
        }
        if launchers.editor {
            let label = t(cx, space::ADE_FILES_OPEN_IN_EDITOR_LABEL, &[]);
            out.extend(entry_of("ade-task-open-editor", label, "code", true));
        }
        out
    }

    fn add_repo_menu(&self, to: &Target, cx: &App) -> Option<MenuItem> {
        let taken: Vec<&str> = to
            .board
            .branches
            .iter()
            .filter(|b| b.task_id == to.task.id && b.name.is_empty())
            .map(|b| b.code_repo_id.as_str())
            .collect();
        let repos = self.queries.as_ref()?.repos.state(cx).data?;
        let items: Vec<MenuItem> = repos
            .repos
            .iter()
            .filter(|r| !taken.contains(&r.code_repo_id.as_str()))
            .map(|repo: &Repo| {
                let task_id = to.task.id.clone();
                let code_repo_id = repo.code_repo_id.clone();
                let label = model::repo_label(&repos.repos, &repo.code_repo_id);
                item(
                    to.view,
                    to.window,
                    entry(format!("ade-task-add-repo-{code_repo_id}"), label),
                    move |this, window, cx| {
                        let args = AddTaskRepoArgs {
                            task_id: task_id.clone(),
                            code_repo_id: code_repo_id.clone(),
                            base: None,
                        };
                        let call =
                            client::call(bridge::ADE_TASK_SERVICE_ADD_TASK_REPO, (args,), cx);
                        this.send(call, error_text, window, cx);
                    },
                )
            })
            .collect();
        (!items.is_empty()).then(|| {
            let label = t(cx, space::ADE_TASK_TAB_ADD_REPO_OPTION, &[]);
            submenu("ade-task-add-repo", label, items)
        })
    }

    fn plan_menu(&self, to: &Target, today: &str, cx: &App) -> MenuItem {
        let calendar = Calendar::new(today, &SettingsStore::get(cx).ade);
        let later = shelf_of(to.board, &to.task.id) == Shelf::Later;
        let here = |day: i64| {
            if day == LATER { later } else { to.day == day }
        };
        let days = [
            (
                "ade-task-plan-today",
                space::ADE_BOARD_TASK_MENU_MOVE_TODAY_LABEL,
                0,
            ),
            (
                "ade-task-plan-next",
                space::ADE_BOARD_TASK_MENU_MOVE_NEXT_WORK_DAY_LABEL,
                calendar.next_work(0),
            ),
            (
                "ade-task-plan-later",
                space::ADE_BOARD_TASK_MENU_MOVE_LATER_LABEL,
                LATER,
            ),
        ];
        let value = days
            .iter()
            .find(|(_, _, day)| here(*day))
            .map(|(id, _, _)| SharedString::from(*id));
        let options = days
            .into_iter()
            .map(|(id, label, day)| {
                let task_id = to.task.id.clone();
                let today = today.to_string();
                radio(
                    to.view,
                    to.window,
                    entry(id, t(cx, label, &[])),
                    from_board(error_text, move |board, cx| {
                        let args =
                            shift_args(&board.plan, &today, std::slice::from_ref(&task_id), day);
                        client::call(bridge::ADE_TASK_SERVICE_SET_PLAN, (args,), cx)
                    }),
                )
            })
            .collect();
        let label = t(cx, space::COMMON_PLAN_LABEL, &[]);
        let group = MenuItem::Radio {
            id: "ade-task-plan-radio".into(),
            value,
            items: options,
        };
        submenu("ade-task-plan", label, vec![group])
    }

    fn kind_menu(&self, to: &Target, cx: &App) -> MenuItem {
        let kind = to.task.kind.as_str();
        let current = match kind {
            "review" => "ade-task-kind-review",
            "parked" => "ade-task-kind-parked",
            _ => "ade-task-kind-task",
        };
        let mut task_row = entry("ade-task-kind-task", t(cx, common::TASK_LABEL, &[]));
        if kind == "review" {
            let owner = if to.task.owner.is_empty() {
                t(cx, space::ADE_TASK_PANEL_SOMEONE_LABEL, &[])
            } else {
                to.task.owner.clone()
            };
            let hint = t(
                cx,
                space::ADE_BOARD_TASK_MENU_MAKE_TASK_TOOLTIP,
                &[("owner", Arg::Text(owner))],
            );
            task_row.hint = Some(hint.into());
        }
        let rows = [
            (task_row, "task"),
            (
                entry("ade-task-kind-review", t(cx, common::REVIEW_LABEL, &[])),
                "review",
            ),
            (
                entry(
                    "ade-task-kind-parked",
                    t(cx, space::ADE_BOARD_NO_TRACKING_LABEL, &[]),
                ),
                "parked",
            ),
        ];
        let options = rows
            .into_iter()
            .map(|(row, to_kind)| {
                let task_id = to.task.id.clone();
                radio(to.view, to.window, row, move |this, window, cx| {
                    let patch = TaskPatch {
                        kind: Some(to_kind.to_string()),
                        ..patch()
                    };
                    this.update_task(&task_id, patch, window, cx);
                })
            })
            .collect();
        let group = MenuItem::Radio {
            id: "ade-task-kind-radio".into(),
            value: Some(current.into()),
            items: options,
        };
        submenu(
            "ade-task-kind",
            t(cx, common::FIELD_KIND_LABEL, &[]),
            vec![group],
        )
    }

    /// The provider's name; with none the repos know, every host they are on.
    fn host_label(&self, provider: &str, cx: &App) -> String {
        let requests = self
            .queries
            .as_ref()
            .and_then(|q| q.change_requests.state(cx).data);
        let hosts = requests
            .iter()
            .flat_map(|r| r.repos.iter().filter_map(|r| r.host.as_ref()));
        let mut labels: Vec<&str> = Vec::new();
        for host in hosts {
            if host.id == provider {
                return host.label.clone();
            }
            if !labels.contains(&host.label.as_str()) {
                labels.push(&host.label);
            }
        }
        if labels.is_empty() {
            return t(cx, common::GIT_HOST_LABEL, &[]);
        }
        labels.join(" or ")
    }

    fn copy_menu(&self, to: &Target, cx: &App) -> MenuItem {
        let mut copies: Vec<(&'static str, _, String)> = Vec::new();
        if !to.card.title.is_empty() {
            copies.push((
                "ade-task-copy-title",
                common::FIELD_TITLE_LABEL,
                to.card.title.clone(),
            ));
        }
        copies.push((
            "ade-task-copy-id",
            space::ADE_BOARD_TASK_MENU_TASK_ID_LABEL,
            to.task.id.clone(),
        ));
        if let Some(jira) = &to.task.jira {
            copies.push((
                "ade-task-copy-jira",
                space::ADE_BOARD_TASK_MENU_JIRA_LINK_LABEL,
                jira.url.clone(),
            ));
        }
        let names: Vec<String> = to
            .card
            .rows
            .iter()
            .filter_map(|row| to.board.branches.iter().find(|b| b.id == row.id))
            .filter(|b| b.kind == "mine" && !b.name.is_empty())
            .map(|b| b.name.clone())
            .collect();
        if !names.is_empty() {
            copies.push((
                "ade-task-copy-branches",
                space::ADE_BOARD_TASK_MENU_BRANCH_NAMES_LABEL,
                names.join("\n"),
            ));
        }
        let latest = self
            .queries
            .as_ref()
            .and_then(|q| q.sessions.state(cx).data)
            .and_then(|r| {
                r.sessions
                    .iter()
                    .filter(|s| s.task_id == to.task.id && !s.agent_session_id.is_empty())
                    .max_by_key(|s| s.last_active_at)
                    .map(|s| s.agent_session_id.clone())
            });
        if let Some(latest) = latest {
            copies.push((
                "ade-task-copy-session",
                space::ADE_BOARD_TASK_MENU_LATEST_SESSION_ID_LABEL,
                latest,
            ));
        }
        let agent = self.agent_label(cx);
        let items = copies
            .into_iter()
            .map(|(id, label, value)| {
                item(
                    to.view,
                    to.window,
                    entry(id, t(cx, label, &[("agent", Arg::Text(agent.clone()))])),
                    move |_, _, cx| Self::copy(value.clone(), cx),
                )
            })
            .collect();
        submenu(
            "ade-task-copy",
            t(cx, common::ACTION_COPY_LABEL, &[]),
            items,
        )
    }

    fn shelve_item(&self, to: &Target, cx: &App) -> MenuItem {
        let backlog = shelf_of(to.board, &to.task.id) == Shelf::Backlog;
        let (id, label, shelf) = if backlog {
            (
                "ade-task-later",
                space::ADE_BOARD_TASK_MENU_MOVE_LATER_LABEL,
                Shelf::Later,
            )
        } else {
            (
                "ade-task-backlog",
                space::ADE_BOARD_TASK_MENU_MOVE_BACKLOG_LABEL,
                Shelf::Backlog,
            )
        };
        let task_id = to.task.id.clone();
        item(
            to.view,
            to.window,
            entry(id, t(cx, label, &[])),
            from_board(error_text, move |board, cx| {
                let before_id = shelf_ids(board, shelf).first().cloned();
                let args = ShelveTaskArgs {
                    task_id: task_id.clone(),
                    shelf: shelf.name().to_string(),
                    before_id: before_id.unwrap_or_default(),
                };
                client::call(bridge::ADE_TASK_SERVICE_SHELVE_TASK, (args,), cx)
            }),
        )
    }

    pub(super) fn open_row_menu(
        &mut self,
        branch_id: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(model) = self.model(cx) else { return };
        let Some((_, row)) = model.row(branch_id) else {
            return;
        };
        let view = cx.entity();
        let id = window.window_handle().window_id();
        let title = t(
            cx,
            space::ADE_PLAN_BRANCH_ROW_MENU_TITLE_LABEL,
            &[
                ("name", Arg::Text(row.name.clone())),
                ("repo", Arg::Text(row.repo.clone())),
            ],
        );
        let mut items = vec![MenuItem::Label(title.into())];
        if let Some((disabled, tip)) = &row.review {
            let branch = row.id.clone();
            let mut review = entry(
                "ade-review-code",
                t(cx, space::ADE_BOARD_TASK_MENU_REVIEW_CODE_LABEL, &[]),
            );
            review.disabled = *disabled;
            review.hint = Some(
                tip.iter()
                    .map(|(_, words)| words.as_str())
                    .collect::<String>()
                    .into(),
            );
            review.card = Some(super::tip::review_card(String::new(), tip.clone()));
            items.push(windowed(&view, review, move |this, window, cx| {
                this.open_review(&branch, window, cx);
            }));
        }
        if !row.branch_url.is_empty() {
            let url = row.branch_url.clone();
            items.push(item(
                &view,
                id,
                entry(
                    "ade-branch-open-page",
                    t(cx, space::ADE_PLAN_BRANCH_ROW_OPEN_BRANCH_PAGE_LABEL, &[]),
                ),
                move |_, _, cx| {
                    external::open_url(&url, cx);
                },
            ));
            let url = row.branch_url.clone();
            items.push(item(
                &view,
                id,
                entry(
                    "ade-branch-copy-link",
                    t(cx, space::ADE_BRANCH_COPY_LINK_TOOLTIP, &[]),
                ),
                move |_, _, cx| Self::copy(url.clone(), cx),
            ));
        }
        if let Some((url, label)) = row.request_link() {
            let url = url.to_string();
            let label = t(
                cx,
                space::ADE_LINK_COPY_TOOLTIP,
                &[("label", Arg::Text(label.to_string()))],
            );
            items.push(item(
                &view,
                id,
                entry("ade-branch-copy-pr-link", label),
                move |_, _, cx| Self::copy(url.clone(), cx),
            ));
        }
        if let Some(fixes) = &row.fixes {
            items.extend(self.fix_menu(&row.id, fixes, cx));
        }
        for action in row.overflow().iter().filter(|a| **a == RowAction::Start) {
            let (branch, action) = (row.id.clone(), action.clone());
            let label = t(cx, common::ACTION_START_LABEL, &[]);
            items.push(windowed(
                &view,
                entry("ade-row-action-start", label),
                move |this, window, cx| this.row_action(&branch, &action, window, cx),
            ));
        }
        open_menu(window, at, items, cx);
    }
}

/// Each branch row's worktree as a pick names it; one with none targets the repo main.
pub(crate) fn branch_targets(card: &Card, board: &Board, cx: &App) -> Vec<(String, String)> {
    card.rows
        .iter()
        .map(|row| {
            let branch = board.branches.iter().find(|b| b.id == row.id);
            let label = if branch.is_some_and(|b| b.worktree.is_empty()) {
                t(
                    cx,
                    space::ADE_FILES_TARGET_MAIN_LABEL,
                    &[("repo", Arg::Text(row.repo.clone()))],
                )
            } else {
                t(
                    cx,
                    common::DOT_PAIR_LABEL,
                    &[
                        ("first", Arg::Text(row.repo.clone())),
                        ("second", Arg::Text(row.name.clone())),
                    ],
                )
            };
            (row.id.clone(), label)
        })
        .collect()
}

fn link_items(to: &Target, host: String, cx: &App) -> Vec<MenuItem> {
    let mut out = Vec::new();
    let mut links = Vec::new();
    if let Some(jira) = &to.task.jira {
        links.push((
            "ade-task-jira",
            t(cx, space::ADE_BOARD_TASK_MENU_OPEN_JIRA_LABEL, &[]),
            jira.url.clone(),
        ));
    }
    if !to.task.host_url.is_empty() {
        let label = t(
            cx,
            space::ADE_BOARD_TASK_MENU_OPEN_HOST_LABEL,
            &[("label", Arg::Text(host))],
        );
        links.push(("ade-task-host", label, to.task.host_url.clone()));
    }
    if !links.is_empty() {
        out.push(MenuItem::Separator);
    }
    for (id, label, url) in links {
        out.push(item(
            to.view,
            to.window,
            entry(id, label),
            move |_, _, cx| {
                external::open_url(&url, cx);
            },
        ));
    }
    out
}
