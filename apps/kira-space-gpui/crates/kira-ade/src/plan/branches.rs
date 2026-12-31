//! The task panel's branches: the rows with their menu and form, the change request line, and the
//! buttons that add a repo or a branch.

use kira_ui::column;
use kira_ui::controls::{LinkLook, Press, Tone, error_alert, link_words, subtle, toned};
use kira_ui::controls::{icon_button, tool_button};
use kira_ui::forms::section_heading;
use kira_ui::scale::{Extent, Height, IconSize, Space, Width};
use kira_ui::style::KiraStyle as _;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, SharedString, Styled as _, Subscription, Window, div,
};
use kira_ade_state::task_sessions::{TaskSessionState, lead_session_of, task_sessions_of};
use kira_core::behaviour::action::AsyncAction;
use kira_core::external;
use kira_core::hosts::pane_notice;
use kira_core::text::t;
use kira_core::view::overlays::open_named_menu;
use kira_core::view::toasts::toast_error;
use kira_git_state::ref_name::{RefNameError, validate_ref_name};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{
    client,
    client::Keep,
    error::error_text,
    key::{Key, Prefix},
    query::Query,
};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark;
use kira_ui::overlay::float::Draft;
use kira_ui::overlay::popover::point_popover;
use kira_ui::overlay::{DelayedTooltip as _, tooltip::tooltip};
use kira_ui::picker::{combobox, picker_popover, project_options, project_picker};
use kira_wire::adewire::{
    AddTaskRepoArgs, Branch, CandidateBranchesArgs, CandidateBranchesResult, RemoveTaskRowArgs,
    SetBranchTempArgs, SetTaskBranchArgs, UpdateTaskRepoArgs,
};
use kira_wire::bridge;

use super::PlanView;
use super::add::{candidate_options, combobox_labels, watched};
use super::fold::FoldToggle;
use super::menu::item;
use super::model::{Card, more_label};
use super::row::{self, BranchLine};
use crate::ops::OpKind;
use crate::plan::said::sessions_button;

use kira_core::dialogs::context_menu::{Entry, MenuItem};

#[derive(Default)]
pub(crate) struct Branches {
    /// Tasks whose folded rows are open in the panel.
    unfolded: HashSet<String>,
    adding_repo: AsyncAction,
    saving_repo: AsyncAction,
    form: Option<BranchForm>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FormMode {
    Branch,
    Repo,
}

/// The popover that names a row's branch, or swaps the repo of a row without one.
struct BranchForm {
    branch_id: String,
    at: Point<Pixels>,
    mode: FormMode,
    listing: Option<(Query<CandidateBranchesResult>, Subscription)>,
    /// The pick a dirty row holds until its changes are discarded: name, and whether it exists.
    held: Option<(String, bool)>,
}

impl PlanView {
    pub(crate) fn main_branches(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let task_id = card.task_id.clone();
        let open = self.panel.branches.unfolded.contains(&task_id);
        let shown = card.rows.iter().filter(|r| open || !r.folded);
        let base = shown.clone().map(|r| r.depth).min().unwrap_or_default();
        // Rows of one repository stay together, in the order the repositories first appear.
        let mut groups: Vec<(&str, Vec<&BranchLine>)> = Vec::new();
        for row in shown {
            match groups.iter_mut().find(|g| g.0 == row.code_repo_id) {
                Some(group) => group.1.push(row),
                None => groups.push((&row.code_repo_id, vec![row])),
            }
        }
        let items: Vec<AnyElement> = groups
            .into_iter()
            .flat_map(|g| g.1)
            .map(|row| {
                let item = self.branch_item(row, row.depth - base, cx);
                let ops = self.host_ops(&card.host_id, &row.code_repo_id, &row.name, cx);
                kira_ui::column(Space::S0)
                    .child(item)
                    .children(ops)
                    .into_any_element()
            })
            .collect();
        let notice = (!card.host_id.is_empty()).then(|| pane_notice(&card.host_id, cx));
        let fold = (card.hidden_rows > 0).then(|| {
            let view = cx.entity();
            let label = if open {
                t(cx, common::ACTION_SHOW_LESS_LABEL, &[])
            } else {
                more_label(card.hidden_rows, cx)
            };
            let id = task_id.clone();
            FoldToggle::new(format!("panel-{task_id}"), open, label, move |_, cx| {
                view.update(cx, |this, cx| {
                    if !this.panel.branches.unfolded.remove(&id) {
                        this.panel.branches.unfolded.insert(id.clone());
                    }
                    cx.notify();
                });
            })
        });
        kira_ui::column(Space::S0)
            .child(self.branch_heading(card, cx))
            .children(notice)
            .child(kira_ui::column(Space::S3).children(items))
            .children(fold)
            .into_any_element()
    }

