//! The code repository list: re-read on each push, optimistic reorder, lookup by path.

use std::collections::HashMap;

use gpui::{App, Context, Entity, EventEmitter, Task};
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Call, CallError};
use kira_query::error::error_text;
use kira_query::hub;
use kira_ui::tree::move_key;
use kira_wire::bridge::{
    self as b, CODE_WORKSPACE_SERVICE_LIST_REPOS, CODE_WORKSPACE_SERVICE_REORDER_REPOS,
    CODE_WORKSPACE_SERVICE_REPO_WORKTREE_LINKS, CodeWorkspaceIdArgs, CodeWorkspaceReorderArgs,
    CodeWorkspaceSetColorArgs, CodeWorkspaceSetHiddenArgs,
};
use kira_wire::channels::ADETASK_REPOS;
use kira_wire::model::CodeRepo;

use crate::behaviour::answer::listed;
use crate::dialogs::confirm::Question;
use crate::log;
use crate::terminals::canonical_path;
use crate::text::t;
use crate::workspace::WorkspaceStore;

/// The ids of an accepted list: the live repositories, not a difference, so that a removal from
/// before the first list is seen too.
pub struct ReposListed(pub Vec<String>);

impl EventEmitter<ReposListed> for CodeRepos {}

/// Saves a repository's colour.
pub fn set_repo_color(id: String, color: &str, cx: &App) -> Call<CodeRepo> {
    let args = CodeWorkspaceSetColorArgs {
        id,
        color: color.to_owned(),
    };
    client::call(b::CODE_WORKSPACE_SERVICE_SET_REPO_COLOR, (args,), cx)
}

/// Hides or shows a repository; hiding also closes its workspace.
pub fn set_repo_hidden(
    id: String,
    hidden: bool,
    repos: Option<Entity<CodeRepos>>,
    workspace: Entity<WorkspaceStore>,
    cx: &mut App,
) -> Task<Result<(), CallError>> {
    let args = CodeWorkspaceSetHiddenArgs { id, hidden };
    let call = client::call(b::CODE_WORKSPACE_SERVICE_SET_REPO_HIDDEN, (args,), cx);
    cx.spawn(async move |cx| {
        let repo = call.wait().await?;
        cx.update(|cx| {
            let id = repo.id.clone();
            if let Some(repos) = repos {
                repos.update(cx, |repos, cx| {
                    repos.upsert(repo);
                    cx.notify();
                });
            }
            if hidden {
                workspace.update(cx, |w, cx| w.close_repo_workspace(&id, cx));
            }
        });
        Ok(())
    })
}

/// Takes a repository off the list and closes its workspace.
pub fn remove_repo(
    id: String,
    repos: Option<Entity<CodeRepos>>,
    workspace: Entity<WorkspaceStore>,
    cx: &mut App,
) -> Task<Result<(), CallError>> {
    let args = CodeWorkspaceIdArgs { id: id.clone() };
    let call = client::call(b::CODE_WORKSPACE_SERVICE_REMOVE_REPO, (args,), cx);
    cx.spawn(async move |cx| {
        call.wait().await?;
        cx.update(|cx| {
            workspace.update(cx, |w, cx| w.close_repo_workspace(&id, cx));
            if let Some(repos) = repos {
                repos.update(cx, |repos, cx| {
                    repos.remove(&id);
                    cx.notify();
                });
            }
        });
        Ok(())
    })
}

/// Asks before a repository leaves the list; `folder` is the one that imported it, as a rescan
/// brings it back.
pub fn remove_repo_question(name: String, folder: Option<String>, cx: &App) -> Question {
    let message = match folder {
        Some(folder) => t(
            cx,
            space::REPO_REMOVE_CONFIRM_FOLDER_BODY_BODY,
            &[("name", name.into()), ("folder", folder.into())],
        ),
        None => t(
            cx,
            space::REPO_REMOVE_CONFIRM_BODY,
            &[("name", name.into())],
        ),
    };
    Question::danger(
        t(cx, space::REPO_REMOVE_CONFIRM_TITLE, &[]),
        message,
        t(cx, common::ACTION_REMOVE_LABEL, &[]),
    )
}

#[derive(Default)]
pub struct CodeRepos {
    pub records: Vec<CodeRepo>,
    /// Counts list requests; an answer older than a newer request is dropped, as it could lack
    /// a repo imported since.
    seq: u64,
    pub error: Option<String>,
    subscriptions: Vec<gpui::Subscription>,
    listed: bool,
    /// Linked worktree record to the record of its repository.
    parents: HashMap<String, String>,
}

