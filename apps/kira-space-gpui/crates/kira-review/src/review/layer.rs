//! Keeps one diff view's marks in step with the comments of its file, and its open thread.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, Subscription, Task, WeakEntity, Window,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::view::overlays;
use kira_editor::{DiffLineAction, DiffMarkIds, DiffMarks, DiffNote, DiffView};
use kira_git_state::review_repaint::{Repaint, ReviewRepaint};
use kira_git_state::review_request::ReviewRequest;
use kira_i18n::messages::catalog::space;
use kira_wire::gitreview::LineRange;
use kira_wire::gitsession::CommentEntry;

use super::source::{Concern, ReviewSource};
use super::thread::{Closed, Thread};

const IDS: DiffMarkIds = DiffMarkIds {
    number: "review-line-number-comment",
    add: "review-line-number-added",
};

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
    /// Why the last read failed; what is drawn stays.
    error: Option<String>,
    /// Each read's turn, so a slow old answer never replaces a newer one.
    turn: u64,
    loading: Option<Task<()>>,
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
            Some(Concern::Comments) => this.reload(cx),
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
            error: None,
            turn: 0,
            loading: None,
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

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        let read = self.source.comments(cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                if turn != this.turn {
                    return;
                }
                this.ready = true;
                match read {
                    Ok(comments) => {
                        this.error = None;
                        this.comments = comments;
                        this.follow(cx);
                        this.paint(cx);
                    }
                    Err(error) => {
                        kira_core::log::warn("review", "comments not read", Some(&error.as_str()));
                        this.error = Some(error);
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
        let marks = DiffMarks {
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
            DiffLineAction::Menu { at, end, .. } => {
                let layer = cx.weak_entity();
                let handle = window.window_handle();
                let entry = Entry {
                    id: "review-add-comment".into(),
                    label: t(cx, space::REPO_REVIEW_EDITOR_ADD_COMMENT_LABEL, &[]).into(),
                    ..Entry::default()
                };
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
                overlays::open_menu(window, at, vec![add], cx);
            }
        }
    }

    /// A commented line opens or closes its thread; another opens a composer.
    fn toggle(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        // The last comment of a line is the one its number stands for.
        let Some(comment) = self.comments.iter().rfind(|c| line_of(c) == line).cloned() else {
            return self.compose(line, window, cx);
        };
        let shown = self
            .open
            .as_ref()
            .and_then(|open| open.thread.read(cx).comment_id());
        if shown == Some(comment.id.as_str()) {
            return self.close(window, cx);
        }
        self.open(line, comment.range.clone(), Some(comment), window, cx);
    }

    fn compose(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let range = LineRange {
            start: line as i64,
            end: line as i64,
        };
        self.open(line, range, None, window, cx);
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
