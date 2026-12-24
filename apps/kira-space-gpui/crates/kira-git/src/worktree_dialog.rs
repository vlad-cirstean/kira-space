//! The dialog that creates a worktree; its preflight reruns with every change.

use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_core::view::dialog_host::DialogView;
use kira_git_state::ref_name::validate_ref_name;
use kira_git_state::session::GitSession;
use kira_i18n::Arg;
use kira_i18n::collate::natural_cmp;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::{ToggleItem, ToggleSize, field, form_input, toggle_group};
use kira_ui::mark::text;
use kira_ui::overlay::dialog::{DialogSize, dialog};
use kira_ui::picker::{ComboboxLabels, PickerOption, branch_picker, picker_popover};
use kira_ui::tokens::lengths;
use kira_wire::gitpreflight::{WorktreeAddBlocker, WorktreeAddPreflight};
use kira_wire::gitrpc::PreflightWorktreeAddParams;
use kira_wire::gitsession::OpRequest;

use crate::ref_menu::WorktreeSeed;
use crate::repo_settings::Closed;

const EXISTING: &str = "existingBranch";
const NEW: &str = "newBranch";
const DETACH: &str = "detach";

pub(crate) struct WorktreeDialog {
    top: bool,
    session: Entity<GitSession>,
    path: Entity<InputState>,
    name: Entity<InputState>,
    mode: &'static str,
    /// The picked existing branch.
    branch: String,
    start_point: String,
    /// What the seed and the suggestion put in; only other text is the user's.
    seeded_branch: String,
    suggested_path: String,
    preflight: Option<WorktreeAddPreflight>,
    preview: u64,
    _typed: [Subscription; 2],
}

impl EventEmitter<Closed> for WorktreeDialog {}

