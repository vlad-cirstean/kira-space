//! Keeps one diff view's marks in step with the comments of its file, and its open thread.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, Subscription, Task,
    WeakEntity, Window,
};
use gpui_component::diff::DiffSide;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_core::view::dialog_host::run_later;
use kira_core::view::overlays;
use kira_editor::{DiffLineAction, DiffMarkIds, DiffMarks, DiffNote, DiffRow, DiffView};
use kira_git_state::review_ranges::{self, Coverage, clamp_ranges, coverage};
use kira_git_state::review_repaint::{Repaint, ReviewRepaint};
use kira_git_state::review_request::ReviewRequest;
use kira_i18n::messages::catalog::{common, space};
use kira_wire::gitreview::LineRange;
use kira_wire::gitsession::CommentEntry;

use kira_git_state::review_comments::CommentState;

use super::source::{Concern, HunkStart, Loaded, ReviewSource, Reviewed};
use super::thread::{Closed, Thread};

const IDS: DiffMarkIds = DiffMarkIds {
    number: "review-line-number-comment",
    add: "review-line-number-added",
    row: "review-hunk-mark",
    rail: "review-line-reviewed",
};

/// A mark was refused because the file moved on since it was read.
pub struct MarkMoved;

impl EventEmitter<MarkMoved> for ReviewLayer {}

/// Why the layer shows less than it should.
#[derive(Clone, PartialEq)]
pub enum Notice {
    /// A read failed; another try may work.
    Failed,
    /// The branch has no base to review against.
    NoBase,
}

struct Open {
    /// The line of the modified side the thread hangs under.
    line: usize,
    thread: Entity<Thread>,
    _closed: Subscription,
}

pub struct ReviewLayer {
    source: Rc<dyn ReviewSource>,
    view: Entity<DiffView>,
    requests: Option<WeakEntity<ReviewRequest>>,
    comments: Vec<CommentEntry>,
    open: Option<Open>,
    /// Whether the first read answered.
    ready: bool,
    reviewed: Reviewed,
    /// What the diff is missing; what is drawn stays.
    notice: Option<Notice>,
    comments_failed: bool,
    /// A read of the comments waits for a diff to hang on.
    comments_due: bool,
    /// The diff and the comments read apart: a fast one must not void a slow one.
    diff_read: Option<Task<()>>,
    comments_read: Option<Task<()>>,
    marking: Option<Task<()>>,
    _written: Subscription,
    _actions: Subscription,
}

fn line_of(comment: &CommentEntry) -> usize {
    usize::try_from(comment.range.start).unwrap_or(1).max(1)
}

impl ReviewLayer {
    /// `requests` is the change request a committed line comment may post to.
    pub fn new(
        source: Rc<dyn ReviewSource>,
        view: Entity<DiffView>,
        requests: Option<WeakEntity<ReviewRequest>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let bus = ReviewRepaint::bus(cx);
        let written = cx.subscribe(&bus, |this: &mut Self, _, repaint: &Repaint, cx| match this
            .source
            .concerns(repaint)
        {
            Some(Concern::Diff) => this.reload_diff(false, cx),
            Some(Concern::Comments) => this.reload_comments(cx),
            None => {}
        });
        let actions = cx.subscribe_in(&view, window, Self::acted);
        let mut layer = Self {
            source,
            view,
            requests,
            comments: Vec::new(),
            open: None,
            ready: false,
            reviewed: Reviewed::default(),
            notice: None,
            comments_failed: false,
            comments_due: false,
            diff_read: None,
            comments_read: None,
            marking: None,
            _written: written,
            _actions: actions,
        };
        layer.paint(cx);
        layer.reload(cx);
        layer
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn notice(&self) -> Option<Notice> {
        let comments = self.comments_failed.then_some(Notice::Failed);
        self.notice.clone().or(comments)
    }

    /// Reads the diff, then the comments, which need it to hang on.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.reload_diff(true, cx);
    }

