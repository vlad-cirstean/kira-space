//! The search box: hits among the loaded rows at once, then the rest of history from git.

use kira_query::error::error_text;
use std::collections::BTreeMap;
use std::time::Duration;

use gpui::{Context, Entity, Subscription, Task};
use kira_core::timer::Debounce;
use kira_i18n::messages::catalog::common;
use kira_wire::gitrpc::{self, SearchRunResult};
use kira_wire::porcelain::RefRow;

use crate::change_requests::ChangeRequests;
use crate::client::GitWindow;
use crate::graph_view::{GraphView, Published};
use crate::refs::Refs;
use crate::scope::{on_repo_changed, request};
use crate::search::{
    CompiledQuery, Pattern, SearchField, SearchQuery, SearchScope, compile_query, match_ref,
    search_loaded_commits,
};
use crate::store::CommitStore;

const SCAN_BUDGET: Duration = Duration::from_millis(120);
const HIT_LIMIT: usize = 500;
const SCAN_COALESCE: Duration = Duration::from_millis(50);
const TAIL_DELAY: Duration = Duration::from_millis(150);
pub const MIN_TAIL_QUERY_LENGTH: usize = 2;
/// A fully loaded history this small needs no tail search.
const SKIP_TAIL_MAX_ROWS: u32 = 20_000;

#[derive(Clone, Debug)]
pub struct RefHit {
    pub row: RefRow,
    pub fields: Vec<SearchField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitHit {
    pub sha: String,
    /// `None` past the loaded rows.
    pub row: Option<u32>,
    pub subject: String,
    pub author_name: String,
    pub author_email: String,
    pub author_time: i64,
    pub fields: Vec<SearchField>,
}

fn wire_field(name: &str) -> Option<SearchField> {
    use SearchField as F;
    Some(match name {
        "subject" => F::Subject,
        "body" => F::Body,
        "authorName" => F::AuthorName,
        "authorEmail" => F::AuthorEmail,
        "committerName" => F::CommitterName,
        "committerEmail" => F::CommitterEmail,
        "sha" => F::Sha,
        _ => return None,
    })
}

/// The loaded hits in row order with git's added, and how many both found.
fn commit_hits(
    store: &CommitStore,
    loaded: &[(u32, Vec<SearchField>)],
    tail: Option<&SearchRunResult>,
) -> (Vec<CommitHit>, usize) {
    let mut by_row: BTreeMap<u32, Vec<SearchField>> = loaded.iter().cloned().collect();
    let mut overlap = 0;
    let mut tail_only = Vec::new();
    for hit in tail.filter(|t| t.kind == "ok").map_or(&[][..], |t| &t.hits) {
        let fields: Vec<_> = hit.fields.iter().filter_map(|f| wire_field(f)).collect();
        match store.row_of_sha(&hit.sha) {
            Some(row) => {
                if let Some(known) = by_row.get_mut(&row) {
                    overlap += 1;
                    for field in fields {
                        if !known.contains(&field) {
                            known.push(field);
                        }
                    }
                } else {
                    by_row.insert(row, fields);
                }
            }
            None => tail_only.push(CommitHit {
                sha: hit.sha.clone(),
                row: None,
                subject: hit.subject.clone(),
                author_name: hit.author_name.clone(),
                author_email: hit.author_email.clone(),
                author_time: hit.author_time,
                fields,
            }),
        }
    }
    let mut hits: Vec<CommitHit> = by_row
        .into_iter()
        .map(|(row, fields)| {
            let author = store.author(row);
            CommitHit {
                sha: store.sha(row),
                row: Some(row),
                subject: store.subject(row).to_owned(),
                author_name: author.name.to_owned(),
                author_email: author.email.to_owned(),
                author_time: i64::from(author.timestamp),
                fields,
            }
        })
        .collect();
    hits.append(&mut tail_only);
    (hits, overlap)
}

#[derive(Default)]
struct Loaded {
    hits: Vec<(u32, Vec<SearchField>)>,
    truncated: bool,
    complete: bool,
    scanned_rows: u32,
}

pub struct Search {
    window: Entity<GitWindow>,
    refs: Entity<Refs>,
    graph: Entity<GraphView>,
    change_requests: Entity<ChangeRequests>,
    repo_id: Option<String>,
    query: SearchQuery,
    compiled: CompiledQuery,
    loaded: Option<Loaded>,
    tail: Option<SearchRunResult>,
    tail_stale: bool,
    tail_error: Option<String>,
    hits: Vec<CommitHit>,
    overlap: usize,
    active: Option<usize>,
    /// The graph walk the loaded hits were read from.
    walk: u64,
    scan_timer: Debounce<Self>,
    tail_timer: Debounce<Self>,
    searching: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl Search {
    pub fn new(
        window: Entity<GitWindow>,
        refs: Entity<Refs>,
        graph: Entity<GraphView>,
        change_requests: Entity<ChangeRequests>,
        cx: &mut Context<Self>,
    ) -> Self {
        let published = cx.subscribe(&graph, |this: &mut Self, graph, _: &Published, cx| {
            if graph.read(cx).generation() != this.walk {
                this.scan(cx);
            } else if this.scans_loaded() {
                this.scan_timer
                    .call(cx, |this: &mut Self, cx| this.scan(cx));
            }
        });
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |this, kind, cx| {
                if kind == "refsChanged" && this.tail.is_some() {
                    this.tail_stale = true;
                    cx.notify();
                }
            },
        );
        Self {
            window,
            refs,
            graph,
            change_requests,
            repo_id: None,
            query: SearchQuery::default(),
            compiled: CompiledQuery::Empty,
            loaded: None,
            tail: None,
            tail_stale: false,
            tail_error: None,
            hits: Vec::new(),
            overlap: 0,
            active: None,
            walk: 0,
            scan_timer: Debounce::new(SCAN_COALESCE),
            tail_timer: Debounce::new(TAIL_DELAY),
            searching: None,
            _subscriptions: [published, changed],
        }
    }