impl WorktreeDialog {
    pub(crate) fn new(
        session: Entity<GitSession>,
        seed: WorktreeSeed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path = cx.new(|cx| InputState::new(window, cx));
        let branch = seed.branch;
        let typed_branch = branch.clone();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(typed_branch));
        let start_point = seed.start_point.unwrap_or_else(|| {
            session
                .read(cx)
                .refs
                .read(cx)
                .current_branch_name()
                .unwrap_or_default()
                .to_owned()
        });
        let typed = [
            cx.subscribe(&path, |this: &mut Self, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.preview(cx);
                }
            }),
            cx.subscribe_in(&name, window, |this: &mut Self, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.suggest(window, cx);
                    this.preview(cx);
                }
            }),
        ];
        let mut dialog = Self {
            top: true,
            session,
            path,
            name,
            mode: seed.mode,
            seeded_branch: branch.clone(),
            branch,
            start_point,
            suggested_path: String::new(),
            preflight: None,
            preview: 0,
            _typed: typed,
        };
        dialog.suggest(window, cx);
        dialog
    }

    /// The branch the mode asks for.
    fn branch_value(&self, cx: &Context<Self>) -> String {
        match self.mode {
            NEW => self.name.read(cx).value().trim().to_owned(),
            EXISTING => self.branch.trim().to_owned(),
            _ => String::new(),
        }
    }

    /// Fills an empty path field from the branch or start point, under the configured folder.
    fn suggest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.path.read(cx).value().trim().is_empty() {
            return;
        }
        let from = match self.mode {
            DETACH => self.start_point.trim().to_owned(),
            _ => self.branch_value(cx),
        };
        if from.is_empty() {
            return;
        }
        let settings = self.session.read(cx).settings.read(cx).get();
        let base = settings.kira_space_worktree_base_path.trim();
        let path = if base.is_empty() {
            from
        } else {
            format!("{}/{from}", base.trim_end_matches(['/', '\\']))
        };
        self.suggested_path = path.clone();
        self.path
            .update(cx, |input, cx| input.set_value(path, window, cx));
        self.preview(cx);
    }

    fn params(&self, cx: &Context<Self>) -> PreflightWorktreeAddParams {
        PreflightWorktreeAddParams {
            path: self.path.read(cx).value().trim().to_owned(),
            mode: self.mode.to_owned(),
            branch: self.branch_value(cx),
            start_point: match self.mode {
                EXISTING => String::new(),
                _ => self.start_point.trim().to_owned(),
            },
            ..PreflightWorktreeAddParams::default()
        }
    }

    fn preview(&mut self, cx: &mut Context<Self>) {
        self.preview += 1;
        cx.notify();
        let params = self.params(cx);
        if params.path.is_empty() {
            self.preflight = None;
            return;
        }
        let worktrees = self.session.read(cx).worktrees.clone();
        let Some(task) = worktrees.update(cx, |w, cx| w.preview_add(params, cx)) else {
            return;
        };
        let asked = self.preview;
        cx.spawn(async move |this, cx| {
            let answer = task.await.ok();
            this.update(cx, |this, cx| {
                // A slow answer to older fields says nothing about these.
                if this.preview == asked {
                    this.preflight = answer;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn name_error(&self, cx: &Context<Self>) -> Option<String> {
        let name = self.branch_value(cx);
        if self.mode != NEW || name.is_empty() {
            return None;
        }
        validate_ref_name(&name)
            .err()
            .map(|e| t(cx, e.message(), &[]))
    }

    fn ready(&self, cx: &Context<Self>) -> bool {
        let params = self.params(cx);
        let complete = match self.mode {
            NEW => !params.branch.is_empty() && self.name_error(cx).is_none(),
            EXISTING => !params.branch.is_empty(),
            _ => !params.start_point.is_empty(),
        };
        !params.path.is_empty()
            && complete
            && self
                .preflight
                .as_ref()
                .is_some_and(|p| p.verdict != "blocked")
    }

    fn run(&mut self, op: OpRequest, cx: &mut Context<Self>) {
        let ops = self.session.read(cx).ops.clone();
        let done = ops.update(cx, |ops, cx| ops.run_worktree_add(op, cx));
        cx.spawn(async move |this, cx| {
            if done.recv().await.is_ok_and(|result| result.ok) {
                this.update(cx, |_, cx| cx.emit(Closed)).ok();
            }
        })
        .detach();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let params = self.params(cx);
        self.run(
            OpRequest {
                path: params.path,
                mode: params.mode,
                branch: params.branch,
                start_point: params.start_point,
                ..OpRequest::default()
            },
            cx,
        );
    }

    /// The branch a checked-out blocker names, when a detached worktree at it is offered.
    fn detach_branch(&self, cx: &Context<Self>) -> Option<String> {
        let preflight = self.preflight.as_ref()?;
        if !preflight.routes.iter().any(|r| r == "detachHere")
            || self.path.read(cx).value().trim().is_empty()
        {
            return None;
        }
        preflight
            .blockers
            .iter()
            .find(|b| b.kind == "branchCheckedOutElsewhere")
            .map(|b| b.branch.clone())
    }

    fn picker(
        &self,
        testid: &'static str,
        value: &str,
        placeholder: Message,
        custom: bool,
        pick: fn(&mut Self, String),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let listed = self.session.read(cx).refs.read(cx).listed();
        let mut options = Vec::new();
        for (rows, group) in [
            (&listed.branches, "local"),
            (&listed.remote_branches, "remote"),
        ] {
            let mut names: Vec<&str> = rows.iter().map(|r| r.short_name.as_str()).collect();
            names.sort_by(|a, b| natural_cmp(a, b));
            options.extend(
                names
                    .into_iter()
                    .map(|n| PickerOption::new(n.to_owned(), n.to_owned()).group(group)),
            );
        }
        let options = Rc::new(options);
        let say = |message| SharedString::from(t(cx, message, &[]));
        let local = say(common::MODULE_BRANCHES_LABEL);
        let remote = say(git::PICKER_REMOTE_BRANCHES_LABEL);
        let search = say(common::PICKER_FIND_BRANCH_PLACEHOLDER);
        let empty = say(common::PICKER_NO_BRANCHES_EMPTY);
        let labels = ComboboxLabels::new(
            say(common::ACTION_SHOW_MORE_LABEL),
            say(common::PICKER_CURRENT_LABEL),
        );
        let use_value = custom.then(|| {
            let said = t(
                cx,
                common::PICKER_USE_VALUE_LABEL,
                &[("value", Arg::from(""))],
            );
            SharedString::from(said.trim().to_owned())
        });
        let trigger = if value.is_empty() {
            t(cx, placeholder, &[])
        } else {
            value.to_owned()
        };
        let this = cx.entity().downgrade();
        picker_popover(testid, trigger, move |close, _, _| {
            let picked = {
                let (close, this) = (close.clone(), this.clone());
                Rc::new(
                    move |value: &str, window: &mut Window, cx: &mut gpui::App| {
                        close.close(window, cx);
                        let value = value.to_owned();
                        this.update(cx, |this, cx| {
                            pick(this, value);
                            this.suggest(window, cx);
                            this.preview(cx);
                        })
                        .ok();
                    },
                )
            };
            let selected = picked.clone();
            let mut body = branch_picker(
                testid,
                options.clone(),
                local.clone(),
                remote.clone(),
                labels.clone(),
            )
            .placeholder(search.clone())
            .empty(empty.clone())
            .on_select(move |value, window, cx| selected(value, window, cx));
            if let Some(label) = use_value.clone() {
                body = body.custom(
                    label,
                    |_| None,
                    move |value, window, cx| {
                        picked(value, window, cx);
                    },
                );
            }
            body.into_any_element()
        })
    }

    fn verdict(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let Some(preflight) = &self.preflight else {
            return Vec::new();
        };
        let warn = |message: String| alert(AlertVariant::Warn).child(text(message));
        let mut rows: Vec<gpui::AnyElement> = preflight
            .blockers
            .iter()
            .map(|blocker| {
                alert(AlertVariant::Error)
                    .child(text(blocker_text(blocker, cx)))
                    .into_any_element()
            })
            .collect();
        if let Some(branch) = self.detach_branch(cx) {
            let this = cx.entity().downgrade();
            let path = self.path.read(cx).value().trim().to_owned();
            rows.push(warn(t(cx, git::DIALOG_WORKTREE_DETACHED_HEAD_HINT, &[])).into_any_element());
            rows.push(
                div()
                    .flex()
                    .child(
                        action_button("worktree-detach-here")
                            .variant(ButtonVariant::Dialog)
                            .size(ButtonSize::Kira)
                            .label(t(cx, git::DIALOG_WORKTREE_DETACH_HERE_LABEL, &[]))
                            .on_press(move |_, cx| {
                                let op = OpRequest {
                                    path: path.clone(),
                                    mode: DETACH.to_owned(),
                                    start_point: branch.clone(),
                                    ..OpRequest::default()
                                };
                                this.update(cx, |this, cx| this.run(op, cx)).ok();
                            }),
                    )
                    .into_any_element(),
            );
        }
        rows.extend(preflight.notes.iter().filter_map(|note| {
            let message = match note.kind.as_str() {
                "pathInsideRepo" => git::DIALOG_WORKTREE_NOTE_INSIDE_REPO_HINT,
                "parentDirectoryMissing" => git::DIALOG_WORKTREE_NOTE_PARENT_MISSING_HINT,
                "detachedHead" => git::DIALOG_WORKTREE_DETACHED_HEAD_HINT,
                _ => return None,
            };
            Some(warn(t(cx, message, &[])).into_any_element())
        }));
        rows
    }
}

fn blocker_text(blocker: &WorktreeAddBlocker, cx: &gpui::App) -> String {
    let one = |message, name: &'static str, value: &str| t(cx, message, &[(name, value.into())]);
    match blocker.kind.as_str() {
        "pathExists" => one(
            git::DIALOG_WORKTREE_BLOCKER_PATH_EXISTS_ERROR,
            "path",
            &blocker.path,
        ),
        "branchCheckedOutElsewhere" => t(
            cx,
            git::DIALOG_WORKTREE_BLOCKER_CHECKED_OUT_ERROR,
            &[
                ("branch", blocker.branch.as_str().into()),
                ("path", blocker.worktree_path.as_str().into()),
            ],
        ),
        "branchExists" => one(
            git::DIALOG_WORKTREE_BLOCKER_BRANCH_EXISTS_ERROR,
            "branch",
            &blocker.branch,
        ),
        "unknownStartPoint" => one(
            git::DIALOG_WORKTREE_BLOCKER_UNKNOWN_START_POINT_ERROR,
            "startPoint",
            &blocker.start_point,
        ),
        _ => t(cx, git::DIALOG_WORKTREE_BLOCKER_INVALID_PATH_ERROR, &[]),
    }
}

impl DialogView for WorktreeDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Render for WorktreeDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let say = |cx: &Context<Self>, message| t(cx, message, &[]);
        let path_label = say(cx, common::PATH_LABEL);
        let path = field(path_label.clone())
            .child(form_input("worktree-path", &self.path).label(path_label));
        let items = [
            (EXISTING, git::DIALOG_WORKTREE_EXISTING_BRANCH_OPTION),
            (NEW, git::DIALOG_WORKTREE_NEW_BRANCH_OPTION),
            (DETACH, git::DIALOG_WORKTREE_DETACH_OPTION),
        ]
        .into_iter()
        .map(|(value, label)| ToggleItem {
            value: value.into(),
            label: say(cx, label).into(),
            icon: None,
        })
        .collect();
        let this = cx.entity().downgrade();
        let mode = toggle_group("worktree-mode", items, vec![self.mode.into()])
            .size(ToggleSize::KiraLg)
            .on_change(move |chosen, _, cx| {
                // Pressing the pressed one keeps it.
                let Some(mode) = [EXISTING, NEW, DETACH]
                    .into_iter()
                    .find(|m| chosen.first().is_some_and(|c| c.as_ref() == *m))
                else {
                    return;
                };
                this.update(cx, |this, cx| {
                    this.mode = mode;
                    this.preview(cx);
                })
                .ok();
            });
        let start =
            field(say(cx, git::DIALOG_WORKTREE_START_FROM_LABEL)).child(div().flex().child(mode));
        let mut body = div()
            .id("worktree-body")
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(path)
            .child(start);
        match self.mode {
            EXISTING => {
                let picker = self.picker(
                    "worktree-branch",
                    &self.branch.clone(),
                    git::DIALOG_WORKTREE_EXISTING_BRANCH_PLACEHOLDER,
                    false,
                    |this, value| this.branch = value,
                    cx,
                );
                body = body.child(field(say(cx, common::FIELD_BRANCH_LABEL)).child(picker));
            }
            NEW => {
                let label = say(cx, git::DIALOG_WORKTREE_NEW_BRANCH_LABEL);
                let mut name = field(label.clone())
                    .child(form_input("worktree-new-branch", &self.name).label(label));
                if let Some(error) = self.name_error(cx) {
                    name = name.error(error);
                }
                let picker = self.picker(
                    "worktree-start-point",
                    &self.start_point.clone(),
                    git::DIALOG_WORKTREE_START_POINT_EXAMPLE,
                    true,
                    |this, value| this.start_point = value,
                    cx,
                );
                body = body
                    .child(name)
                    .child(field(say(cx, git::DIALOG_WORKTREE_START_POINT_LABEL)).child(picker));
            }
            _ => {
                let picker = self.picker(
                    "worktree-commitish",
                    &self.start_point.clone(),
                    git::DIALOG_WORKTREE_COMMITISH_PLACEHOLDER,
                    true,
                    |this, value| this.start_point = value,
                    cx,
                );
                body =
                    body.child(field(say(cx, git::DIALOG_WORKTREE_COMMITISH_LABEL)).child(picker));
            }
        }
        body = body.children(self.verdict(cx));
        let dirty = self.path.read(cx).value() != self.suggested_path.as_str()
            || match self.mode {
                NEW => self.name.read(cx).value() != self.seeded_branch.as_str(),
                _ => self.branch != self.seeded_branch,
            };
        let ready = self.ready(cx);
        let closed = cx.entity().downgrade();
        let submit = cx.entity().downgrade();
        let discard = cx.entity().downgrade();
        dialog(
            "worktree-dialog",
            say(cx, git::DIALOG_WORKTREE_TITLE),
            say(cx, common::ACTION_CLOSE_LABEL),
        )
        .top(self.top)
        .size(DialogSize::Md)
        .dirty(dirty)
        .on_discard(crate::dialogs::ask_then(move |cx| {
            discard.update(cx, |_, cx| cx.emit(Closed)).ok();
        }))
        .on_close(move |_, cx| {
            closed.update(cx, |_, cx| cx.emit(Closed)).ok();
        })
        .body(body)
        .footer(
            action_button("worktree-create-confirm")
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .label(say(cx, common::ACTION_CREATE_LABEL))
                .disabled(!ready)
                .on_press(move |_, cx| {
                    submit.update(cx, |this, cx| this.submit(cx)).ok();
                }),
        )
    }
}
