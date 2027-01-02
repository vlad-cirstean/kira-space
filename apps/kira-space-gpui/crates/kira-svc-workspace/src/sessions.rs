//! One session a repository: its file service, its `cat-file` pair, and its one running search and
//! name find.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kira_base::sync::unpoisoned;
use kira_files::{FileError, Policy, Service as Files};
use kira_service::Ctx;
use kira_svc_gitclient::Runner;
use kira_svc_gitclient::catfile;
use kira_wire::model::CodeRepo;
use tokio_util::sync::CancellationToken;

use crate::read::MAX_READ_BYTES;

/// A closed session starts nothing: its processes and searches would be out of reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionClosed;

impl fmt::Display for SessionClosed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("codeworkspace: session is closed")
    }
}

impl std::error::Error for SessionClosed {}

#[derive(Default)]
struct State {
    closed: bool,
    catfile: Option<Arc<catfile::Session>>,
    search: Option<CancellationToken>,
    find: Option<CancellationToken>,
}

pub struct Session {
    repo_id: String,
    root: PathBuf,
    git: PathBuf,
    runner: Arc<dyn Runner>,
    state: Mutex<State>,
}

impl Session {
    pub fn new(repo_id: &str, root: &Path, git: &Path, runner: Arc<dyn Runner>) -> Self {
        Self {
            repo_id: repo_id.to_owned(),
            root: root.to_path_buf(),
            git: git.to_path_buf(),
            runner,
            state: Mutex::default(),
        }
    }

    /// The app's id of the repository, not git's.
    pub fn repo_id(&self) -> &str {
        &self.repo_id
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn git(&self) -> &Path {
        &self.git
    }

    pub fn runner(&self) -> Arc<dyn Runner> {
        self.runner.clone()
    }

    /// The files of the worktree: rooted, a link is followed only inside it. Blocks.
    ///
    /// # Errors
    ///
    /// When the root is gone.
    pub fn files(&self) -> Result<Files, FileError> {
        worktree_files(&self.root)
    }

    /// Made at the first diff, so a session without one starts no process.
    ///
    /// # Errors
    ///
    /// [`SessionClosed`].
    pub fn catfile(&self, ctx: &Ctx) -> Result<Arc<catfile::Session>, SessionClosed> {
        let mut state = unpoisoned(self.state.lock());
        if state.closed {
            return Err(SessionClosed);
        }
        let session = state.catfile.get_or_insert_with(|| {
            Arc::new(catfile::Session::new(
                ctx,
                self.runner.clone(),
                self.git.clone(),
                self.root.clone(),
                MAX_READ_BYTES as u64,
            ))
        });
        Ok(session.clone())
    }

    /// Cancels the running search and holds `token` for the new one. On a closed session `token`
    /// is cancelled at once.
    pub fn begin_search(&self, token: &CancellationToken) {
        self.begin(token, |state| &mut state.search);
    }

    /// [`Session::begin_search`] for the name find.
    pub fn begin_find(&self, token: &CancellationToken) {
        self.begin(token, |state| &mut state.find);
    }

    fn begin(
        &self,
        token: &CancellationToken,
        slot: impl FnOnce(&mut State) -> &mut Option<CancellationToken>,
    ) {
        let mut state = unpoisoned(self.state.lock());
        let closed = state.closed;
        let slot = slot(&mut state);
        if let Some(running) = slot.take() {
            running.cancel();
        }
        if closed {
            token.cancel();
        } else {
            *slot = Some(token.clone());
        }
    }

    pub fn is_closed(&self) -> bool {
        unpoisoned(self.state.lock()).closed
    }

    pub fn cancel_search(&self) {
        if let Some(running) = unpoisoned(self.state.lock()).search.take() {
            running.cancel();
        }
    }

    /// Stops the search, the find and the `cat-file` pair, waiting for a read that runs.
    pub async fn close(&self) {
        let catfile = {
            let mut state = unpoisoned(self.state.lock());
            state.closed = true;
            for running in [state.search.take(), state.find.take()]
                .into_iter()
                .flatten()
            {
                running.cancel();
            }
            state.catfile.take()
        };
        if let Some(catfile) = catfile {
            catfile.close().await;
        }
    }
}

/// The file service of a worktree root, which must exist.
pub(crate) fn worktree_files(root: &Path) -> Result<Files, FileError> {
    Files::new(Policy {
        root: Some(root.to_path_buf()),
        existing: true,
        ..Policy::default()
    })
}

/// The open sessions, one a repository id.
pub struct Workspaces {
    runner: Arc<dyn Runner>,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

impl Workspaces {
    pub fn new(runner: Arc<dyn Runner>) -> Self {
        Self {
            runner,
            sessions: Mutex::default(),
        }
    }

