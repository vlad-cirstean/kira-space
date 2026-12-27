//! The pull requests of the shown repository's commits and branches: per branch from the index
//! or one lookup each, per commit on selection, and by ancestry from a branch tip.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Entity, Subscription, Task};
use kira_core::timer::Debounce;
use kira_wire::gitrpc::{self, ChangeRequestLookup, ChangeRequestRecord, HostStatus};
use kira_wire::{channels, githost};

use crate::client::GitWindow;
use crate::scope::{on_repo_changed, on_repo_event, request};
use crate::store::CommitStore;

const CONCURRENCY: usize = 6;
const ANCESTRY_WALK_BUDGET: usize = 50_000;
const REPO_CACHE_CAP: usize = 8;
const SELECT_DELAY: Duration = Duration::from_millis(250);

/// In the order first learnt: the ancestry walk lets the first branch win.
pub type ByBranch = Vec<(String, ChangeRequestRecord)>;

fn record_of<'a>(by_branch: &'a ByBranch, name: &str) -> Option<&'a ChangeRequestRecord> {
    by_branch.iter().find(|(n, _)| n == name).map(|(_, r)| r)
}

/// Sets or replaces, keeping the first position.
fn put(by_branch: &mut ByBranch, name: &str, record: ChangeRequestRecord) {
    match by_branch.iter_mut().find(|(n, _)| n == name) {
        Some(entry) => entry.1 = record,
        None => by_branch.push((name.to_owned(), record)),
    }
}

fn same_records(a: &ByBranch, b: &ByBranch) -> bool {
    a.len() == b.len() && a.iter().all(|(name, r)| record_of(b, name) == Some(r))
}

#[derive(Clone, Default)]
struct Facts {
    by_sha: HashMap<String, Vec<ChangeRequestRecord>>,
    by_branch: ByBranch,
    none_for_branch: HashSet<String>,
    index_complete: bool,
}

pub struct ChangeRequests {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    facts: Facts,
    /// Least recently left first.
    cached: VecDeque<(String, Facts)>,
    by_ancestry: HashMap<String, ChangeRequestRecord>,
    by_head: HashMap<String, Vec<ChangeRequestRecord>>,
    generation: u64,
    status: Option<HostStatus>,
    selected: Option<ChangeRequestLookup>,
    host: Option<githost::Info>,
    sha: Option<String>,
    select_timer: Debounce<Self>,
    selecting: Option<Task<()>>,
    branch_requests: HashSet<String>,
    disabled: bool,
    host_setting: Option<String>,
    clear_generation: u64,
    index_in_flight: bool,
    index_queued: bool,
    /// What the graph last said; a repository opened later has to hear an unfocused one.
    focused: bool,
    _subscriptions: [Subscription; 2],
}

