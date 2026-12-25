//! The files window of one task branch: its title bar over the tree and the viewer.

mod io;
mod pane;
mod search;
mod tree;
mod viewer;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use kira_core::log;
use kira_core::slices::SliceWindow;
use kira_core::tabs::repo::Reveal;
use kira_core::text::t;
use kira_core::view::task_bar::task_bar;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::empty_state;
use kira_ui::mark::{mark, text};
use kira_ui::panel::status_bar;
use kira_ui::tokens::colours;
use kira_wire::adewire::{Board, FileOpen, TaskFilesWindowTarget, WindowKeyArgs};
use kira_wire::bridge::ADE_TASK_SERVICE_FILES_WINDOW_TARGET;
use kira_wire::channels::ADETASK_FILES_OPEN;

use crate::queries;
use pane::TaskFiles;

pub(crate) struct FilesWindow {
    target: Option<Query<Option<TaskFilesWindowTarget>>>,
    board: Option<Query<Board>>,
    files: Option<(Entity<TaskFiles>, Subscription)>,
    /// The file a push or the boot target asks for, until the tree is there to show it.
    wanted: Option<FileOpen>,
    /// The open the query's last answer carried.
    answered: Option<FileOpen>,
    window_key: String,
    _subscriptions: Vec<Subscription>,
}

impl FilesWindow {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let args = WindowKeyArgs {
            window_key: win.key.clone(),
        };
        let target = Key::new(ADE_TASK_SERVICE_FILES_WINDOW_TARGET, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let board = queries::board(cx).ok();
        // The host hands a pending open out once, to whichever read asks first: the query's answer
        // may carry it as well as a drain's.
        let mut subscriptions: Vec<Subscription> = target
            .iter()
            .map(|q| {
                q.on_change(cx, |this: &mut Self, cx| {
                    this.take_answered(cx);
                    cx.notify();
                })
            })
            .collect();
        subscriptions.extend(board.iter().map(|q| q.observe(cx)));
        // A push only rings: what to open is what the target holds.
        let (me, key) = (cx.weak_entity(), win.key.clone());
        let handle = window.window_handle();
        subscriptions.push(hub::subscribe(ADETASK_FILES_OPEN, cx, move |_, cx| {
            handle
                .update(cx, |_, window, cx| {
                    me.update(cx, |this, cx| this.drain(key.clone(), window, cx))
                        .ok();
                })
                .ok();
        }));
        let mut view = Self {
            target,
            board,
            files: None,
            wanted: None,
            answered: None,
            window_key: win.key.clone(),
            _subscriptions: subscriptions,
        };
        view.take_answered(cx);
        // A push may have come before the subscription.
        view.drain(win.key.clone(), window, cx);
        view
    }

    fn drain(&mut self, window_key: String, window: &mut Window, cx: &mut Context<Self>) {
        let args = WindowKeyArgs { window_key };
        let call = client::call(ADE_TASK_SERVICE_FILES_WINDOW_TARGET, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let target = call.wait().await;
            this.update_in(cx, |this, _, cx| match target {
                Ok(target) => {
                    if let Some(open) = target.and_then(|target| target.open) {
                        this.wanted = Some(open);
                        cx.notify();
                    }
                }
                Err(error) => log::warn("files", "cannot read the window target", Some(&error)),
            })
            .ok();
        })
        .detach();
    }

    fn take_answered(&mut self, cx: &App) {
        let open = self.read_target(cx).and_then(|target| target.open);
        if open == self.answered {
            return;
        }
        self.answered.clone_from(&open);
        if open.is_some() {
            self.wanted = open;
        }
    }

    fn read_target(&self, cx: &App) -> Option<TaskFilesWindowTarget> {
        self.target.as_ref()?.state(cx).data.cloned().flatten()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.read_target(cx)?;
        let board = self.board.as_ref()?.state(cx).data?;
        let Some(task) = board.tasks.iter().find(|task| task.id == target.task_id) else {
            self.files = None;
            let gone = empty_state(t(cx, space::ADE_FILES_WINDOW_GONE_EMPTY, &[]))
                .icon("folder")
                .fill(true);
            return Some(
                mark("ade-files-window-gone", div().size_full().child(gone)).into_any_element(),
            );
        };
        let branch = board
            .branches
            .iter()
            .find(|b| b.id == target.branch_id && task.branch_ids.contains(&b.id));
        let Some(branch) = branch else {
            self.files = None;
            return Some(pane::no_repo(cx));
        };
        if self.files.is_none() {
            let (id, worktree) = (branch.id.clone(), branch.worktree.clone());
            let host = task.host_id.clone();
            let key = self.window_key.clone();
            let files = cx.new(|cx| TaskFiles::new(id, worktree, host, key, window, cx));
            let changed = cx.observe(&files, |_, _, cx| cx.notify());
            self.files = Some((files, changed));
        }
        let files = self.files.as_ref()?.0.clone();
        if let Some(open) = self.wanted.take() {
            // Opening updates the tree, which this draw is still reading.
            let files = files.clone();
            window.defer(cx, move |window, cx| {
                let at = (open.line > 0).then(|| Reveal::line(open.line));
                files.update(cx, |files, cx| files.open(&open.path, at, window, cx));
            });
        }
        Some(files.into_any_element())
    }
}

impl Render for FilesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = self.body(window, cx);
        let task_id = self.read_target(cx).map(|target| target.task_id);
        let board = self.board.as_ref().map(|q| q.state(cx));
        let face = board
            .as_ref()
            .and_then(|s| s.data)
            .zip(task_id.as_deref())
            .and_then(|(board, id)| kira_core::view::hue::task_face(board, id, ""));
        let loading = board.is_some_and(|s| s.loading);
        let (title, hue) =
            face.map_or_else(|| (String::new(), None), |(title, hue)| (title, Some(hue)));
        let byline = self
            .files
            .as_ref()
            .and_then(|(files, _)| files.read(cx).blame_byline(cx));
        let mut status = status_bar("files-status-bar");
        if let Some(byline) = byline {
            status = status.right(mark("blame-status", div().child(text(byline))));
        }
        let bar = task_bar(
            "ade-files-window-header",
            "ade-files-window-title",
            t(cx, common::MODULE_FILES_LABEL, &[]),
            "list-tree",
            title,
        )
        .hue(hue)
        .loading(loading);
        mark(
            "ade-files-window",
            div()
                .flex()
                .flex_col()
                .size_full()
                .bg(colours::BG.hsla())
                .child(bar)
                .child(div().flex_1().min_h_0().children(body))
                .child(status),
        )
    }
}