impl CodeRepos {
    pub fn record(&self, id: &str) -> Option<&CodeRepo> {
        self.records.iter().find(|r| r.id == id)
    }

    /// The record of the repository a linked worktree record belongs to.
    pub fn parent_of(&self, id: &str) -> Option<&str> {
        self.parents.get(id).map(String::as_str)
    }

    /// Palette colour name; `none` when unknown.
    pub fn color_of(&self, id: &str) -> &str {
        self.record(id).map_or("none", |r| r.color.as_str())
    }

    /// A linked worktree of another listed repository: shown under it, not as one of its own.
    pub fn is_nested(&self, id: &str) -> bool {
        self.parents.contains_key(id)
    }

    /// Palette colour name to show: a linked worktree reads as its repository does.
    pub fn anchor_color_of(&self, id: &str) -> &str {
        self.color_of(self.parents.get(id).map_or(id, String::as_str))
    }

    /// A worktree just imported lacks its link until the next read; without this hint it would
    /// show as a repository of its own meanwhile.
    pub fn note_parent(&mut self, id: String, parent: String) {
        self.parents.insert(id, parent);
    }

    fn read_links(&mut self, cx: &mut Context<Self>) {
        let call = client::call(CODE_WORKSPACE_SERVICE_REPO_WORKTREE_LINKS, [], cx);
        cx.spawn(async move |this, cx| {
            let read = call.wait().await;
            this.update(cx, |this, cx| match read {
                Ok(links) => {
                    // Merged, so that a link noted for a record the answer lacks stays.
                    for link in links {
                        if link.parent_id.is_empty() {
                            this.parents.remove(&link.id);
                        } else {
                            this.parents.insert(link.id, link.parent_id);
                        }
                    }
                    cx.notify();
                }
                // Every record stays its own, the safe side.
                Err(error) => log::warn("codeRepos", "worktree links failed", Some(&error)),
            })
            .ok();
        })
        .detach();
    }

