//! The files a reviewed branch changes, each one's diff, and the reviewed marks, sent in the
//! order they were made.

use std::collections::VecDeque;
use std::time::Duration;

use gpui::{App, Context, Entity, EventEmitter, Subscription, Task};
use kira_backend::CallError;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_i18n::messages::catalog::git;
use kira_wire::gitreview::LineRange;
use kira_wire::gitrpc;
use kira_wire::gitsession::{
    ReviewFileDiffResult, ReviewFileEntry, ReviewFileStatus, ReviewMarkResult,
};

use crate::client::GitWindow;
use crate::review_repaint::{MarkScope, Repaint, ReviewRepaint};
use crate::scope::{RefsFollower, on_refs_changed, reading, request};

const RELOAD_COALESCE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub repo_id: String,
    pub branch: String,
    pub base: String,
}

/// What a diff is read against.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffMode {
    #[default]
    SinceReview,
    Full,
}

impl DiffMode {
    fn wire(self) -> &'static str {
        match self {
            Self::SinceReview => "sinceReview",
            Self::Full => "range",
        }
    }
}

/// The view opens this comparison in an editor tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenRangeDiff {
    pub repo_id: String,
    pub branch: String,
    pub branch_tip: String,
    pub left_rev: String,
    pub left_label: String,
    pub path: String,
    pub original_path: Option<String>,
    pub status: &'static str,
    pub pinned: bool,
}

enum Mark {
    One {
        path: String,
        reviewed: bool,
        ranges: Option<Vec<LineRange>>,
    },
    Many {
        paths: Vec<String>,
        reviewed: bool,
    },
}

/// The new status of each marked path, or the error and whether the list must be read again.
type Marked = Result<Vec<(String, ReviewFileStatus)>, (String, bool)>;

/// Marks lines of one file, and tells the other review surfaces once it lands.
fn marked_lines(
    window: &Entity<GitWindow>,
    params: gitrpc::ReviewMarkParams,
    cx: &mut App,
) -> Task<Result<ReviewMarkResult, CallError>> {
    let repaint = marked_paths(&params.repo_id, &params.branch, vec![params.path.clone()]);
    let call = request!(
        window,
        GIT_SERVICE_REVIEW_MARK,
        GitReviewMarkArgs,
        params,
        cx
    );
    cx.spawn(async move |cx| {
        let result = call.await?;
        cx.update(|cx| ReviewRepaint::emit(repaint, cx));
        Ok(result)
    })
}

fn marked_paths(repo_id: &str, branch: &str, paths: Vec<String>) -> Repaint {
    Repaint::Mark {
        scope: MarkScope::Commit,
        repo_id: repo_id.to_owned(),
        branch: branch.to_owned(),
        paths,
    }
}

/// Marks lines of one file from its diff.
pub fn mark_lines(
    window: &Entity<GitWindow>,
    params: gitrpc::ReviewMarkParams,
    cx: &mut App,
) -> Task<Result<(), CallError>> {
    let marked = marked_lines(window, params, cx);
    cx.background_executor()
        .spawn(async move { marked.await.map(|_| ()) })
}

pub struct ReviewFiles {
    window: Entity<GitWindow>,
    target: Option<Target>,
    files: Vec<ReviewFileEntry>,
    branch_tip: String,
    merge_base: String,
    load_error: Option<String>,
    selected: Option<String>,
    mode: DiffMode,
    diff: Option<ReviewFileDiffResult>,
    diff_error: Option<String>,
    mark_error: Option<String>,
    queue: VecDeque<Mark>,
    /// The mark last queued, so the same one is not sent twice in a row.
    last_queued: Option<(String, bool)>,
    reload_timer: Debounce<Self>,
    loading: Option<Task<()>>,
    diffing: Option<Task<()>>,
    marking: Option<Task<()>>,
    _changed: Subscription,
}

impl EventEmitter<OpenRangeDiff> for ReviewFiles {}

impl RefsFollower for ReviewFiles {
    fn followed_repo(&self) -> Option<&str> {
        self.target.as_ref().map(|t| t.repo_id.as_str())
    }

    fn refs_moved(&mut self, cx: &mut Context<Self>) {
        self.reload_timer
            .call(cx, |this: &mut Self, cx| this.reload(cx));
    }
}