    pub fn query(&self) -> &SearchQuery {
        &self.query
    }

    /// Why the query does not compile.
    pub fn error(&self) -> Option<&str> {
        match &self.compiled {
            CompiledQuery::Invalid(message) => Some(message),
            _ => None,
        }
    }

    /// What the repository's host calls a change request.
    pub fn change_request_short(&self, cx: &gpui::App) -> String {
        match self.change_requests.read(cx).host() {
            Some(host) => host.change_request_short.clone(),
            None => kira_core::text::t(cx, common::GIT_HOST_CHANGE_REQUEST_SHORT_LABEL, &[]),
        }
    }

    pub fn hits(&self) -> &[CommitHit] {
        &self.hits
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active
    }

    pub fn active_hit(&self) -> Option<&CommitHit> {
        self.active.and_then(|i| self.hits.get(i))
    }

    pub fn searching(&self) -> bool {
        self.searching.is_some()
    }

    /// What matches the loaded subjects, for highlighting them.
    pub fn pattern(&self) -> Option<&Pattern> {
        match &self.compiled {
            CompiledQuery::Ok(compiled) => Some(&compiled.pattern),
            _ => None,
        }
    }

    /// The rows read and the rows loaded, when the time box cut the scan.
    pub fn loaded_partial(&self, cx: &gpui::App) -> Option<(u32, u32)> {
        let loaded = self.loaded.as_ref().filter(|l| !l.complete)?;
        Some((loaded.scanned_rows, self.graph.read(cx).store().len()))
    }

    pub fn tail(&self) -> Option<&SearchRunResult> {
        self.tail.as_ref()
    }

    /// The history is fully loaded and small, so git was not asked.
    pub fn tail_skipped(&self, cx: &gpui::App) -> bool {
        let graph = self.graph.read(cx);
        graph.walk().exhausted && graph.store().len() <= SKIP_TAIL_MAX_ROWS
    }

    pub fn tail_stale(&self) -> bool {
        self.tail_stale
    }

    pub fn tail_error(&self) -> Option<&str> {
        self.tail_error.as_deref()
    }

    /// The commit matches, and whether that count is exact.
    pub fn match_count(&self) -> (i64, bool) {
        if !matches!(self.compiled, CompiledQuery::Ok(_)) {
            return (0, true);
        }
        let loaded = self.loaded.as_ref().map_or(0, |l| l.hits.len());
        let tail = self.tail.as_ref().filter(|t| t.kind == "ok");
        let n = loaded as i64 + tail.map_or(0, |t| t.total) - self.overlap as i64;
        let loaded_exact = self
            .loaded
            .as_ref()
            .is_none_or(|l| l.complete && !l.truncated);
        let tail_exact = self.tail_error.is_none()
            && self
                .tail
                .as_ref()
                .is_none_or(|t| t.kind == "ok" && !t.truncated && t.complete);
        (n, loaded_exact && tail_exact)
    }

    pub fn ref_hits(&self, cx: &gpui::App) -> Vec<RefHit> {
        let CompiledQuery::Ok(compiled) = &self.compiled else {
            return Vec::new();
        };
        if self.query.scope == SearchScope::Commits {
            return Vec::new();
        }
        let listed = self.refs.read(cx).listed();
        let requests = self.change_requests.read(cx);
        listed
            .branches
            .iter()
            .chain(&listed.remote_branches)
            .chain(&listed.tags)
            .filter_map(|row| {
                let request = requests
                    .by_branch()
                    .iter()
                    .find(|(name, _)| *name == row.short_name)
                    .map(|(_, r)| (r.number, r.title.as_str()));
                let fields = match_ref(&row.short_name, row.annotation.as_ref(), request, compiled);
                (!fields.is_empty()).then(|| RefHit {
                    row: row.clone(),
                    fields,
                })
            })
            .collect()
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.repo_id = repo_id;
        self.tail_timer.cancel();
        self.searching = None;
        self.tail = None;
        self.tail_stale = false;
        self.tail_error = None;
        self.active = None;
        self.rebuild(cx);
    }