    /// The session of `repo`, kept while its root and `git` are the same; else the old one is
    /// closed, so that an edit of `git.path` applies at the next call.
    pub async fn open(&self, repo: &CodeRepo, git: &Path) -> Arc<Session> {
        let root = Path::new(&repo.root);
        let (session, stale) = {
            let mut sessions = unpoisoned(self.sessions.lock());
            match sessions.get(&repo.id) {
                Some(open) if open.root == root && open.git == git => (open.clone(), None),
                _ => {
                    let made = Arc::new(Session::new(&repo.id, root, git, self.runner.clone()));
                    let stale = sessions.insert(repo.id.clone(), made.clone());
                    (made, stale)
                }
            }
        };
        if let Some(stale) = stale {
            stale.close().await;
        }
        session
    }

    /// The open session, which this never makes.
    pub fn peek(&self, id: &str) -> Option<Arc<Session>> {
        unpoisoned(self.sessions.lock()).get(id).cloned()
    }

    pub async fn close(&self, id: &str) {
        let open = unpoisoned(self.sessions.lock()).remove(id);
        if let Some(open) = open {
            open.close().await;
        }
    }

    pub async fn close_all(&self) {
        let open: Vec<_> = unpoisoned(self.sessions.lock()).drain().collect();
        for (_, session) in open {
            session.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use kira_service::testkit::{start, wait};
    use kira_svc_gitclient::UserRunner;

    use super::*;

    fn session(root: &Path) -> Session {
        Session::new("r1", root, Path::new("git"), Arc::new(UserRunner::new()))
    }

    #[test]
    fn a_closed_session_starts_no_catfile() {
        let (_backend, ctx) = start(Vec::new()).expect("backend");
        let dir = tempfile::tempdir().expect("folder");
        let session = session(dir.path());
        let cx = ctx.clone();
        wait(&ctx, async move {
            session.close().await;
            assert_eq!(session.catfile(&cx).err(), Some(SessionClosed));
        })
        .expect("test task");
    }

    #[test]
    fn an_open_session_keeps_one_catfile() {
        let (_backend, ctx) = start(Vec::new()).expect("backend");
        let dir = tempfile::tempdir().expect("folder");
        let session = session(dir.path());
        let first = session.catfile(&ctx).expect("catfile");
        let second = session.catfile(&ctx).expect("catfile");
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn a_search_begun_on_a_closed_session_is_cancelled() {
        let (_backend, ctx) = start(Vec::new()).expect("backend");
        let dir = tempfile::tempdir().expect("folder");
        let session = Arc::new(session(dir.path()));
        let closing = session.clone();
        wait(&ctx, async move { closing.close().await }).expect("test task");
        let token = CancellationToken::new();
        session.begin_search(&token);
        assert!(token.is_cancelled());
    }

    #[test]
    fn a_search_is_cancellable_by_the_next_and_by_cancel() {
        let dir = tempfile::tempdir().expect("folder");
        let session = session(dir.path());
        let first = CancellationToken::new();
        session.begin_search(&first);
        assert!(!first.is_cancelled());
        let second = CancellationToken::new();
        session.begin_search(&second);
        assert!(first.is_cancelled() && !second.is_cancelled());
        session.cancel_search();
        assert!(second.is_cancelled());
    }

    #[test]
    fn a_moved_git_replaces_the_session() {
        let (_backend, ctx) = start(Vec::new()).expect("backend");
        let dir = tempfile::tempdir().expect("folder");
        let repo = CodeRepo {
            id: "r1".into(),
            root: dir.path().display().to_string(),
            ..CodeRepo::default()
        };
        let all = Workspaces::new(Arc::new(UserRunner::new()));
        let cx = ctx.clone();
        wait(&ctx, async move {
            let first = all.open(&repo, Path::new("git")).await;
            let kept = all.open(&repo, Path::new("git")).await;
            assert!(Arc::ptr_eq(&first, &kept));
            let moved = all.open(&repo, Path::new("/opt/git")).await;
            assert!(!Arc::ptr_eq(&first, &moved));
            assert_eq!(first.catfile(&cx).err(), Some(SessionClosed));
        })
        .expect("test task");
    }
}