    fn branch_heading(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let projects = self.repo_projects(&card.task_id, cx);
        let add_repo = (!projects.is_empty()).then(|| {
            let options = project_options(&projects);
            let labels = combobox_labels(cx);
            let view = cx.entity();
            let task_id = card.task_id.clone();
            let label = t(cx, space::ADE_TASK_TAB_ADD_REPO_OPTION, &[]);
            picker_popover("ade-add-repo", label.clone(), move |_, _| {
                let (view, task_id) = (view.clone(), task_id.clone());
                project_picker("ade-add-repo", options.clone(), labels.clone())
                    .placeholder(label.clone())
                    .on_select(move |value, _, cx| {
                        let repo = value.to_string();
                        view.update(cx, |this, cx| this.add_repo_to(task_id.clone(), repo, cx));
                    })
            })
            .body_height(Extent::H60)
            .icon("repo")
            .icon_only()
        });
        let view = cx.entity();
        let (task_id, title) = (card.task_id.clone(), card.title.clone());
        let label = t(cx, space::ADE_TASK_TAB_ADD_BRANCH_LABEL, &[]);
        let add_branch = tool_button("ade-add-branch", "add", label)
            .size(ButtonSize::IconDense)
            .on_press_at(move |bounds, window, cx| {
                let at = bounds.bottom_left();
                let attach = Some((task_id.clone(), title.clone()));
                view.update(cx, |this, cx| this.open_add(at, attach, window, cx));
            });
        let adding = self.panel.branches.adding_repo.error();
        let error = error_alert("ade-task-error", adding.map(ToString::to_string));
        let heading = section_heading(t(cx, common::MODULE_BRANCHES_LABEL, &[])).flush();
        let heading = if card.rows.is_empty() {
            heading
        } else {
            heading.count(card.rows.len())
        };
        kira_ui::column(Space::S0)
            .child(
                add_repo
                    .into_iter()
                    .fold(heading, |heading, add| heading.action(add))
                    .action(add_branch),
            )
            .children(error)
            .into_any_element()
    }

