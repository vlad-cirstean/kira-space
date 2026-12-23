//! The code repository list: re-read on each push, optimistic reorder, lookup by path.

use std::rc::Rc;

use gpui::{App, Context};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hub;
use kira_wire::bridge::{
    CODE_WORKSPACE_SERVICE_LIST_REPOS, CODE_WORKSPACE_SERVICE_REORDER_REPOS,
    CodeWorkspaceReorderArgs,
};
use kira_wire::channels::ADETASK_REPOS;
use kira_wire::model::CodeRepo;

use crate::log;
use crate::terminals::canonical_path;

/// Moves to `to_id`'s pre-removal index.
pub fn move_id(ids: &[String], from_id: &str, to_id: &str) -> Vec<String> {
    let from = ids.iter().position(|i| i == from_id);
    let to = ids.iter().position(|i| i == to_id);
    let (Some(from), Some(to)) = (from, to) else {
        return ids.to_vec();
    };
    if from == to {
        return ids.to_vec();
    }
    let mut next = ids.to_vec();
    let moved = next.remove(from);
    next.insert(to, moved);
    next
}

/// Gets the ids of an accepted list.
type OnList = Rc<dyn Fn(Vec<String>, &mut App)>;

#[derive(Default)]
pub struct CodeRepos {
    pub records: Vec<CodeRepo>,
    /// Counts list requests; an answer older than a newer request is dropped, as it could lack
    /// a repo imported since.
    seq: u64,
    pub error: Option<String>,
    subscriptions: Vec<gpui::Subscription>,
    on_list: Option<OnList>,
}

impl CodeRepos {
    pub fn record(&self, id: &str) -> Option<&CodeRepo> {
        self.records.iter().find(|r| r.id == id)
    }

    /// Palette colour name; `none` when unknown.
    pub fn color_of(&self, id: &str) -> &str {
        self.record(id).map_or("none", |r| r.color.as_str())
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

    /// Takes a list the backend answered and hands its ids to the owner, which closes every
    /// open workspace not among them (they would answer every call not-found). The ids are the
    /// live ones, not a difference: a removal from before the first list is seen too.
    fn accept(&mut self, list: Vec<CodeRepo>, cx: &mut Context<Self>) {
        self.records = list;
        cx.notify();
        if let Some(on_list) = self.on_list.clone() {
            let live = self.records.iter().map(|r| r.id.clone()).collect();
            // After the update: the owner reads this store while it closes.
            cx.defer(move |cx| on_list(live, cx));
        }
    }

    /// Subscribes first so a push landing mid-call is not lost; each push is payload-free and
    /// re-reads. `on_list` gets the live ids after every accepted list.
    pub fn follow(
        &mut self,
        on_list: impl Fn(Vec<String>, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.on_list = Some(Rc::new(on_list));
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
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(list) => {
                this.update(cx, |this, cx| {
                    if this.seq == seq {
                        this.accept(list, cx);
                    }
                })
                .ok();
            }
            Err(error) => log::warn("codeRepos", "cannot list repos", Some(&error)),
        })
        .detach();
    }

    /// Shows the new order at once in the tab strip and Git panel; a rejected save re-reads the
    /// persisted order and keeps the error.
    pub fn reorder(&mut self, from_id: &str, to_id: &str, cx: &mut Context<Self>) {
        let ids = move_id(
            &self
                .records
                .iter()
                .map(|r| r.id.clone())
                .collect::<Vec<_>>(),
            from_id,
            to_id,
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

    use gpui::{AppContext as _, Entity, TestAppContext};
    use kira_backend::fake::Fake;
    use kira_backend::message::WireError;
    use serde_json::json;

    use super::*;
    use crate::ids::id_list as ids;

    #[test]
    fn move_id_takes_the_target_index_in_either_direction() {
        let list = ids(&["a", "b", "c", "d"]);
        assert_eq!(move_id(&list, "a", "c"), ids(&["b", "c", "a", "d"]));
        assert_eq!(move_id(&list, "d", "b"), ids(&["a", "d", "b", "c"]));
        assert_eq!(move_id(&list, "a", "a"), list);
        assert_eq!(move_id(&list, "a", "zz"), list);
    }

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
        let calls = fake.take_calls();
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
        repos.update(cx, |r, cx| {
            r.follow(move |live, _| seen.borrow_mut().push(live), cx)
        });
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
