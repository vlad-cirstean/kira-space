//! The right side: the open file of the branch's worktree, editable and hash guarded.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::tabs::buffers::FileBuffers;
use kira_core::tabs::repo::Reveal;
use kira_core::text::t;
use kira_core::view::confirm::ask_discard_saying;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_review::file_view::{FileSpec, FileView, FileViewEvent, Mode, file_edit};
use kira_ui::controls::empty_state;
use kira_ui::mark::mark;

use kira_review::blame::TaskBlame;

use super::io::TaskFileIo;

struct Open {
    path: String,
    tab_id: String,
    view: Entity<FileView>,
    _subscriptions: [Subscription; 2],
}

pub(super) struct Viewer {
    branch_id: String,
    /// The window's key, under which its unsaved edits are counted.
    window_key: String,
    /// The task runs on a host, whose files are not edited from here.
    host_task: bool,
    /// Markdown files show as their reading view; kept while the window lives.
    reading: bool,
    open: Option<Open>,
}

impl Viewer {
    pub(super) fn new(
        branch_id: String,
        window_key: String,
        host_task: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        // A window that closes takes its draft with it.
        cx.on_release(|this: &mut Self, cx| this.close(cx)).detach();
        Self {
            branch_id,
            window_key,
            host_task,
            reading: false,
            open: None,
        }
    }

    pub(super) fn path(&self) -> Option<&str> {
        self.open.as_ref().map(|open| open.path.as_str())
    }

    pub(super) fn blame_byline(&self, cx: &App) -> Option<String> {
        self.open.as_ref()?.view.read(cx).blame_byline(cx)
    }

    /// Shows `path`, at `at` when given. Unsaved edits of another file are asked about first.
    pub(super) fn open(
        &mut self,
        path: String,
        at: Option<Reveal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = &self.open {
            if open.path == path {
                if let Some(at) = at {
                    open.view.update(cx, |view, cx| view.reveal(at, window, cx));
                }
                return;
            }
            if file_edit(cx).read(cx).is_dirty(&open.tab_id) {
                let title = t(cx, common::TAB_DISCARD_TITLE, &[]);
                let named = [("path", Arg::Text(open.path.clone()))];
                let message = t(cx, space::ADE_FILES_DISCARD_BODY, &named);
                let (me, handle) = (cx.weak_entity(), window.window_handle());
                ask_discard_saying(title, message, window, cx, move |cx| {
                    handle
                        .update(cx, |_, window, cx| {
                            me.update(cx, |this, cx| this.show(path, at, window, cx))
                                .ok();
                        })
                        .ok();
                });
                return;
            }
        }
        self.show(path, at, window, cx);
    }

    /// Reads the open file again, as a refresh or a returning window asks.
    pub(super) fn reread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.open {
            open.view.update(cx, |view, cx| view.reread(window, cx));
        }
    }

    /// Ends the open file's edit session, dropping its draft.
    fn close(&mut self, cx: &mut App) {
        let Some(open) = self.open.take() else {
            return;
        };
        FileBuffers::shared(cx).update(cx, |buffers, cx| buffers.drop_tab(&open.tab_id, cx));
    }

    fn show(
        &mut self,
        path: String,
        at: Option<Reveal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close(cx);
        let tab_id = format!("ade-file:{}:{path}", self.branch_id);
        FileBuffers::shared(cx).update(cx, |buffers, _| buffers.hold(&tab_id, &self.window_key));
        let io = TaskFileIo {
            branch_id: self.branch_id.clone(),
            path: path.clone(),
        };
        let spec = FileSpec {
            tab_id: tab_id.clone(),
            path: path.clone(),
            prefix: "ade-files",
            mode: if self.host_task {
                Mode::ReadOnly
            } else {
                Mode::Always
            },
            reading: self.reading,
            at,
        };
        let blame = TaskBlame {
            branch_id: io.branch_id.clone(),
            path: io.path.clone(),
        };
        let view = cx.new(|cx| {
            let mut view = FileView::new(spec, Rc::new(io), window, cx);
            view.set_blame_source(Rc::new(blame), None, cx);
            view
        });
        let changed = cx.observe(&view, |_, _, cx| cx.notify());
        let chosen = cx.subscribe(&view, |this: &mut Self, _, event: &FileViewEvent, _| {
            if let FileViewEvent::Reading(reading) = event {
                this.reading = *reading;
            }
        });
        self.open = Some(Open {
            path,
            tab_id,
            view,
            _subscriptions: [changed, chosen],
        });
        cx.notify();
    }
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.open {
            Some(open) => mark(
                "ade-files-viewer",
                div().size_full().child(open.view.clone()),
            )
            .data("path", open.path.clone()),
            None => mark(
                "ade-files-viewer-empty",
                div().size_full().child(
                    empty_state(t(cx, space::ADE_FILES_VIEWER_EMPTY, &[]))
                        .icon("file")
                        .fill(true),
                ),
            ),
        }
    }
}