impl ReviewFiles {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_refs_changed(cx);
        Self {
            window,
            target: None,
            files: Vec::new(),
            branch_tip: String::new(),
            merge_base: String::new(),
            load_error: None,
            selected: None,
            mode: DiffMode::default(),
            diff: None,
            diff_error: None,
            mark_error: None,
            queue: VecDeque::new(),
            last_queued: None,
            reload_timer: Debounce::new(RELOAD_COALESCE),
            loading: None,
            diffing: None,
            marking: None,
            _changed: changed,
        }
    }

    pub fn files(&self) -> &[ReviewFileEntry] {
        &self.files
    }

    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn mode(&self) -> DiffMode {
        self.mode
    }

    pub fn diff(&self) -> Option<&ReviewFileDiffResult> {
        self.diff.as_ref()
    }

    pub fn diff_error(&self) -> Option<&str> {
        self.diff_error.as_deref()
    }

    /// A mark is waiting or running.
    pub fn pending(&self) -> bool {
        self.marking.is_some()
    }

    pub fn mark_error(&self) -> Option<&str> {
        self.mark_error.as_deref()
    }

    fn clear_diff(&mut self) {
        self.diffing = None;
        self.diff = None;
        self.diff_error = None;
    }

    pub fn set_target(&mut self, target: Option<Target>, cx: &mut Context<Self>) {
        self.reload_timer.cancel();
        self.loading = None;
        // Marks still waiting belong to the old target.
        self.marking = None;
        self.queue.clear();
        self.last_queued = None;
        self.target = target;
        self.files.clear();
        self.branch_tip.clear();
        self.merge_base.clear();
        self.load_error = None;
        self.mark_error = None;
        self.selected = None;
        self.clear_diff();
        self.reload(cx);
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let params = gitrpc::ReviewFilesParams {
            repo_id: target.repo_id,
            branch: target.branch,
            base: target.base,
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_FILES,
            GitReviewFilesArgs,
            params,
            cx
        );
        self.loading = Some(reading(call, cx, |this: &mut Self, read, cx| {
            this.loading = None;
            match read {
                Ok(read) => {
                    this.files = read.files;
                    this.branch_tip = read.branch_tip;
                    this.merge_base = read.merge_base;
                    this.load_error = None;
                    this.refresh_selected(cx);
                }
                Err(error) => this.load_error = Some(error),
            }
        }));
    }

    fn refresh_selected(&mut self, cx: &mut Context<Self>) {
        let Some(selected) = &self.selected else {
            return;
        };
        if self.files.iter().any(|e| e.change.path == *selected) {
            self.load_diff(cx);
        } else {
            self.selected = None;
            self.clear_diff();
        }
    }

    /// Selects the file and asks for its comparison in an editor tab.
    pub fn select(&mut self, path: &str, pinned: bool, cx: &mut Context<Self>) {
        self.follow(path, cx);
        self.open_in_editor(pinned, cx);
    }

    /// Selects without opening, for an editor tab that already shows the file.
    pub fn follow(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.selected.as_deref() == Some(path) {
            return;
        }
        self.selected = Some(path.to_owned());
        self.load_diff(cx);
        cx.notify();
    }

    pub fn show_list(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        if self.selected.is_some() {
            self.load_diff(cx);
            self.open_in_editor(false, cx);
        }
        cx.notify();
    }

    fn open_in_editor(&mut self, pinned: bool, cx: &mut Context<Self>) {
        let (Some(target), Some(path)) = (&self.target, &self.selected) else {
            return;
        };
        if self.branch_tip.is_empty() || self.merge_base.is_empty() {
            return;
        }
        let Some(entry) = self.files.iter().find(|e| e.change.path == *path) else {
            return;
        };
        let review = &entry.review;
        let since = (self.mode == DiffMode::SinceReview
            && review.kind != "none"
            && review.changed_since_review)
            .then(|| review.reviewed_at_sha.clone())
            .flatten();
        let left_label = match since {
            Some(_) => t(cx, git::REVIEW_LAST_REVIEW_LABEL, &[]),
            None => target.base.clone(),
        };
        let change = &entry.change;
        let status = match change.kind.0.as_ref() {
            "added" => "added",
            "deleted" => "deleted",
            "renamed" => "renamed",
            _ => "modified",
        };
        let open = OpenRangeDiff {
            repo_id: target.repo_id.clone(),
            branch: target.branch.clone(),
            branch_tip: self.branch_tip.clone(),
            left_rev: since.unwrap_or_else(|| self.merge_base.clone()),
            left_label,
            path: path.clone(),
            original_path: change.original_path.clone(),
            status,
            pinned,
        };
        cx.emit(open);
    }

    fn load_diff(&mut self, cx: &mut Context<Self>) {
        let (Some(target), Some(path)) = (self.target.clone(), self.selected.clone()) else {
            return;
        };
        self.diff_error = None;
        let params = gitrpc::ReviewFileDiffParams {
            repo_id: target.repo_id,
            branch: target.branch,
            base: target.base,
            path,
            mode: self.mode.wire().into(),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_FILE_DIFF,
            GitReviewFileDiffArgs,
            params,
            cx
        );
        self.diffing = Some(cx.spawn(async move |this, cx| {
            let read = call.await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(diff) => this.diff = Some(diff),
                    Err(error) => this.diff_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn mark(
        &mut self,
        path: String,
        reviewed: bool,
        ranges: Option<Vec<LineRange>>,
        cx: &mut Context<Self>,
    ) {
        if self.target.is_none() {
            return;
        }
        let key = ranges.is_none().then(|| (path.clone(), reviewed));
        if key.is_some() && key == self.last_queued {
            return;
        }
        self.last_queued = key;
        let mark = Mark::One {
            path,
            reviewed,
            ranges,
        };
        self.enqueue(mark, cx);
    }

    pub fn mark_many(&mut self, paths: Vec<String>, reviewed: bool, cx: &mut Context<Self>) {
        if self.target.is_none() || paths.is_empty() {
            return;
        }
        self.last_queued = None;
        self.enqueue(Mark::Many { paths, reviewed }, cx);
    }

    fn enqueue(&mut self, mark: Mark, cx: &mut Context<Self>) {
        self.queue.push_back(mark);
        if self.marking.is_none() {
            self.marking = Some(self.send_marks(cx));
        }
        cx.notify();
    }

    fn send_marks(&mut self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(next) = this.update(cx, |this, cx| this.send_next(cx)) else {
                    return;
                };
                let Some(sent) = next else {
                    break;
                };
                let answered = sent.await;
                if this
                    .update(cx, |this, cx| this.apply_marked(answered, cx))
                    .is_err()
                {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.marking = None;
                this.last_queued = None;
                cx.notify();
            })
            .ok();
        })
    }

    fn apply_marked(&mut self, answered: Marked, cx: &mut Context<Self>) {
        match answered {
            Ok(statuses) => {
                let mut touched = false;
                for (path, review) in statuses {
                    touched |= self.selected.as_ref() == Some(&path);
                    if let Some(entry) = self.files.iter_mut().find(|e| e.change.path == path) {
                        entry.review = review;
                    }
                }
                if touched {
                    self.load_diff(cx);
                }
            }
            Err((error, reread)) => {
                self.mark_error = Some(error);
                if reread {
                    self.reload(cx);
                }
            }
        }
        cx.notify();
    }

    /// Sends the oldest waiting mark.
    fn send_next(&mut self, cx: &mut Context<Self>) -> Option<Task<Marked>> {
        let mark = self.queue.pop_front()?;
        let target = self.target.clone()?;
        self.mark_error = None;
        Some(match mark {
            Mark::One {
                path,
                reviewed,
                ranges,
            } => {
                let params = gitrpc::ReviewMarkParams {
                    repo_id: target.repo_id,
                    branch: target.branch,
                    path: path.clone(),
                    reviewed,
                    ranges,
                };
                let call = marked_lines(&self.window, params, cx);
                cx.spawn(async move |_, _| match call.await {
                    Ok(result) => Ok(vec![(path, result.review)]),
                    Err(error) => Err((error.to_string(), false)),
                })
            }
            Mark::Many { paths, reviewed } => {
                let repaint = marked_paths(&target.repo_id, &target.branch, paths.clone());
                let params = gitrpc::ReviewMarkManyParams {
                    repo_id: target.repo_id,
                    branch: target.branch,
                    paths,
                    reviewed,
                };
                let call = request!(
                    self.window,
                    GIT_SERVICE_REVIEW_MARK_MANY,
                    GitReviewMarkManyArgs,
                    params,
                    cx
                );
                cx.spawn(async move |_, cx| match call.await {
                    Ok(result) => {
                        cx.update(|cx| ReviewRepaint::emit(repaint, cx));
                        Ok(result
                            .results
                            .into_iter()
                            .map(|r| (r.path, r.review))
                            .collect())
                    }
                    Err(error) => Err((error.to_string(), true)),
                })
            }
        })
    }
}
