//! The menus of a branch, tag or stash, and what their items ask for.

use crate::refs_popover::local_name;
use crate::review::ReviewRequests;
use crate::toolbar::remote_names;
use std::rc::Rc;

use gpui::{App, Entity, EventEmitter, Window};
use kira_core::dialogs::confirm::Question;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::view::confirm::ask;
use kira_git_state::notice::origin_label;
use kira_git_state::operation::describe_in_progress;
use kira_git_state::ops::CheckoutMode;
use kira_git_state::session::GitSession;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_wire::porcelain::StashEntry;

/// What a menu item needs the view to open.
#[derive(Clone)]
pub(crate) enum Ask {
    NewBranch(String),
    NewTag(String),
    Rename(String),
    StashBranch(StashEntry),
}

/// Menu items run without a window; the view listens here and opens the dialog.
pub(crate) struct Asks;

impl EventEmitter<Ask> for Asks {}
impl EventEmitter<WorktreeSeed> for Asks {}

/// What the new-worktree dialog starts with; without a start point it takes the current branch.
#[derive(Clone)]
pub(crate) struct WorktreeSeed {
    pub mode: &'static str,
    pub branch: String,
    pub start_point: Option<String>,
}

#[derive(Clone)]
pub(crate) enum Target {
    Branch { name: String, is_head: bool },
    Remote { name: String, checkout: String },
    Tag { name: String },
    Stash(StashEntry),
}

/// Starts the picker's in-place rename of a branch.
pub(crate) type InlineRename = Rc<dyn Fn(&str, &mut App)>;

/// Closes the popup the menu was opened from.
pub(crate) type Leave = Rc<dyn Fn(&mut App)>;

#[derive(Clone)]
pub(crate) struct RefMenu {
    pub(crate) session: Entity<GitSession>,
    pub(crate) asks: Entity<Asks>,
    pub(crate) code_repo_id: String,
    /// Set by a surface that renames in place; otherwise Rename asks for the dialog.
    pub(crate) rename: Option<InlineRename>,
    /// Set by a popup: an item that jumps elsewhere runs it.
    pub(crate) leave: Option<Leave>,
}

impl RefMenu {
    /// An item that waits for a half-done operation says why.
    pub(crate) fn gated(
        &self,
        id: &str,
        label: String,
        kind: &str,
        icon: &'static str,
        cx: &App,
    ) -> Entry {
        let ops = self.session.read(cx).ops.read(cx);
        let waits = (!ops.can_run(kind))
            .then(|| ops.status()?.in_progress.as_ref().map(describe_in_progress))
            .flatten()
            .map(|(message, param)| match &param {
                Some((name, value)) => t(cx, message, &[(*name, Arg::from(value.as_str()))]),
                None => t(cx, message, &[]),
            });
        Entry {
            disabled: waits.is_some(),
            hint: waits.map(Into::into),
            ..plain(id, label, icon)
        }
    }

    pub(crate) fn ask(
        &self,
        id: &str,
        message: Message,
        icon: &'static str,
        ask: Ask,
        cx: &App,
    ) -> MenuItem {
        let asks = self.asks.clone();
        MenuItem::item(plain(id, t(cx, message, &[]), icon), move |cx| {
            let ask = ask.clone();
            asks.update(cx, |_, cx| cx.emit(ask));
        })
    }

    pub(crate) fn worktree(&self, seed: WorktreeSeed, cx: &App) -> MenuItem {
        let asks = self.asks.clone();
        let label = t(cx, git::WORKTREE_CREATE_LABEL, &[]);
        let entry = plain("createWorktreeHere", label, "multiple-windows");
        MenuItem::item(entry, move |cx| {
            let seed = seed.clone();
            asks.update(cx, |_, cx| cx.emit(seed));
        })
    }

    fn rename(&self, name: String, cx: &App) -> MenuItem {
        let Some(rename) = self.rename.clone() else {
            let ask = Ask::Rename(name);
            return self.ask("renameRef", common::ACTION_RENAME_LABEL, "edit", ask, cx);
        };
        let label = t(cx, common::ACTION_RENAME_LABEL, &[]);
        MenuItem::item(plain("renameRef", label, "edit"), move |cx| {
            rename(&name, cx);
        })
    }