    pub fn upsert(&mut self, repo: CodeRepo) {
        match self.records.iter_mut().find(|r| r.id == repo.id) {
            Some(slot) => *slot = repo,
            None => self.records.push(repo),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.records.retain(|r| r.id != id);
    }

    /// The record whose root or repo id is `path`, canonicalised.
    pub fn record_for_path(&self, path: &str) -> Option<&CodeRepo> {
        let target = canonical_path(path);
        self.records
            .iter()
            .find(|r| canonical_path(&r.root) == target || canonical_path(&r.repo_id) == target)
    }

    /// The ids of the last accepted list; `None` before the first one.
    pub fn listed(&self) -> Option<Vec<String>> {
        self.listed
            .then(|| self.records.iter().map(|r| r.id.clone()).collect())
    }

    /// Takes a list the backend answered; every window closes the open workspaces not among
    /// them, as those would answer every call not-found.
    fn accept(&mut self, list: Vec<CodeRepo>, cx: &mut Context<Self>) {
        self.records = list;
        self.listed = true;
        cx.emit(ReposListed(
            self.records.iter().map(|r| r.id.clone()).collect(),
        ));
        cx.notify();
        self.read_links(cx);
    }

    /// Subscribes first so a push landing mid-call is not lost; each push is payload-free and
    /// re-reads.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let push = hub::subscribe(ADETASK_REPOS, cx, {
            let weak = weak.clone();
            move |_, cx| {
                weak.update(cx, |this, cx| this.reload(cx)).ok();
            }
        });
        // Dropped pushes can hide an import or a removal.
        let resync = hub::on_resync(cx, move |cx| {
            weak.update(cx, |this, cx| this.reload(cx)).ok();
        });
        self.subscriptions = vec![push, resync];
        self.reload(cx);
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.seq += 1;
        let seq = self.seq;
        let call = client::call(CODE_WORKSPACE_SERVICE_LIST_REPOS, [], cx);
        let (scope, failed) = ("codeRepos", "cannot list repos");
        listed(call.wait(), cx, scope, failed, move |this, list, cx| {
            if this.seq == seq {
                this.accept(list, cx);
            }
        })
        .detach();
    }

    /// Shows the new order at once in the tab strip and Git panel; a rejected save re-reads the
    /// persisted order and keeps the error.
    pub fn reorder(&mut self, from_id: &str, to_id: &str, cx: &mut Context<Self>) {
        let ids = move_key(
            &self
                .records
                .iter()
                .map(|r| r.id.clone())
                .collect::<Vec<_>>(),
            &from_id.to_owned(),
            &to_id.to_owned(),
        );
        self.records = ids
            .iter()
            .filter_map(|id| self.record(id).cloned())
            .collect();
        self.seq += 1;
        let seq = self.seq;
        let call = client::call(
            CODE_WORKSPACE_SERVICE_REORDER_REPOS,
            (CodeWorkspaceReorderArgs { ids },),
            cx,
        );
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                match result {
                    // A newer request answers with a newer list.
                    Ok(list) if this.seq == seq => this.accept(list, cx),
                    Ok(_) => {}
                    Err(error) => {
                        this.error = Some(error_text(&error));
                        this.reload(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{AppContext as _, Entity, TestAppContext};
    use kira_backend::fake::Fake;
    use kira_backend::message::WireError;
    use serde_json::json;

    use super::*;
    use crate::ids::id_list as ids;

    #[test]
    fn path_lookup_ignores_a_trailing_slash() {
        let mut repos = CodeRepos::default();
        repos.upsert(CodeRepo {
            id: "a".into(),
            root: "/x/a".into(),
            ..CodeRepo::default()
        });
        assert_eq!(
            repos.record_for_path("/x/a/").map(|r| r.id.as_str()),
            Some("a")
        );
    }

    fn order(repos: &Entity<CodeRepos>, cx: &TestAppContext) -> Vec<String> {
        repos.read_with(cx, |r, _| r.records.iter().map(|r| r.id.clone()).collect())
    }

    /// Answers the calls made since the last time, `answers[i]` to the i-th, last first.
    fn answer(fake: &Fake, answers: &[Result<&[&str], &str>], cx: &mut TestAppContext) {
        // Each accepted list also reads the worktree links, left unanswered here.
        let calls: Vec<_> = fake
            .take_calls()
            .into_iter()
            .filter(|c| !c.method.ends_with("RepoWorktreeLinks"))
            .collect();
        assert_eq!(calls.len(), answers.len());
        for (call, answer) in calls.iter().zip(answers).rev() {
            let result = match answer {
                Ok(list) => Ok(list.iter().map(|id| json!(repo(id))).collect()),
                Err(code) => Err(WireError {
                    code: (*code).into(),
                    ..WireError::default()
                }),
            };
            fake.answer(call.id, result);
            cx.run_until_parked();
        }
    }

    fn repo(id: &str) -> CodeRepo {
        CodeRepo {
            id: id.into(),
            ..CodeRepo::default()
        }
    }

    #[gpui::test]
    fn every_accepted_list_names_the_live_repos_and_a_stale_one_is_dropped(
        cx: &mut TestAppContext,
    ) {
        let fake = Fake::new();
        fake.answer_later();
        cx.update(|cx| crate::testing::install_backend(&fake, cx));
        let repos = cx.new(|_| CodeRepos::default());
        let lists: Rc<RefCell<Vec<Vec<String>>>> = Rc::default();
        let seen = lists.clone();
        cx.update(|cx| {
            cx.subscribe(&repos, move |_, listed: &ReposListed, _| {
                seen.borrow_mut().push(listed.0.clone());
            })
            .detach();
        });
        repos.update(cx, |r, cx| r.follow(cx));
        answer(&fake, &[Ok(&["a", "b"])], cx);
        assert_eq!(*lists.borrow(), [ids(&["a", "b"])], "the first list too");

        repos.update(cx, |r, cx| r.reorder("a", "b", cx));
        assert_eq!(order(&repos, cx), ids(&["b", "a"]));
        answer(&fake, &[Err("E_X")], cx);
        answer(&fake, &[Ok(&["a", "b"])], cx);
        assert_eq!(order(&repos, cx), ids(&["a", "b"]), "the persisted order");

        repos.update(cx, |r, cx| {
            r.reload(cx);
            r.reload(cx);
        });
        answer(&fake, &[Ok(&["a"]), Ok(&["c"])], cx);
        assert_eq!(order(&repos, cx), ids(&["c"]), "the older answer came last");
        assert_eq!(lists.borrow().last(), Some(&ids(&["c"])));
    }
}
