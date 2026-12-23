//! The code repository list: re-read on each push, optimistic reorder, lookup by path.

use gpui::Context;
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

#[derive(Default)]
pub struct CodeRepos {
    pub records: Vec<CodeRepo>,
    /// Counts list requests; an answer older than a newer request is dropped, as it could lack
    /// a repo imported since.
    seq: u64,
    pub error: Option<String>,
    subscriptions: Vec<gpui::Subscription>,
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

    /// Replaces the list; returns the ids another window removed, so the caller closes their
    /// open workspaces (they would answer every call not-found).
    pub fn apply_list(&mut self, list: Vec<CodeRepo>) -> Vec<String> {
        let removed = self
            .records
            .iter()
            .filter(|r| !list.iter().any(|n| n.id == r.id))
            .map(|r| r.id.clone())
            .collect();
        self.records = list;
        removed
    }

    /// Subscribes first so a push landing mid-call is not lost; each push is payload-free and
    /// re-reads. `on_removed` gets the ids a read dropped.
    pub fn follow(
        &mut self,
        on_removed: impl Fn(Vec<String>, &mut gpui::App) + Clone + 'static,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let push = hub::subscribe(ADETASK_REPOS, cx, {
            let weak = weak.clone();
            let on_removed = on_removed.clone();
            move |_, cx| {
                weak.update(cx, |this, cx| this.reload(on_removed.clone(), cx))
                    .ok();
            }
        });
        // Dropped pushes can hide an import or a removal.
        let resync = hub::on_resync(cx, {
            let on_removed = on_removed.clone();
            move |cx| {
                weak.update(cx, |this, cx| this.reload(on_removed.clone(), cx))
                    .ok();
            }
        });
        self.subscriptions = vec![push, resync];
        self.reload(on_removed, cx);
    }

    pub fn reload(
        &mut self,
        on_removed: impl Fn(Vec<String>, &mut gpui::App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.seq += 1;
        let seq = self.seq;
        let call = client::call(CODE_WORKSPACE_SERVICE_LIST_REPOS, [], cx);
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(list) => {
                this.update(cx, |this, cx| {
                    if this.seq != seq {
                        return;
                    }
                    let removed = this.apply_list(list);
                    cx.notify();
                    if !removed.is_empty() {
                        on_removed(removed, cx);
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
                    Ok(list) => this.records = list,
                    Err(error) => {
                        this.error = Some(error_text(&error));
                        this.reload(|_, _| {}, cx);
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
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn move_id_takes_the_target_index_in_either_direction() {
        let list = ids(&["a", "b", "c", "d"]);
        assert_eq!(move_id(&list, "a", "c"), ids(&["b", "c", "a", "d"]));
        assert_eq!(move_id(&list, "d", "b"), ids(&["a", "d", "b", "c"]));
        assert_eq!(move_id(&list, "a", "a"), list);
        assert_eq!(move_id(&list, "a", "zz"), list);
    }

    #[test]
    fn apply_list_reports_removed_ids_and_path_lookup_ignores_a_trailing_slash() {
        let repo = |id: &str, root: &str| CodeRepo {
            id: id.into(),
            root: root.into(),
            ..CodeRepo::default()
        };
        let mut repos = CodeRepos::default();
        repos.apply_list(vec![repo("a", "/x/a"), repo("b", "/x/b")]);
        assert_eq!(
            repos.record_for_path("/x/a/").map(|r| r.id.as_str()),
            Some("a")
        );
        assert_eq!(repos.apply_list(vec![repo("b", "/x/b")]), ids(&["a"]));
    }
}
