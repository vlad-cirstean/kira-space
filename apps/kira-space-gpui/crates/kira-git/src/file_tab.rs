//! The `repo-file` and `local-file` tabs: a [`FileView`] plus what it stores on its tab.

use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_core::tabs::kinds::{LOCAL_FILE, REPO_FILE, REPO_GRAPH};
use kira_core::tabs::repo::Reveal as Caret;
use kira_core::tabs::state::{LocalFileState, RepoFileState};
use kira_core::tabs::store::{TabsEvent, TabsStore};
use kira_core::work::blame::{BlameStatus, blame_status};
use kira_git_state::client::GitWindow;
use kira_git_state::session::GitSessions;
use kira_review::blame::{BlameSource, GitBlame};
use kira_review::file_io::{FileIo, LocalFileIo, RepoFileIo, RevisionFileIo};
use kira_review::file_view::{FileSpec, FileView, FileViewEvent, Mode, Reveal};
use kira_wire::model::TabRecord;
use serde_json::json;

/// Whether tab `id` just became the one its slot shows; `shown` holds the last answer.
pub(crate) fn came_to_front(tabs: &TabsStore, id: &str, shown: &mut bool) -> bool {
    let now = tabs
        .tab(id)
        .is_some_and(|tab| tabs.active_id(&tabs.key_of(tab)) == Some(id));
    let was = std::mem::replace(shown, now);
    now && !was
}

pub(crate) struct FileTab {
    view: Entity<FileView>,
    tabs: Entity<TabsStore>,
    id: String,
    kind: &'static str,
    /// The tab is the one its slot shows.
    shown: bool,
    /// The window's blame readout, its claim by this tab and what a click on it reveals.
    status: Entity<BlameStatus>,
    claim: u64,
    reveal: Option<Reveal>,
    _subscriptions: [Subscription; 4],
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
        let mut blame = None;
        let asked = tabs.update(cx, |tabs, _| tabs.take_reveal(&tab.id));
        let (kind, spec, io) = if tab.kind == LOCAL_FILE {
            let state: LocalFileState =
                serde_json::from_value(tab.state.clone()).unwrap_or_default();
            let spec = FileSpec {
                tab_id: tab.id.clone(),
                path: tab.path.clone(),
                prefix: "local-file",
                mode: Mode::Always,
                reading: state.markdown_reading,
                at: asked.or_else(|| state.reveal_line.map(Caret::line)),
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
                at: asked.or_else(|| state.reveal_line.map(Caret::line)),
            };
            let path = tab.path.clone();
            // The worktree view works without a repository record; a revision and blame need one.
            let held = Shared::<CodeRepos>::try_get(cx)
                .and_then(|repos| repos.read(cx).record(&repo_id).cloned())
                .filter(|record| !record.repo_id.is_empty())
                .map(|record| {
                    let git = GitWindow::of(window_key, cx);
                    let hold = Rc::new(git.update(cx, |git, cx| git.hold(&record.root, cx)));
                    (git, hold, record.repo_id)
                });
            blame = held.as_ref().map(|(git, hold, git_repo_id)| {
                let reveal = reveal_in_graph(window_key, &repo_id, hold.path(), tabs.clone());
                let source = Rc::new(GitBlame {
                    git: git.clone(),
                    hold: hold.clone(),
                    repo_id: git_repo_id.clone(),
                    rev: state.rev.clone().unwrap_or_default(),
                    path: path.clone(),
                }) as Rc<dyn BlameSource>;
                (source, reveal)
            });
            let io: Rc<dyn FileIo> = match state.rev {
                None => Rc::new(RepoFileIo { repo_id, path }),
                Some(rev) => {
                    let (git, hold, git_repo_id) = held?;
                    Rc::new(RevisionFileIo {
                        git,
                        hold,
                        repo_id: git_repo_id,
                        rev,
                        path,
                    })
                }
            };
            (REPO_FILE, spec, io)
        };
        let id = tab.id.clone();
        let status = blame_status(window_key, cx);
        Some(cx.new(|cx| {
            let view = cx.new(|cx| FileView::new(spec, io, window, cx));
            let reveal = blame.as_ref().map(|(_, reveal)| reveal.clone());
            if let Some((blame, reveal)) = blame {
                view.update(cx, |view, cx| {
                    view.set_blame_source(blame, Some(reveal), cx)
                });
            }
            let events = cx.subscribe(&view, Self::on_view);
            let reveals = cx.subscribe_in(&tabs, window, Self::on_tabs);
            let showing = cx.observe_in(&tabs, window, Self::follow_shown);
            let blamed = cx.observe(&view, |this: &mut Self, _, cx| this.publish_blame(cx));
            cx.on_release(|this: &mut Self, cx| {
                let claim = this.claim;
                this.status.update(cx, |status, cx| {
                    status.release(claim);
                    cx.notify();
                });
            })
            .detach();
            let mut tab = Self {
                view,
                tabs,
                id,
                kind,
                shown: true,
                status,
                claim: 0,
                reveal,
                _subscriptions: [events, reveals, showing, blamed],
            };
            tab.claim_blame(cx);
            tab
        }))
    }

    /// Rereads a file whose tab comes back to the front.
    fn follow_shown(
        &mut self,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if came_to_front(tabs.read(cx), &self.id, &mut self.shown) {
            self.view.update(cx, |view, cx| view.reread(window, cx));
            self.claim_blame(cx);
        }
    }

    /// Takes the window's blame readout, as the tab its slot shows.
    fn claim_blame(&mut self, cx: &mut Context<Self>) {
        let reveal = self.reveal.clone();
        self.claim = self.status.update(cx, |status, cx| {
            cx.notify();
            status.claim(reveal)
        });
        // A claim keeps the line of the owner before it.
        self.publish_blame(cx);
    }

    fn publish_blame(&mut self, cx: &mut Context<Self>) {
        let line = self.view.read(cx).blame_line(cx);
        let claim = self.claim;
        self.status.update(cx, |status, cx| {
            if status.publish(claim, line) {
                cx.notify();
            }
        });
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
        tabs: &Entity<TabsStore>,
        event: &TabsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let TabsEvent::Reveal { id, reveal } = event
            && *id == self.id
        {
            let at = *reveal;
            tabs.update(cx, |tabs, _| tabs.take_reveal(id));
            self.view.update(cx, |view, cx| view.reveal(at, window, cx));
        }
    }
}

impl Render for FileTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

/// Opens the repository's graph tab on a commit.
fn reveal_in_graph(
    window_key: &str,
    code_repo_id: &str,
    root: &str,
    tabs: Entity<TabsStore>,
) -> Reveal {
    let (window_key, repo_id, root) = (
        window_key.to_owned(),
        code_repo_id.to_owned(),
        root.to_owned(),
    );
    Rc::new(move |sha, cx| {
        let session = GitSessions::of(&window_key, &repo_id, &root, cx);
        session.update(cx, |session, cx| session.request_reveal(sha, cx));
        tabs.update(cx, |tabs, cx| {
            tabs.ensure_workspace_shell(&repo_id, cx);
            let graph = tabs
                .tabs_for_workspace(&repo_id)
                .iter()
                .find(|tab| tab.kind == REPO_GRAPH)
                .map(|tab| tab.id.clone());
            if let Some(graph) = graph {
                tabs.activate(&graph, cx);
            }
        });
    })
}
