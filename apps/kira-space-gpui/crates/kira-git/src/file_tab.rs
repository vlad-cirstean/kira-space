//! The `repo-file` and `local-file` tabs: a [`FileView`] plus what it stores on its tab.

use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_core::tabs::kinds::{LOCAL_FILE, REPO_FILE};
use kira_core::tabs::state::{LocalFileState, RepoFileState};
use kira_core::tabs::store::{TabsEvent, TabsStore};
use kira_git_state::client::GitWindow;
use kira_review::file_io::{FileIo, LocalFileIo, RepoFileIo, RevisionFileIo};
use kira_review::file_view::{FileSpec, FileView, FileViewEvent, Mode};
use kira_wire::model::TabRecord;
use serde_json::json;

pub(crate) struct FileTab {
    view: Entity<FileView>,
    tabs: Entity<TabsStore>,
    id: String,
    kind: &'static str,
    _subscriptions: [Subscription; 2],
}

impl FileTab {
    /// `None` for a repository file whose repository is gone.
    pub(crate) fn new(
        tab: &TabRecord,
        window_key: &str,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Option<Entity<Self>> {
        let (kind, spec, io) = if tab.kind == LOCAL_FILE {
            let state: LocalFileState =
                serde_json::from_value(tab.state.clone()).unwrap_or_default();
            let spec = FileSpec {
                tab_id: tab.id.clone(),
                path: tab.path.clone(),
                prefix: "local-file",
                mode: Mode::Always,
                reading: state.markdown_reading,
                reveal_line: state.reveal_line,
            };
            let io: Rc<dyn FileIo> = Rc::new(LocalFileIo {
                path: tab.path.clone(),
            });
            (LOCAL_FILE, spec, io)
        } else {
            let state: RepoFileState =
                serde_json::from_value(tab.state.clone()).unwrap_or_default();
            let repo_id = tab.workspace_id.clone()?;
            let spec = FileSpec {
                tab_id: tab.id.clone(),
                path: tab.path.clone(),
                prefix: "repo-file",
                mode: if state.rev.is_some() {
                    Mode::ReadOnly
                } else {
                    Mode::Toggle
                },
                reading: state.markdown_reading,
                reveal_line: state.reveal_line,
            };
            let path = tab.path.clone();
            let io: Rc<dyn FileIo> = match state.rev {
                None => Rc::new(RepoFileIo { repo_id, path }),
                Some(rev) => {
                    let record = Shared::<CodeRepos>::try_get(cx)?
                        .read(cx)
                        .record(&repo_id)?
                        .clone();
                    let git = GitWindow::of(window_key, cx);
                    let hold = Rc::new(git.update(cx, |git, cx| git.hold(&record.root, cx)));
                    Rc::new(RevisionFileIo {
                        git,
                        hold,
                        repo_id: record.repo_id,
                        rev,
                        path,
                    })
                }
            };
            (REPO_FILE, spec, io)
        };
        let id = tab.id.clone();
        Some(cx.new(|cx| {
            let view = cx.new(|cx| FileView::new(spec, io, window, cx));
            let events = cx.subscribe(&view, Self::on_view);
            let reveals = cx.subscribe_in(&tabs, window, Self::on_tabs);
            Self {
                view,
                tabs,
                id,
                kind,
                _subscriptions: [events, reveals],
            }
        }))
    }

    fn on_view(&mut self, _: Entity<FileView>, event: &FileViewEvent, cx: &mut Context<Self>) {
        let (id, kind) = (self.id.clone(), self.kind);
        self.tabs.update(cx, |tabs, cx| match event {
            FileViewEvent::Promote => tabs.promote(&id, cx),
            FileViewEvent::Reading(reading) => {
                tabs.patch_tab_state(&id, kind, &json!({ "markdownReading": reading }), true, cx);
            }
            // Debounced, so a restored session reopens near the caret.
            FileViewEvent::Cursor(line) => {
                tabs.patch_tab_state(&id, kind, &json!({ "revealLine": line }), true, cx);
            }
            FileViewEvent::Editor => {}
        });
    }

    fn on_tabs(
        &mut self,
        _: &Entity<TabsStore>,
        event: &TabsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let TabsEvent::Reveal { id, reveal } = event
            && *id == self.id
        {
            let line = reveal.line;
            self.view
                .update(cx, |view, cx| view.reveal(line, window, cx));
        }
    }
}

impl Render for FileTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}