impl ChangeRequests {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |this, kind, cx| match kind {
                "changeRequestsChanged" => this.load_index(cx),
                "refsChanged" => this.revalidate(cx),
                _ => {}
            },
        );
        let settings = on_repo_event(
            channels::GIT_REPO_SETTINGS_CHANGED,
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |event| &event.repo_id,
            |this, event, cx| {
                this.provider_changed(event.settings.kira_space_git_host_provider, cx);
            },
            Self::provider_unknown,
        );
        Self {
            window,
            repo_id: None,
            facts: Facts::default(),
            cached: VecDeque::new(),
            by_ancestry: HashMap::new(),
            by_head: HashMap::new(),
            generation: 0,
            status: None,
            selected: None,
            host: None,
            sha: None,
            select_timer: Debounce::new(SELECT_DELAY),
            selecting: None,
            branch_requests: HashSet::new(),
            disabled: false,
            host_setting: None,
            clear_generation: 0,
            index_in_flight: false,
            index_queued: false,
            focused: true,
            _subscriptions: [changed, settings],
        }
    }

    /// Grows with every change of the facts.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn by_branch(&self) -> &ByBranch {
        &self.facts.by_branch
    }

    pub fn status(&self) -> Option<&HostStatus> {
        self.status.as_ref()
    }

    pub fn selected(&self) -> Option<&ChangeRequestLookup> {
        self.selected.as_ref()
    }

    pub fn host(&self) -> Option<&githost::Info> {
        self.host.as_ref()
    }

    /// A commit's own requests, or the one of the branch it descends to.
    pub fn for_commit(&self, sha: &str) -> Option<&[ChangeRequestRecord]> {
        self.facts
            .by_sha
            .get(sha)
            .map(Vec::as_slice)
            .or_else(|| self.by_ancestry.get(sha).map(std::slice::from_ref))
    }

    /// The requests whose head is `sha`.
    pub fn headed_at(&self, sha: &str) -> Option<&[ChangeRequestRecord]> {
        self.by_head.get(sha).map(Vec::as_slice)
    }

    /// The heads that have a request.
    pub fn head_shas(&self) -> impl Iterator<Item = &str> {
        self.by_head.keys().map(String::as_str)
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.by_head.clear();
        let records = self.facts.by_branch.iter().map(|(_, r)| r);
        for record in records.chain(self.facts.by_sha.values().flatten()) {
            let list = self.by_head.entry(record.head_sha.clone()).or_default();
            if !list.iter().any(|r| r.number == record.number) {
                list.push(record.clone());
            }
        }
        cx.notify();
    }

    fn provider_changed(&mut self, provider: String, cx: &mut Context<Self>) {
        if self.host_setting.as_ref() == Some(&provider) {
            return;
        }
        // The first value only refreshes; another provider's facts are wrong and go.
        if self.host_setting.replace(provider).is_some() {
            let sha = self.sha.clone();
            self.clear(cx);
            self.sha = sha;
        }
        self.revalidate(cx);
    }

    /// The provider may have changed unseen: no fact of the old one stays.
    fn provider_unknown(&mut self, cx: &mut Context<Self>) {
        self.host_setting = None;
        let sha = self.sha.clone();
        self.clear(cx);
        self.sha = sha;
        self.load_host(cx);
        self.load_index(cx);
        self.revalidate(cx);
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        if let Some(previous) = self.repo_id.take() {
            self.cached.retain(|(id, _)| *id != previous);
            self.cached.push_back((previous, self.facts.clone()));
            while self.cached.len() > REPO_CACHE_CAP {
                self.cached.pop_front();
            }
        }
        self.repo_id = repo_id;
        self.host_setting = None;
        self.clear(cx);
        self.host = None;
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        self.load_host(cx);
        self.load_index(cx);
        if !self.focused {
            self.sync_focus(false, cx);
        }
        let Some((_, facts)) = self.cached.iter().find(|(id, _)| *id == repo_id) else {
            return;
        };
        self.facts = facts.clone();
        self.changed(cx);
        if !self.facts.index_complete {
            self.revalidate_branches(cx);
        }
    }

    /// A new graph view's state: said only when it differs from the last word, which a session
    /// keeps across its graph tabs.
    pub fn start_focus(&mut self, focused: bool, cx: &mut Context<Self>) {
        if focused != self.focused {
            self.sync_focus(focused, cx);
        }
    }

    pub fn sync_focus(&mut self, focused: bool, cx: &mut Context<Self>) {
        self.focused = focused;
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let params = gitrpc::BranchSyncChangeRequestsParams {
            repo_id,
            focused: Some(focused),
            wait: false,
        };
        let call = request!(
            self.window,
            GIT_SERVICE_BRANCH_SYNC_CHANGE_REQUESTS,
            GitBranchSyncChangeRequestsArgs,
            params,
            cx
        );
        // Best effort: the next focus or poll asks again.
        cx.spawn(async move |_, _| {
            call.await.ok();
        })
        .detach();
    }

    fn load_index(&mut self, cx: &mut Context<Self>) {
        if self.index_in_flight {
            self.index_queued = true;
            return;
        }
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        self.index_in_flight = true;
        let generation = self.clear_generation;
        let call = request!(
            self.window,
            GIT_SERVICE_BRANCH_CHANGE_REQUEST_INDEX,
            GitBranchChangeRequestIndexArgs,
            gitrpc::BranchChangeRequestIndexParams {
                repo_id: repo_id.clone()
            },
            cx
        );
        cx.spawn(async move |this, cx| {
            let read = call.await;
            this.update(cx, |this, cx| {
                // A failed read leaves the facts; the next change asks again.
                if let Ok(index) = read
                    && this.repo_id.as_deref() == Some(&repo_id)
                    && this.clear_generation == generation
                {
                    this.apply_index(index, cx);
                }
                this.index_in_flight = false;
                if std::mem::take(&mut this.index_queued) {
                    this.load_index(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply_index(
        &mut self,
        index: gitrpc::BranchChangeRequestIndexResult,
        cx: &mut Context<Self>,
    ) {
        if index.branches.is_empty() && !index.complete {
            return;
        }
        let mut merged = if index.complete {
            ByBranch::new()
        } else {
            self.facts.by_branch.clone()
        };
        for branch in index.branches {
            put(&mut merged, &branch.name, branch.change_request);
        }
        let changed = index.complete != self.facts.index_complete
            || !same_records(&self.facts.by_branch, &merged);
        self.facts.index_complete = index.complete;
        if index.complete {
            self.facts.none_for_branch.clear();
        }
        if changed {
            self.facts.by_branch = merged;
            self.changed(cx);
        }
    }

    fn load_host(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_GIT_HOST_INFO,
            GitGitHostInfoArgs,
            gitrpc::GitHostInfoParams {
                repo_id: repo_id.clone()
            },
            cx
        );
        cx.spawn(async move |this, cx| {
            // Without an answer the host stays unnamed.
            if let Ok(info) = call.await {
                this.update(cx, |this, cx| {
                    if this.repo_id.as_deref() == Some(&repo_id) {
                        this.host = info.host;
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn cancel_in_flight(&mut self) {
        self.clear_generation += 1;
        self.selecting = None;
        self.select_timer.cancel();
        self.branch_requests.clear();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.cancel_in_flight();
        self.sha = None;
        self.disabled = false;
        self.facts = Facts::default();
        self.by_ancestry.clear();
        self.selected = None;
        self.status = None;
        self.changed(cx);
    }

    /// Asks again while the facts stay on screen.
    fn revalidate(&mut self, cx: &mut Context<Self>) {
        self.cancel_in_flight();
        self.disabled = false;
        self.facts.none_for_branch.clear();
        self.load_host(cx);
        if let Some(sha) = self.sha.clone() {
            self.request_commit(sha, cx);
        }
        self.load_index(cx);
        if !self.facts.index_complete {
            self.revalidate_branches(cx);
        }
    }

    fn revalidate_branches(&mut self, cx: &mut Context<Self>) {
        let names = self
            .facts
            .by_branch
            .iter()
            .map(|(name, _)| name)
            .filter(|name| !self.branch_requests.contains(*name))
            .cloned()
            .collect();
        self.fetch_branches(names, true, cx);
    }

    fn known(&self, branch: &str) -> bool {
        record_of(&self.facts.by_branch, branch).is_some()
            || self.facts.none_for_branch.contains(branch)
            || self.branch_requests.contains(branch)
    }

    /// Looks up the branches nothing is known about yet, a few at a time.
    pub fn ensure_snapshot(&mut self, branches: &[String], cx: &mut Context<Self>) {
        if self.facts.index_complete {
            return;
        }
        let names = branches
            .iter()
            .filter(|name| !self.known(name))
            .cloned()
            .collect();
        self.fetch_branches(names, false, cx);
    }

    pub fn resolve_branch(&mut self, branch: &str, cx: &mut Context<Self>) {
        self.ensure_snapshot(std::slice::from_ref(&branch.to_owned()), cx);
    }

    fn fetch_branches(&mut self, names: Vec<String>, again: bool, cx: &mut Context<Self>) {
        let generation = self.clear_generation;
        let workers = CONCURRENCY.min(names.len());
        let queue = Rc::new(RefCell::new(VecDeque::from(names)));
        for _ in 0..workers {
            let queue = queue.clone();
            cx.spawn(async move |this, cx| {
                loop {
                    let Some(name) = queue.borrow_mut().pop_front() else {
                        return;
                    };
                    let started = this.update(cx, |this, cx| {
                        let stale = this.clear_generation != generation
                            || this.disabled
                            || (!again && (this.facts.index_complete || this.known(&name)));
                        (!stale).then(|| this.request_branch(name.clone(), cx))
                    });
                    let Ok(started) = started else {
                        return;
                    };
                    let Some(Some(call)) = started else {
                        continue;
                    };
                    let read = call.await;
                    let done = this.update(cx, |this, cx| {
                        if this.clear_generation != generation {
                            return;
                        }
                        this.branch_requests.remove(&name);
                        // A failed lookup is asked again when next wanted.
                        if let Ok(lookup) = read {
                            this.apply_branch(&name, lookup, again, cx);
                        }
                    });
                    if done.is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
    }

    fn request_branch(
        &mut self,
        branch: String,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<ChangeRequestLookup, kira_backend::CallError>>> {
        let repo_id = self.repo_id.clone()?;
        self.branch_requests.insert(branch.clone());
        Some(request!(
            self.window,
            GIT_SERVICE_BRANCH_RESOLVE_CHANGE_REQUEST,
            GitBranchResolveChangeRequestArgs,
            gitrpc::BranchResolveChangeRequestParams { repo_id, branch },
            cx
        ))
    }

    fn apply_branch(
        &mut self,
        branch: &str,
        lookup: ChangeRequestLookup,
        again: bool,
        cx: &mut Context<Self>,
    ) {
        match lookup.kind.as_str() {
            "ok" => {
                let previous = record_of(&self.facts.by_branch, branch).cloned();
                let first = lookup.change_requests.into_iter().next();
                let same = previous == first;
                match first {
                    Some(first) => {
                        put(&mut self.facts.by_branch, branch, first);
                        self.facts.none_for_branch.remove(branch);
                    }
                    None => {
                        self.facts.by_branch.retain(|(name, _)| name != branch);
                        self.facts.none_for_branch.insert(branch.to_owned());
                    }
                }
                if !again || !same {
                    self.changed(cx);
                }
            }
            "unavailable" => {
                self.status = lookup.status;
                cx.notify();
            }
            "disabled" => {
                self.mark_disabled();
                self.changed(cx);
            }
            _ => {}
        }
    }

    fn mark_disabled(&mut self) {
        self.disabled = true;
        self.facts.by_sha.clear();
        self.facts.by_branch.clear();
        self.facts.none_for_branch.clear();
    }

    /// Looks `sha` up once the selection rests on it.
    pub fn select(&mut self, sha: Option<String>, cx: &mut Context<Self>) {
        if self.sha == sha {
            return;
        }
        self.selecting = None;
        self.select_timer.cancel();
        self.sha = sha;
        self.selected = None;
        cx.notify();
        if self.sha.is_none() {
            return;
        }
        if self.disabled {
            self.selected = Some(ChangeRequestLookup {
                kind: "disabled".into(),
                ..ChangeRequestLookup::default()
            });
            return;
        }
        self.select_timer.call(cx, |this: &mut Self, cx| {
            if let Some(sha) = this.sha.clone() {
                this.request_commit(sha, cx);
            }
        });
    }

    fn request_commit(&mut self, sha: String, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let params = gitrpc::CommitResolveChangeRequestsParams {
            repo_id: repo_id.clone(),
            sha: sha.clone(),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_COMMIT_RESOLVE_CHANGE_REQUESTS,
            GitCommitResolveChangeRequestsArgs,
            params,
            cx
        );
        self.selecting = Some(cx.spawn(async move |this, cx| {
            let Ok(lookup) = call.await else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.repo_id.as_deref() == Some(&repo_id) && this.sha.as_deref() == Some(&sha) {
                    this.apply_commit(sha, lookup, cx);
                }
            })
            .ok();
        }));
    }

    fn apply_commit(&mut self, sha: String, lookup: ChangeRequestLookup, cx: &mut Context<Self>) {
        self.selected = Some(lookup.clone());
        match lookup.kind.as_str() {
            "ok" => {
                self.facts.by_sha.insert(sha, lookup.change_requests);
            }
            "unavailable" => self.status = lookup.status,
            "disabled" => self.mark_disabled(),
            _ => {}
        }
        self.changed(cx);
    }

    /// Tags the loaded commits between each branch tip and the branch it merges into.
    pub fn rebuild_ancestry(&mut self, store: &CommitStore, cx: &mut Context<Self>) {
        self.by_ancestry = ancestry(&self.facts.by_branch, store, ANCESTRY_WALK_BUDGET);
        cx.notify();
    }
}

fn parents_of(store: &CommitStore, row: u32) -> impl Iterator<Item = u32> {
    store
        .parents(row)
        .iter()
        .filter_map(|&parent| u32::try_from(parent).ok())
}

pub(crate) fn ancestry(
    by_branch: &ByBranch,
    store: &CommitStore,
    mut budget: usize,
) -> HashMap<String, ChangeRequestRecord> {
    let mut queue = Vec::new();
    let mut record_of_row: HashMap<u32, &ChangeRequestRecord> = HashMap::new();
    for (_, record) in by_branch {
        // A tip outside the loaded rows tags nothing.
        let Some(row) = store.row_of_sha(&record.head_sha) else {
            continue;
        };
        if record_of_row.contains_key(&row) {
            continue;
        }
        record_of_row.insert(row, record);
        queue.push(row);
    }

    // What the base already has is not the request's own.
    let mut behind_base: HashSet<u32> = HashSet::new();
    let mut bases: HashSet<&str> = HashSet::new();
    let tips: Vec<&ChangeRequestRecord> = queue.iter().map(|row| record_of_row[row]).collect();
    for record in tips {
        if !bases.insert(&record.base_ref) {
            continue;
        }
        let Some(base) = store.row_of_branch_tip(&record.base_ref) else {
            continue;
        };
        let mut seen = HashSet::from([base]);
        let mut walk = vec![base];
        let mut head = 0;
        while head < walk.len() && budget > 0 {
            let row = walk[head];
            head += 1;
            budget -= 1;
            for parent in parents_of(store, row) {
                if seen.insert(parent) {
                    walk.push(parent);
                }
            }
        }
        behind_base.extend(seen);
    }

    let mut tagged = HashMap::new();
    let mut seen: HashSet<u32> = queue.iter().copied().collect();
    let mut head = 0;
    while head < queue.len() && budget > 0 {
        let row = queue[head];
        head += 1;
        budget -= 1;
        let record = record_of_row[&row];
        if behind_base.contains(&row) {
            continue;
        }
        tagged.insert(store.sha(row), record.clone());
        for parent in parents_of(store, row) {
            if !behind_base.contains(&parent) && seen.insert(parent) {
                record_of_row.insert(parent, record);
                queue.push(parent);
            }
        }
    }
    tagged
}

#[cfg(test)]
#[path = "change_requests_tests.rs"]
mod tests;
