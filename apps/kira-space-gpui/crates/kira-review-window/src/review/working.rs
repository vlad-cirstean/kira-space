//! The uncommitted files of the branch's worktree: listed under the committed ones, marked in
//! place, and read again when the disk may have moved.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Entity, EventEmitter, IntoElement as _,
    ParentElement as _, Subscription, Task,
};
use kira_core::behaviour::action::is_conflict;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::timer::{Debounce, Interval};
use kira_core::work::review_pane::{ReviewPane, WorkingSection};
use kira_git_state::review_repaint::{MarkScope, Repaint, ReviewRepaint};
use kira_i18n::messages::catalog::space;
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, alert};
use kira_ui::mark::{mark, text};
use kira_wire::adewire::{
    Board, BranchArgs, ReviewWindowTarget, ReviewWorking, ReviewWorkingMarkArgs,
    ReviewWorkingStampArgs,
};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_REVIEW_WORKING, ADE_TASK_SERVICE_REVIEW_WORKING_DIFF,
    ADE_TASK_SERVICE_REVIEW_WORKING_MARK, ADE_TASK_SERVICE_REVIEW_WORKING_STAMP,
};
use kira_wire::channels::AGENT_EVENT;
use kira_wire::harness::EventKind;

/// Wait after agent activity before reading the files it may have written.
const SETTLE: Duration = Duration::from_millis(300);
const STAMP_PERIOD: Duration = Duration::from_millis(1500);
const REFUSED_FOR: Duration = Duration::from_millis(6000);
const MAX_STAMP_PATHS: usize = 5000;

/// The uncommitted list changed on disk or in its marks.
pub(crate) struct Moved;

impl EventEmitter<Moved> for Uncommitted {}

pub(crate) struct Uncommitted {
    target: ReviewWindowTarget,
    pane: Rc<dyn ReviewPane>,
    tabs: Entity<TabsStore>,
    query: Option<Query<ReviewWorking>>,
    /// The answer the list shows.
    shown: Option<ReviewWorking>,
    /// The branch's tip and dirty paths at the last board read.
    signature: Option<String>,
    stamp: Option<String>,
    stamping: Option<Task<()>>,
    settle: Debounce<Self>,
    /// The backend refused a list mark: a file changed after the list was read.
    refused: bool,
    hide_refused: Debounce<Self>,
    _poll: Interval,
    _subscriptions: Vec<Subscription>,
}