    /// Reading a branch against its base is never gated.
    fn review(&self, branch: String, cx: &App) -> MenuItem {
        let label = t(cx, git::REVIEW_START_TITLE, &[]);
        let window = self.session.read(cx).window().read(cx);
        let (key, repo) = (window.window_key().to_owned(), self.code_repo_id.clone());
        let leave = self.leave.clone();
        MenuItem::item(plain("reviewBranch", label, "diff-multiple"), move |cx| {
            if let Some(leave) = &leave {
                leave(cx);
            }
            ReviewRequests::ask(&key, &repo, branch.clone(), cx);
        })
    }

    fn checkout(&self, target: String, cx: &App) -> MenuItem {
        let label = t(cx, common::ACTION_CHECK_OUT_LABEL, &[]);
        let ops = self.session.read(cx).ops.clone();
        let entry = self.gated("checkoutRef", label, "checkout", "check", cx);
        let leave = self.leave.clone();
        MenuItem::item(entry, move |cx| {
            if let Some(leave) = &leave {
                leave(cx);
            }
            let target = target.clone();
            ops.update(cx, |ops, cx| {
                drop(ops.run_checkout(target, CheckoutMode::Switch, cx));
            });
        })
    }

    pub(crate) fn items(&self, target: Target, window: &Window, cx: &App) -> Vec<MenuItem> {
        match target {
            Target::Remote { name, checkout } => {
                let seed = WorktreeSeed {
                    mode: "newBranch",
                    branch: local_name(&name).to_owned(),
                    start_point: Some(name),
                };
                let checkout = self.checkout(checkout, cx);
                let review = self.review(seed.start_point.clone().unwrap_or_default(), cx);
                vec![checkout, review, self.worktree(seed, cx)]
            }
            Target::Branch { name, is_head } => vec![
                self.checkout(name.clone(), cx),
                self.rename(name.clone(), cx),
                self.review(name.clone(), cx),
                self.worktree(
                    WorktreeSeed {
                        mode: "existingBranch",
                        branch: name.clone(),
                        start_point: None,
                    },
                    cx,
                ),
                self.delete_branch(name, is_head, window, cx),
            ],
            Target::Tag { name } => self.tag_items(name, cx),
            Target::Stash(entry) => self.stash_items(entry, cx),
        }
    }

    fn delete_branch(&self, name: String, is_head: bool, window: &Window, cx: &App) -> MenuItem {
        let label = t(cx, common::ACTION_DELETE_LABEL, &[]);
        let entry = if is_head {
            Entry {
                disabled: true,
                hint: Some(t(cx, git::MENU_CURRENT_BRANCH_HINT, &[]).into()),
                ..plain("deleteRef", label, "trash")
            }
        } else {
            self.gated("deleteRef", label, "branchDelete", "trash", cx)
        };
        let ops = self.session.read(cx).ops.clone();
        let window = window.window_handle().window_id();
        MenuItem::action(entry, None, true, move |cx| {
            let done = ops.update(cx, |ops, cx| ops.branch_delete(name.clone(), false, cx));
            let (ops, name) = (ops.clone(), name.clone());
            cx.spawn(async move |cx| {
                let unmerged = done
                    .recv()
                    .await
                    .is_ok_and(|result| result.error.is_some_and(|e| e.kind == "NotFullyMerged"));
                if !unmerged {
                    return;
                }
                cx.update(|cx| {
                    let params = [("name", Arg::from(name.as_str()))];
                    let question = Question::danger(
                        t(cx, common::ACTION_DELETE_LABEL, &[]),
                        t(cx, git::COMMON_FORCE_DELETE_BODY, &params),
                        t(cx, git::COMMON_FORCE_DELETE_CONFIRM, &[]),
                    );
                    ask(question, window, cx, move |cx| {
                        ops.update(cx, |ops, cx| {
                            drop(ops.branch_delete(name.clone(), true, cx));
                        });
                    });
                });
            })
            .detach();
        })
    }