    fn reload_diff(&mut self, then_comments: bool, cx: &mut Context<Self>) {
        // A repaint that overtakes the first read still owes its comments.
        self.comments_due |= then_comments;
        let read = self.source.diff(cx);
        self.diff_read = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(Loaded::Diff(reviewed)) => {
                        this.notice = None;
                        this.reviewed = reviewed;
                        this.paint(cx);
                        if std::mem::take(&mut this.comments_due) {
                            this.reload_comments(cx);
                        }
                    }
                    Ok(Loaded::NoBase) => {
                        this.ready = true;
                        this.notice = Some(Notice::NoBase);
                    }
                    Err(error) => {
                        kira_core::log::warn("review", "diff not read", Some(&error.as_str()));
                        this.ready = true;
                        this.notice = Some(Notice::Failed);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn reload_comments(&mut self, cx: &mut Context<Self>) {
        let read = self.source.comments(cx);
        self.comments_read = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                this.ready = true;
                match read {
                    Ok(comments) => {
                        this.comments_failed = false;
                        this.comments = comments;
                        this.follow(cx);
                        this.paint(cx);
                    }
                    Err(error) => {
                        kira_core::log::warn("review", "comments not read", Some(&error.as_str()));
                        this.comments_failed = true;
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Updates the open thread's comment, or closes it when the comment is gone.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let Some(id) = open.thread.read(cx).comment_id().map(str::to_owned) else {
            return;
        };
        match self.comments.iter().find(|c| c.id == id) {
            Some(comment) => {
                let comment = comment.clone();
                open.thread
                    .update(cx, |thread, cx| thread.show(comment, cx));
            }
            None => self.open = None,
        }
    }

    fn paint(&mut self, cx: &mut Context<Self>) {
        let numbers = self
            .comments
            .iter()
            .map(|comment| {
                let first = comment.body.lines().next().unwrap_or_default();
                let first = match first.is_empty() {
                    true => "(empty comment)",
                    false => first,
                };
                (line_of(comment), first.to_owned().into())
            })
            .collect();
        let notes = self.open.iter().map(|open| DiffNote {
            line: open.line,
            view: open.thread.clone().into(),
        });
        let reviewed = &self.reviewed;
        let rows = reviewed
            .hunks
            .iter()
            .zip(&reviewed.starts)
            .map(|(block, start)| {
                let done = coverage(*block, &reviewed.ranges) == Coverage::Full;
                let (side, line) = match *start {
                    HunkStart::Removed(line) => (DiffSide::Original, line),
                    HunkStart::Added(line) => (DiffSide::Modified, line),
                };
                let hint = match done {
                    true => common::MARK_UNREVIEWED_TOOLTIP,
                    false => common::MARK_REVIEWED_TOOLTIP,
                };
                DiffRow {
                    side,
                    line: line as usize,
                    done,
                    hint: t(cx, hint, &[]).into(),
                }
            })
            .collect();
        // A file reviewed in full needs no rail: its rows say it.
        let whole = review_ranges::LineRange {
            start: 1,
            end: reviewed.line_count,
        };
        let full = coverage(whole, &reviewed.ranges) == Coverage::Full;
        let rail = reviewed
            .ranges
            .iter()
            .filter(|_| !full)
            .map(|r| (r.start as usize, r.end as usize))
            .collect();
        let marks = DiffMarks {
            rows,
            rail,
            ids: IDS,
            notes: notes.collect(),
            numbers,
            add: Some(t(cx, space::REPO_REVIEW_EDITOR_ADD_COMMENT_TOOLTIP, &[]).into()),
            menu: true,
        };
        self.view.update(cx, |view, cx| view.set_marks(marks, cx));
    }

    fn acted(
        &mut self,
        _: &Entity<DiffView>,
        action: &DiffLineAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *action {
            DiffLineAction::Number(line) => self.toggle(line, window, cx),
            DiffLineAction::Row(index) => {
                if let Some(block) = self.reviewed.hunks.get(index).copied() {
                    let done = coverage(block, &self.reviewed.ranges) == Coverage::Full;
                    self.mark(block, !done, cx);
                }
            }
            DiffLineAction::Menu { at, start, end } => {
                let layer = cx.weak_entity();
                let handle = window.window_handle();
                let entry = Entry::plain(
                    "review-add-comment",
                    t(cx, space::REPO_REVIEW_EDITOR_ADD_COMMENT_LABEL, &[]),
                );
                let add = MenuItem::item(entry, move |cx: &mut App| {
                    let layer = layer.clone();
                    // The menu runs inside its window's update.
                    cx.defer(move |cx| {
                        handle
                            .update(cx, |_, window, cx| {
                                layer
                                    .update(cx, |this, cx| this.compose(end, window, cx))
                                    .ok();
                            })
                            .ok();
                    });
                });
                let picked = review_ranges::LineRange {
                    start: start as u32,
                    end: end as u32,
                };
                let marking = |id: &'static str, message, reviewed: bool| {
                    let layer = cx.weak_entity();
                    let entry = Entry::plain(id, t(cx, message, &[]));
                    MenuItem::item(entry, move |cx: &mut App| {
                        layer
                            .update(cx, |this, cx| this.mark(picked, reviewed, cx))
                            .ok();
                    })
                };
                let reviewed = marking(
                    "review-mark-reviewed",
                    space::REPO_REVIEW_EDITOR_MARK_REVIEWED_LABEL,
                    true,
                );
                let unreviewed = marking(
                    "review-mark-unreviewed",
                    space::REPO_REVIEW_EDITOR_MARK_UNREVIEWED_LABEL,
                    false,
                );
                overlays::open_menu(window, at, vec![add, reviewed, unreviewed], cx);
            }
        }
    }

    /// Marks lines; the source's repaint reloads every open diff of the file, this one included.
    fn mark(&mut self, range: review_ranges::LineRange, reviewed: bool, cx: &mut Context<Self>) {
        let clamped = clamp_ranges(&[range], self.reviewed.line_count);
        let Some(range) = clamped.first().copied() else {
            return;
        };
        let range = LineRange {
            start: i64::from(range.start),
            end: i64::from(range.end),
        };
        let marked = self.source.mark(range, reviewed, cx);
        self.marking = Some(cx.spawn(async move |this, cx| {
            if let Err(error) = marked.await {
                kira_core::log::warn("review", "mark failed", Some(&error.message.as_str()));
                if error.moved {
                    this.update(cx, |_, cx| cx.emit(MarkMoved)).ok();
                }
            }
        }));
    }

    /// A commented line opens or closes its thread; another opens a composer.
    fn toggle(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        // A line's number stands for its newest comment still to be settled, else its newest.
        let here = || self.comments.iter().filter(|c| line_of(c) == line);
        let shown = here()
            .rfind(|c| CommentState::of(c) != CommentState::Resolved)
            .or_else(|| here().next_back());
        let Some(comment) = shown.cloned() else {
            return self.compose(line, window, cx);
        };
        let shown = self
            .open
            .as_ref()
            .and_then(|open| open.thread.read(cx).comment_id());
        let again = shown == Some(comment.id.as_str());
        self.unless_unsent(window, cx, move |this, window, cx| match again {
            true => this.close(window, cx),
            false => this.open(line, comment.range.clone(), Some(comment), window, cx),
        });
    }

    /// Runs `then` at once, or after the owner drops the open thread's unsent text.
    fn unless_unsent(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let open = self.open.as_ref();
        if !open.is_some_and(|open| open.thread.read(cx).has_unsent(cx)) {
            return then(self, window, cx);
        }
        let (layer, handle) = (cx.weak_entity(), window.window_handle());
        ask_discard(window, cx, move |cx| run_later(layer, handle, cx, then));
    }

    fn compose(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let range = LineRange {
            start: line as i64,
            end: line as i64,
        };
        self.unless_unsent(window, cx, move |this, window, cx| {
            this.open(line, range, None, window, cx);
        });
    }

    fn open(
        &mut self,
        line: usize,
        range: LineRange,
        comment: Option<CommentEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (source, requests) = (self.source.clone(), self.requests.clone());
        let cap = self.view.read(cx).card_height();
        let thread = cx.new(|cx| Thread::new(source, range, comment, requests, cap, window, cx));
        let closed = cx.subscribe_in(&thread, window, |this, _, _: &Closed, window, cx| {
            this.close(window, cx);
        });
        self.open = Some(Open {
            line,
            thread,
            _closed: closed,
        });
        self.paint(cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        let focus = self.view.focus_handle(cx);
        window.focus(&focus, cx);
        self.paint(cx);
        cx.notify();
    }
}