    pub fn set_query(&mut self, query: SearchQuery, cx: &mut Context<Self>) {
        if query == self.query {
            return;
        }
        let scope_changed = query.scope != self.query.scope;
        self.compiled = compile_query(&query);
        self.query = query;
        if scope_changed && self.query.scope != SearchScope::Commits {
            let listed = self.refs.read(cx).listed();
            let names: Vec<String> = listed
                .branches
                .iter()
                .chain(&listed.remote_branches)
                .map(|r| r.short_name.clone())
                .collect();
            self.change_requests
                .update(cx, |c, cx| c.ensure_snapshot(&names, cx));
        }
        self.scan(cx);
        self.schedule_tail(cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        let query = SearchQuery {
            text: String::new(),
            ..self.query.clone()
        };
        self.set_query(query, cx);
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.step(1, cx);
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        self.step(-1, cx);
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let len = self.hits.len() as isize;
        if len == 0 {
            return;
        }
        let from = self.active.map_or(-1, |i| i as isize);
        let to = if from < 0 && by < 0 {
            len - 2
        } else {
            from + by
        };
        self.active = Some(to.rem_euclid(len) as usize);
        cx.notify();
    }

    fn scans_loaded(&self) -> bool {
        matches!(self.compiled, CompiledQuery::Ok(_)) && self.query.scope != SearchScope::Refs
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        self.scan_timer.cancel();
        let graph = self.graph.read(cx);
        self.walk = graph.generation();
        self.loaded = match &self.compiled {
            CompiledQuery::Ok(compiled) if self.query.scope != SearchScope::Refs => {
                let clock = cx.background_executor().clone();
                let until = clock.now() + SCAN_BUDGET;
                let scan = search_loaded_commits(graph.store(), compiled, HIT_LIMIT, || {
                    clock.now() >= until
                });
                Some(Loaded {
                    hits: scan.hits.into_iter().map(|h| (h.row, h.fields)).collect(),
                    truncated: scan.truncated,
                    complete: scan.complete,
                    scanned_rows: scan.scanned_rows,
                })
            }
            _ => None,
        };
        self.rebuild(cx);
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let loaded = self.loaded.as_ref().map_or(&[][..], |l| &l.hits);
        let store = self.graph.read(cx).store();
        (self.hits, self.overlap) = commit_hits(store, loaded, self.tail.as_ref());
        cx.notify();
    }

    fn schedule_tail(&mut self, cx: &mut Context<Self>) {
        self.tail_timer.cancel();
        let all_loaded = self.tail_skipped(cx);
        let wanted = matches!(self.compiled, CompiledQuery::Ok(_))
            && self.query.scope != SearchScope::Refs
            && self.query.text.encode_utf16().count() >= MIN_TAIL_QUERY_LENGTH
            && !all_loaded;
        if wanted {
            self.tail_timer
                .call(cx, |this: &mut Self, cx| this.run_tail(cx));
            return;
        }
        self.searching = None;
        self.tail = None;
        self.tail_stale = false;
        self.tail_error = None;
        self.rebuild(cx);
    }

    /// Asks git now, for the message bodies too.
    pub fn run_tail(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        if !matches!(self.compiled, CompiledQuery::Ok(_)) {
            return;
        }
        let asked = gitrpc::SearchQueryParams {
            text: self.query.text.clone(),
            case_sensitive: self.query.case_sensitive,
            whole_word: self.query.whole_word,
            regex: self.query.regex,
        };
        let params = gitrpc::SearchRunParams {
            repo_id,
            query: asked.clone(),
            limit: None,
        };
        let call = request!(
            self.window,
            GIT_SERVICE_SEARCH_RUN,
            GitSearchRunArgs,
            params,
            cx
        );
        self.tail_error = None;
        self.searching = Some(cx.spawn(async move |this, cx| {
            let ran = call.await;
            this.update(cx, |this, cx| {
                this.searching = None;
                let current = this.query.text == asked.text
                    && this.query.case_sensitive == asked.case_sensitive
                    && this.query.whole_word == asked.whole_word
                    && this.query.regex == asked.regex;
                if current {
                    match ran {
                        Ok(result) => {
                            this.tail = Some(result);
                            this.tail_stale = false;
                        }
                        Err(error) => this.tail_error = Some(error_text(&error)),
                    }
                }
                this.rebuild(cx);
            })
            .ok();
        }));
        cx.notify();
    }
}