    fn tag_items(&self, name: String, cx: &App) -> Vec<MenuItem> {
        let ops = self.session.read(cx).ops.clone();
        let label = t(cx, common::ACTION_DELETE_LABEL, &[]);
        let delete = self.gated("deleteRef", label, "tagDelete", "trash", cx);
        let tag = name.clone();
        let mut items = vec![
            self.checkout(name, cx),
            MenuItem::action(delete, None, true, move |cx| {
                ops.update(cx, |ops, cx| drop(ops.tag_delete(tag.clone(), cx)));
            }),
        ];
        // The service has no tag push or remote delete.
        let unsupported = t(cx, git::MENU_NOT_SUPPORTED_HINT, &[]);
        for remote in self.remotes(cx) {
            let params = [("remote", Arg::from(remote.as_str()))];
            let rows = [
                ("pushRef", git::TOOLBAR_PUSH_TOOLTIP, "repo-push", false),
                (
                    "deleteRemoteRef",
                    git::MENU_DELETE_ON_REMOTE_LABEL,
                    "trash",
                    true,
                ),
            ];
            for (id, message, icon, danger) in rows {
                let entry = Entry {
                    disabled: true,
                    hint: Some(unsupported.clone().into()),
                    ..plain(&format!("{id}:{remote}"), t(cx, message, &params), icon)
                };
                items.push(MenuItem::action(entry, None, danger, |_| {}));
            }
        }
        items
    }

    fn remotes(&self, cx: &App) -> Vec<String> {
        let listed = self.session.read(cx).refs.read(cx).listed();
        remote_names(listed)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn stash_items(&self, entry: StashEntry, cx: &App) -> Vec<MenuItem> {
        let session = self.session.read(cx);
        let (ops, stashes) = (session.ops.clone(), session.stashes.clone());
        let current = session.refs.read(cx).current_branch_name();
        let origin = origin_label(&entry, current).map(str::to_owned);
        let apply_label = match &origin {
            None => t(cx, common::ACTION_APPLY_LABEL, &[]),
            Some(origin) => {
                let params = [("origin", Arg::from(origin.as_str()))];
                t(cx, git::MENU_STASH_APPLY_HERE_LABEL, &params)
            }
        };
        let apply = self.gated("stashApply", apply_label, "stashApply", "diff-added", cx);
        let (run, target) = (ops.clone(), entry.clone());
        let mut items = vec![MenuItem::item(apply, move |cx| {
            run.update(cx, |ops, cx| {
                drop(ops.run_stash_apply(target.clone(), false, cx));
            });
        })];
        // Popping drops the stash, so it is not offered across branches.
        if origin.is_none() {
            let label = t(cx, git::DIALOG_STASH_POP_CONFIRM_CONFIRM, &[]);
            let pop = self.gated("stashPop", label, "stashPop", "export", cx);
            let (run, target) = (ops.clone(), entry.clone());
            items.push(MenuItem::item(pop, move |cx| {
                run.update(cx, |ops, cx| {
                    drop(ops.run_stash_pop(target.clone(), false, cx));
                });
            }));
        }
        let label = t(cx, git::MENU_STASH_DROP_LABEL, &[]);
        let dropped = self.gated("stashDrop", label, "stashDrop", "trash", cx);
        let target = entry.clone();
        items.push(MenuItem::action(dropped, None, true, move |cx| {
            ops.update(cx, |ops, cx| drop(ops.run_stash_drop(target.clone(), cx)));
        }));
        items.push(self.ask(
            "stashBranch",
            git::MENU_STASH_BRANCH_LABEL,
            "git-branch",
            Ask::StashBranch(entry.clone()),
            cx,
        ));
        let label = t(cx, common::ACTION_SHOW_CHANGES_LABEL, &[]);
        let leave = self.leave.clone();
        items.push(MenuItem::item(
            plain("stashShow", label, "eye"),
            move |cx| {
                if let Some(leave) = &leave {
                    leave(cx);
                }
                let sha = entry.sha.clone();
                stashes.update(cx, |stashes, cx| stashes.select(Some(sha), cx));
            },
        ));
        items
    }
}

pub(crate) fn plain(id: &str, label: String, icon: &'static str) -> Entry {
    Entry {
        id: id.to_owned().into(),
        label: label.into(),
        icon: Some(icon.into()),
        ..Entry::default()
    }
}