impl Uncommitted {
    pub(crate) fn new(
        target: ReviewWindowTarget,
        pane: Rc<dyn ReviewPane>,
        tabs: Entity<TabsStore>,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = BranchArgs {
            branch_id: target.branch_id.clone(),
        };
        let query = Key::new(ADE_TASK_SERVICE_REVIEW_WORKING, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = vec![cx.observe_self(Self::apply)];
        subscriptions.extend(query.iter().map(|q| q.observe(cx)));
        let me = cx.weak_entity();
        subscriptions.push(hub::subscribe(AGENT_EVENT, cx, move |push, cx| {
            let Ok(event) = push.payload else {
                return;
            };
            if event.event != EventKind::POST_TOOL_USE && event.event != EventKind::STOP {
                return;
            }
            me.update(cx, |this, cx| {
                if inside(&event.cwd, &this.target.worktree) {
                    this.settle_then_read(cx);
                }
            })
            .ok();
        }));
        let poll = Interval::while_shown(STAMP_PERIOD, window, cx, |this: &mut Self, cx| {
            this.read_stamp(cx)
        });
        Self {
            target,
            pane,
            tabs,
            query,
            shown: None,
            signature: None,
            stamp: None,
            stamping: None,
            settle: Debounce::new(SETTLE),
            refused: false,
            hide_refused: Debounce::new(REFUSED_FOR),
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the list and every open uncommitted diff again.
    pub(crate) fn read_again(cx: &mut App) {
        client::invalidate(&Prefix::method(ADE_TASK_SERVICE_REVIEW_WORKING), cx);
        client::invalidate(&Prefix::method(ADE_TASK_SERVICE_REVIEW_WORKING_DIFF), cx);
    }

    /// What of `board` the uncommitted files come from.
    pub(crate) fn signature(&self, board: &Board) -> Option<String> {
        let branch = board
            .branches
            .iter()
            .find(|b| b.id == self.target.branch_id)?;
        let mut signature = branch.tip.clone();
        for dirty in &branch.dirty {
            signature.push_str(&format!("\n{} {}", dirty.code, dirty.path));
        }
        Some(signature)
    }

    /// A board push reads again only when it moved this branch's tip or dirty paths.
    pub(crate) fn board_read(&mut self, signature: String, cx: &mut Context<Self>) {
        let was = self.signature.replace(signature);
        if was.is_some() && was != self.signature {
            self.settle_then_read(cx);
        }
    }

    pub(crate) fn file_count(&self) -> usize {
        self.shown.as_ref().map_or(0, |w| w.files.len())
    }

    pub(crate) fn refusal(&self, cx: &App) -> Option<AnyElement> {
        self.refused.then(|| {
            let body = t(cx, space::ADE_REVIEW_WORKING_MARK_REFUSED_BODY, &[]);
            mark(
                "ade-review-files-mark-refused",
                gpui::div().child(alert(AlertVariant::Warn).child(text(body))),
            )
            .into_any_element()
        })
    }

    fn settle_then_read(&mut self, cx: &mut Context<Self>) {
        self.settle.call(cx, |_, cx| Self::read_again(cx));
    }

    /// Hands a new answer to the list.
    fn apply(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.query.as_ref().and_then(|q| q.state(cx).data) else {
            return;
        };
        if self.shown.as_ref() == Some(data) {
            return;
        }
        let data = data.clone();
        let first = self.shown.is_none();
        let promoted = data.promoted.clone();
        let new_promotion = !promoted.is_empty()
            && self
                .shown
                .as_ref()
                .is_none_or(|was| was.promoted != promoted);
        let listed = !data.worktree.is_empty() && !data.files.is_empty();
        let section = listed.then(|| self.section(&data, cx));
        self.shown = Some(data);
        self.pane.set_working(section, cx);
        if !first {
            cx.emit(Moved);
        }
        if new_promotion {
            self.promoted(promoted, cx);
        }
        if first {
            self.read_stamp(cx);
        }
    }

    fn section(&self, data: &ReviewWorking, cx: &mut Context<Self>) -> WorkingSection {
        let (tabs, repo_id, branch_id) = (
            self.tabs.clone(),
            self.target.code_repo_id.clone(),
            self.target.branch_id.clone(),
        );
        let me = cx.weak_entity();
        WorkingSection {
            files: data.files.clone(),
            reviews: data.reviews.clone(),
            on_open: Rc::new(move |path, pinned, cx| {
                let label = t(cx, space::ADE_REVIEW_WORKING_RIGHT_LABEL, &[]);
                tabs.update(cx, |tabs, cx| {
                    tabs.open_working_review(&repo_id, path, &branch_id, pinned, &label, cx);
                });
            }),
            on_toggle: Rc::new(move |paths, reviewed, cx| {
                me.update(cx, |this, cx| this.toggle(paths, reviewed, cx))
                    .ok();
            }),
        }
    }

    /// A commit moved reviewed work onto the committed review.
    fn promoted(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.pane.refresh(cx);
        self.repaint(MarkScope::Commit, paths.clone(), cx);
        ReviewRepaint::emit(
            Repaint::Comments {
                repo_id: self.target.git_repo_id.clone(),
                branch: self.target.branch.clone(),
            },
            cx,
        );
        self.repaint(MarkScope::Working, paths, cx);
    }

    fn repaint(&self, scope: MarkScope, paths: Vec<String>, cx: &mut App) {
        ReviewRepaint::emit(
            Repaint::Mark {
                scope,
                repo_id: self.target.git_repo_id.clone(),
                branch: self.target.branch.clone(),
                paths,
            },
            cx,
        );
    }

    fn toggle(&mut self, paths: Vec<String>, reviewed: bool, cx: &mut Context<Self>) {
        // Hashes of the list on screen, so a file that moved since is refused.
        let content_hashes: BTreeMap<String, String> = paths
            .iter()
            .filter_map(|path| {
                let hash = self.shown.as_ref()?.content_hashes.get(path)?;
                Some((path.clone(), hash.clone()))
            })
            .collect();
        let args = ReviewWorkingMarkArgs {
            branch_id: self.target.branch_id.clone(),
            paths: paths.clone(),
            reviewed,
            ranges: None,
            content_hashes,
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_WORKING_MARK, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| match answer {
                Ok(_) => {
                    Self::read_again(cx);
                    this.repaint(MarkScope::Working, paths, cx);
                }
                Err(error) => {
                    kira_core::log::error(
                        "adeReviewFiles",
                        "uncommitted review mark failed",
                        Some(&error),
                    );
                    if is_conflict(&error) {
                        this.refused = true;
                        this.hide_refused.call(cx, |this, cx| {
                            this.refused = false;
                            cx.notify();
                        });
                        Self::read_again(cx);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// A stat stamp of every listed file; a changed one catches an edit no hook announced.
    fn read_stamp(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_ref().filter(|w| !w.worktree.is_empty()) else {
            return;
        };
        if self.stamping.is_some() {
            return;
        }
        let paths = self
            .pane
            .committed_paths(cx)
            .into_iter()
            .chain(shown.files.iter().map(|f| f.path.clone()))
            .take(MAX_STAMP_PATHS)
            .collect();
        let args = ReviewWorkingStampArgs {
            branch_id: self.target.branch_id.clone(),
            paths,
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_WORKING_STAMP, (args,), cx);
        self.stamping = Some(cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.stamping = None;
                let Ok(now) = answer else {
                    return;
                };
                if this
                    .stamp
                    .replace(now.stamp.clone())
                    .is_some_and(|was| was != now.stamp)
                {
                    Self::read_again(cx);
                }
            })
            .ok();
        }));
    }
}

fn inside(cwd: &str, root: &str) -> bool {
    !root.is_empty()
        && cwd
            .strip_prefix(root)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}