    fn add_repo_to(&mut self, task_id: String, code_repo_id: String, cx: &mut Context<Self>) {
        let args = AddTaskRepoArgs {
            task_id,
            code_repo_id,
            base: None,
        };
        self.panel.branches.adding_repo.run(
            cx,
            |this: &mut Self| &mut this.panel.branches.adding_repo,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ADD_TASK_REPO, (args,), cx);
                async move { call.await }
            },
            |_, _, _| {},
        );
        cx.notify();
    }

    /// The glyph of the agent sessions working on the branch; nothing on a review task.
    fn branch_sessions(&self, row: &BranchLine, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut mine = self.sessions(cx);
        mine.retain(|s| s.branch_id == row.id);
        let found = task_sessions_of(&mine);
        if found.state == TaskSessionState::None {
            return None;
        }
        let task_id = mine.first()?.task_id.clone();
        let review = self
            .board(cx)?
            .tasks
            .iter()
            .any(|t| t.id == task_id && t.kind == "review");
        if review {
            return None;
        }
        let lead = lead_session_of(&mine).to_string();
        let view = cx.entity();
        let button = sessions_button(
            "ade-branch-sessions",
            &row.id,
            found,
            !lead.is_empty(),
            IconSize::Xs,
            cx,
        )
        .on_press(move |_, cx| {
            view.update(cx, |this, cx| {
                this.panel.reveal_session(&task_id, &lead, cx);
                cx.notify();
            });
        });
        let id = SharedString::from(format!("ade-branch-sessions-{}", row.id));
        Some(div().id(id).child(button).into_any_element())
    }

    /// A row with its missing note, setup block and change request line.
    fn branch_item(&self, row: &BranchLine, level: usize, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let menu = kira_ui::row(Space::S2)
            .flex_none()
            .children(self.branch_sessions(row, cx))
            .child(branch_menu_button(row, &view, cx))
            .into_any_element();
        let focus = self.focus_mark(format!("panel-row:{}", row.id), cx);
        let line = row::draw_panel(row, level, menu, focus, &view, cx).into_any_element();
        let indent = row::panel_indent(level);
        let missing = row.missing.then(|| {
            let args = [("branch", Arg::Text(row.name.clone()))];
            let note = t(cx, space::ADE_BRANCH_CHECKOUT_MISSING_LABEL, &args);
            let body = kira_ui::row(Space::S2)
                .min_h(Height::Row.px())
                .pl(indent)
                .child(row::panel_lead(div()))
                .child(toned(Tone::Warn, note));
            mark("ade-task-branch-missing", body)
                .data("slot", "ade-row")
                .data("depth", row.depth.to_string())
                .data("branch-id", row.id.clone())
        });
        let setup = self.panel.setups.get(&row.id).cloned();
        let request = row.pr.as_ref().map(|pr| {
            let url = pr.url.clone();
            let id = SharedString::from(format!("ade-task-branch-pr-link-{}", row.id));
            let focus = self.stop(format!("pr-link:{}", row.id), cx);
            let open: Press = Rc::new(move |_, cx| {
                external::open_url(&url, cx);
            });
            let link = link_words(
                "ade-task-branch-pr-link",
                id,
                pr.title.clone(),
                LinkLook::Line,
                &focus,
                open,
            );
            let tip_id = SharedString::from(format!("ade-task-branch-pr-tip-{}", row.id));
            let link = div()
                .id(tip_id)
                .flex_1()
                .min_w_0()
                .delayed_tooltip(tooltip(pr.title.clone(), None))
                .child(link);
            let base = (!pr.base_ref.is_empty()).then(|| {
                let args = [("base", Arg::Text(pr.base_ref.clone()))];
                let words = t(cx, space::ADE_MAIN_TAB_PR_BASE_LABEL, &args);
                let words = subtle(words).max_w(Width::W24.px()).truncate();
                mark("ade-task-branch-pr-base", words.flex_none())
            });
            let words = kira_ui::row(Space::S4)
                .flex_1()
                .min_w_0()
                .child(link)
                .children(base);
            let body = kira_ui::row(Space::S2)
                .min_h(Height::ControlSm.px())
                .pl(indent)
                .child(row::panel_lead(div().child(row::pr_glyph(
                    "ade-task-branch-pr-state",
                    &row.id,
                    pr,
                    &self.stop(format!("panel-pr:{}", row.id), cx),
                ))))
                .child(words);
            mark("ade-task-branch-pr", body)
                .data("slot", "ade-row")
                .data("depth", row.depth.to_string())
                .data("branch-id", row.id.clone())
        });
        let body = kira_ui::column(Space::S1)
            .child(line)
            .children(missing)
            .children(setup)
            .children(request);
        mark("ade-task-branch-item", body)
            .data("branch-id", row.id.clone())
            .into_any_element()
    }

    fn board_branch(&self, branch_id: &str, cx: &Context<Self>) -> Option<Branch> {
        self.board(cx)?
            .branches
            .iter()
            .find(|b| b.id == branch_id)
            .cloned()
    }

    /// The edit menu of a branch row.
    fn open_branch_menu(
        &mut self,
        branch_id: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(branch) = self.board_branch(branch_id, cx) else {
            return;
        };
        let view = cx.entity();
        let id = window.window_handle().window_id();
        let dirty = branch.dirty.len();
        let count = [("count", Arg::Count(dirty as i64))];
        let row = |name: &'static str, label: String, icon| {
            Entry::plain(name, label)
                .test_id(name)
                .icon(SharedString::new_static(icon))
        };
        let form = |name: &'static str, label: String, icon, mode: FormMode| {
            let branch_id = branch_id.to_string();
            item(&view, id, row(name, label, icon), move |this, _, cx| {
                this.open_branch_form(&branch_id, at, mode, cx);
            })
        };
        let remove = |name: &'static str, label: String, kind: OpKind| {
            let testid: SharedString = if dirty > 0 {
                format!("{name}-discard").into()
            } else {
                name.into()
            };
            let entry = row(name, label, "trash").test_id(testid);
            let branch = branch.clone();
            item(&view, id, entry, move |this, window, cx| {
                this.remove_row(kind, &branch, window, cx);
            })
            .danger()
        };
        let mut items = if branch.name.is_empty() {
            vec![
                form(
                    "ade-task-branch-add",
                    t(cx, space::ADE_TASK_TAB_BRANCH_MENU_ADD_BRANCH_LABEL, &[]),
                    "git-branch",
                    FormMode::Branch,
                ),
                form(
                    "ade-task-repo-change",
                    t(cx, space::ADE_TASK_TAB_BRANCH_MENU_CHANGE_REPO_LABEL, &[]),
                    "repo",
                    FormMode::Repo,
                ),
            ]
        } else {
            let label = if dirty > 0 {
                let key = space::ADE_TASK_TAB_BRANCH_MENU_DISCARD_REMOVE_BRANCH_LABEL;
                t(cx, key, &count)
            } else {
                t(cx, space::ADE_TASK_TAB_BRANCH_MENU_REMOVE_BRANCH_LABEL, &[])
            };
            let mut temp = row(
                "ade-task-branch-temp",
                t(cx, space::ADE_TASK_TAB_BRANCH_MENU_TEMP_LABEL, &[]),
                "",
            );
            temp.icon = None;
            temp.hint = Some(t(cx, space::ADE_TASK_TAB_BRANCH_MENU_TEMP_TOOLTIP, &[]).into());
            let args = SetBranchTempArgs {
                branch_id: branch.id.clone(),
                temp: !branch.temp,
            };
            vec![
                form(
                    "ade-task-branch-change",
                    t(cx, space::ADE_TASK_TAB_BRANCH_MENU_CHANGE_BRANCH_LABEL, &[]),
                    "git-branch",
                    FormMode::Branch,
                ),
                remove("ade-task-branch-remove", label, OpKind::RemoveBranch),
                MenuItem::Checkbox {
                    entry: temp,
                    checked: branch.temp,
                    keep_open: false,
                    run: Rc::new(move |cx: &mut App| {
                        let args = args.clone();
                        let call =
                            client::call(bridge::ADE_TASK_SERVICE_SET_BRANCH_TEMP, (args,), cx);
                        cx.spawn(async move |cx| {
                            if let Err(error) = call.await {
                                cx.update(|cx| toast_error(id, error_text(&error), cx));
                            }
                        })
                        .detach();
                    }),
                },
            ]
        };
        let label = if dirty > 0 {
            let key = space::ADE_TASK_TAB_BRANCH_MENU_DISCARD_REMOVE_REPO_LABEL;
            t(cx, key, &count)
        } else {
            t(cx, space::ADE_TASK_TAB_BRANCH_MENU_REMOVE_REPO_LABEL, &[])
        };
        items.push(MenuItem::Separator);
        items.push(remove("ade-task-repo-remove", label, OpKind::RemoveRepo));
        open_named_menu(window, at, "ade-task-branch-menu-content", items, cx);
    }

    /// Removes the row's branch or repo; a dirty row names the changes it discards.
    fn remove_row(
        &mut self,
        kind: OpKind,
        branch: &Branch,
        window: gpui::WindowId,
        cx: &mut Context<Self>,
    ) {
        let args = RemoveTaskRowArgs {
            branch_id: branch.id.clone(),
            // The server refuses a set that changed since.
            discard_token: if branch.dirty.is_empty() {
                String::new()
            } else {
                branch.dirty_token.clone()
            },
        };
        let method = if kind == OpKind::RemoveBranch {
            bridge::ADE_TASK_SERVICE_REMOVE_TASK_BRANCH
        } else {
            bridge::ADE_TASK_SERVICE_REMOVE_TASK_REPO
        };
        self.run_op(
            kind,
            branch.task_id.clone(),
            &branch.id,
            window,
            |cx| {
                let call = client::call(method, (args,), cx);
                cx.spawn(async move |_, cx| {
                    let done = call.await.map(drop).map_err(|error| error_text(&error));
                    if done.is_err() {
                        // A refused discard: the set changed since it was shown.
                        cx.update(|cx| {
                            let board = Prefix::method(bridge::ADE_TASK_SERVICE_BOARD);
                            client::invalidate(&board, cx);
                        });
                    }
                    done
                })
            },
            cx,
        );
    }

    fn open_branch_form(
        &mut self,
        branch_id: &str,
        at: Point<Pixels>,
        mode: FormMode,
        cx: &mut Context<Self>,
    ) {
        let Some(branch) = self.board_branch(branch_id, cx) else {
            return;
        };
        let listing = (mode == FormMode::Branch)
            .then(|| {
                let args = CandidateBranchesArgs {
                    code_repo_id: branch.code_repo_id.clone(),
                };
                watched!(bridge::ADE_TASK_SERVICE_CANDIDATE_BRANCHES, &(args,), cx)
            })
            .flatten();
        self.panel.branches.form = Some(BranchForm {
            branch_id: branch_id.to_string(),
            at,
            mode,
            listing,
            held: None,
        });
        self.panel.branches.saving_repo.reset();
        cx.notify();
    }

    fn close_branch_form(&mut self, cx: &mut Context<Self>) {
        self.panel.branches.form = None;
        cx.notify();
    }

    /// Names the row's branch; a dirty row holds the pick until the changes are discarded.
    fn submit_branch(
        &mut self,
        name: String,
        existing: bool,
        discard: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(branch_id) = self
            .panel
            .branches
            .form
            .as_ref()
            .map(|f| f.branch_id.clone())
        else {
            return;
        };
        let Some(branch) = self.board_branch(&branch_id, cx) else {
            return;
        };
        // A row without a branch has no worktree to lose.
        let dirty = !branch.name.is_empty() && !branch.dirty.is_empty();
        if dirty && !discard {
            if let Some(form) = &mut self.panel.branches.form {
                form.held = Some((name, existing));
            }
            cx.notify();
            return;
        }
        let args = SetTaskBranchArgs {
            branch_id: branch.id.clone(),
            name,
            existing,
            discard_token: if discard {
                branch.dirty_token.clone()
            } else {
                String::new()
            },
        };
        self.close_branch_form(cx);
        let view = cx.weak_entity();
        let task_id = branch.task_id.clone();
        self.run_op(
            OpKind::SetBranch,
            task_id.clone(),
            &branch.id,
            window.window_handle().window_id(),
            |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_SET_TASK_BRANCH, (args,), cx);
                cx.spawn(async move |_, cx| {
                    let done = call.await.map(drop).map_err(|error| error_text(&error));
                    if done.is_err() {
                        view.update(cx, |this, cx| {
                            this.selected = Some(task_id);
                            cx.notify();
                        })
                        .ok();
                    }
                    done
                })
            },
            cx,
        );
    }

    fn submit_repo(&mut self, code_repo_id: String, cx: &mut Context<Self>) {
        let Some(form) = &self.panel.branches.form else {
            return;
        };
        let args = UpdateTaskRepoArgs {
            branch_id: form.branch_id.clone(),
            code_repo_id,
        };
        self.panel.branches.saving_repo.run(
            cx,
            |this: &mut Self| &mut this.panel.branches.saving_repo,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK_REPO, (args,), cx);
                async move { call.await }
            },
            |_, this, cx| this.close_branch_form(cx),
        );
        cx.notify();
    }

    pub(super) fn branch_form_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.panel.branches.form.as_ref()?;
        let branch = self.board_branch(&form.branch_id, cx)?;
        let view = cx.entity();
        let dismiss = view.clone();
        // In branch mode the picker itself carries the form's test id.
        let testid = match form.mode {
            FormMode::Branch => "ade-branch-form-popover",
            FormMode::Repo => "ade-branch-form",
        };
        let body = match form.mode {
            FormMode::Branch => self.branch_choices_body(form, cx),
            FormMode::Repo => {
                let projects = self.repo_projects(&branch.task_id, cx);
                let picked = view.clone();
                let close = view.clone();
                project_picker(
                    "ade-branch-form-repo",
                    project_options(&projects),
                    combobox_labels(cx),
                )
                .placeholder(t(cx, common::ACTION_CHOOSE_LABEL, &[]))
                .on_select(move |value, _, cx| {
                    let repo = value.to_string();
                    picked.update(cx, |this, cx| this.submit_repo(repo, cx));
                })
                .on_close(move |_, cx| close.update(cx, |this, cx| this.close_branch_form(cx)))
                .into_any_element()
            }
        };
        let held = form.held.clone().map(|(name, existing)| {
            let count = branch.dirty.len() as i64;
            let args = [
                ("name", Arg::Text(branch.name.clone())),
                ("count", Arg::Count(count)),
            ];
            let words = t(cx, space::ADE_TASK_TAB_BRANCH_FORM_DIRTY_ERROR, &args);
            let discard = action_button("ade-branch-form-discard")
                .label(t(
                    cx,
                    space::ADE_TASK_TAB_BRANCH_FORM_DISCARD_CHANGE_LABEL,
                    &[("count", Arg::Count(count))],
                ))
                .variant(ButtonVariant::DialogDanger)
                .size(ButtonSize::Kira)
                .on_press({
                    let view = view.clone();
                    move |window, cx| {
                        let name = name.clone();
                        view.update(cx, |this, cx| {
                            this.submit_branch(name, existing, true, window, cx);
                        });
                    }
                });
            let body = column(Space::S2)
                .pad(Space::S2)
                .child(div().children(error_alert("ade-branch-form-dirty-error", Some(words))))
                .child(discard);
            mark("ade-branch-form-dirty", body)
        });
        let saving = self.panel.branches.saving_repo.error();
        let error = error_alert("ade-branch-form-error", saving.map(ToString::to_string));
        Some(
            point_popover(testid, form.at)
                .flush(true)
                .draft(Draft::None)
                .on_close(move |_, cx| dismiss.update(cx, |this, cx| this.close_branch_form(cx)))
                .child(div().h(Extent::H70.px()).child(body))
                .child(div().children(held))
                .child(div().children(error))
                .into_any_element(),
        )
    }

    fn branch_choices_body(&self, form: &BranchForm, cx: &mut Context<Self>) -> AnyElement {
        let repos = self.repos(cx);
        let state = form.listing.as_ref().map(|l| l.0.state(cx));
        let listed = state.as_ref().and_then(|s| s.data);
        let candidates = listed.map(|data| candidate_options(data, &repos, cx));
        let (options, picks) = candidates.map_or_else(Default::default, |c| (c.options, c.picks));
        let view = cx.entity();
        let (picked, created, close) = (view.clone(), view.clone(), view);
        let problem = |error: RefNameError| {
            let args = [("sequence", Arg::from("@{"))];
            SharedString::from(t(cx, error.message(), &args))
        };
        let problems = [
            RefNameError::Empty,
            RefNameError::LeadingDash,
            RefNameError::ReflogShorthand,
        ]
        .map(|e| (e, problem(e)));
        let said = t(
            cx,
            common::PICKER_CREATE_BRANCH_LABEL,
            &[("name", Arg::from(""))],
        );
        let mut picker = combobox("ade-branch-form", options, combobox_labels(cx))
            .placeholder(t(cx, common::ACTION_CHOOSE_LABEL, &[]))
            .empty(t(cx, common::PICKER_NO_BRANCHES_EMPTY, &[]))
            .on_select(move |value, window, cx| {
                let Some((_, _, name)) = picks.iter().find(|p| p.0.as_ref() == value) else {
                    return;
                };
                let name = name.clone();
                picked.update(cx, |this, cx| {
                    this.submit_branch(name, true, false, window, cx);
                });
            })
            .custom(
                said.trim().to_string(),
                move |name| {
                    let error = validate_ref_name(name).err()?;
                    problems.iter().find(|p| p.0 == error).map(|p| p.1.clone())
                },
                move |name, window, cx| {
                    let name = name.to_string();
                    created.update(cx, |this, cx| {
                        this.submit_branch(name, false, false, window, cx);
                    });
                },
            )
            .on_close(move |_, cx| close.update(cx, |this, cx| this.close_branch_form(cx)));
        if state.as_ref().is_none_or(|s| s.loading) {
            picker = picker.loading(t(cx, space::ADE_ADD_LINK_PENDING_LABEL, &[]));
        }
        if let Some(error) = state.as_ref().and_then(|s| s.error).map(error_text) {
            picker = picker.error(error);
        }
        picker.into_any_element()
    }
}

pub(super) fn branch_menu_button(
    row: &BranchLine,
    view: &gpui::Entity<PlanView>,
    cx: &App,
) -> AnyElement {
    let (view, branch) = (view.clone(), row.id.clone());
    let testid = SharedString::from(format!("ade-task-branch-edit-{}", row.id));
    let label = t(cx, space::ADE_TASK_TAB_BRANCH_MENU_TRIGGER_ARIA, &[]);
    let button = icon_button(testid, "edit", label).on_press_at(move |bounds, window, cx| {
        let at = bounds.bottom_left();
        view.update(cx, |this, cx| {
            this.open_branch_menu(&branch, at, window, cx)
        });
    });
    mark("ade-task-branch-menu", div().child(button))
        .data("branch-id", row.id.clone())
        .into_any_element()
}
