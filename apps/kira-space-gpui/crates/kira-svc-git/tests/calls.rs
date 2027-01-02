//! `GitService` over a real backend and a real repository.

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_backend::{Backend, CallError};
use kira_messages::messages::catalog::backend::{
    SPACE_GITRPC_FIELD_UNAVAILABLE_BODY, SPACE_GITRPC_REPO_NOT_OPEN_BODY,
};
use kira_service::{BoxFuture, Ctx, Service, ServiceError, SystemClock, codes, testkit};
use kira_svc_git::{GitService, Options, Settings};
use kira_svc_gitclient::{Discovery, UserRunner, host_locator};
use kira_svc_gitcred::Relay;
use kira_svc_gitsession::{AppGit, Deps, GitSettings, Registry, RepoGit};
use kira_svc_prompts::testkit::rig;
use kira_wire::Method;
use kira_wire::bridge::*;
use kira_wire::channels::GIT_REPO_SETTINGS_CHANGED;
use kira_wire::gitrpc::{RepoSettingsPatchWire, RepoSettingsSnapshot};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use support::Wire;

const WINDOW: &str = "w1";

#[derive(Default)]
struct Fixed {
    git_path: Mutex<String>,
    stored: Mutex<Option<RepoSettingsSnapshot>>,
}

impl Fixed {
    fn current(&self) -> RepoSettingsSnapshot {
        self.stored.lock().unwrap().clone().unwrap_or_else(snapshot)
    }
}

fn snapshot() -> RepoSettingsSnapshot {
    RepoSettingsSnapshot {
        kira_space_graph_page_size: 100,
        kira_space_graph_scope: "all".to_owned(),
        kira_space_stash_show_in_graph: true,
        kira_space_pull_strategy: "auto".to_owned(),
        ..RepoSettingsSnapshot::default()
    }
}

impl Settings for Fixed {
    fn git_path(&self) -> String {
        self.git_path.lock().unwrap().clone()
    }

    fn date_format(&self) -> String {
        "relative".to_owned()
    }

    fn repo(
        &self,
        _: &Ctx,
        _: &str,
    ) -> BoxFuture<'static, Result<RepoSettingsSnapshot, ServiceError>> {
        let current = self.current();
        Box::pin(async { Ok(current) })
    }

    fn set_repo(
        &self,
        _: &Ctx,
        _: &str,
        patch: RepoSettingsPatchWire,
    ) -> BoxFuture<'static, Result<RepoSettingsSnapshot, ServiceError>> {
        let mut after = self.current();
        if let Some(scope) = patch.kira_space_graph_scope {
            after.kira_space_graph_scope = scope;
        }
        if let Some(show) = patch.kira_space_stash_show_in_graph {
            after.kira_space_stash_show_in_graph = show;
        }
        *self.stored.lock().unwrap() = Some(after.clone());
        Box::pin(async { Ok(after) })
    }
}

struct Plain;

impl GitSettings for Plain {
    fn app(&self) -> AppGit {
        AppGit {
            protected_branches: Vec::new(),
            auto_fetch_minutes: 0,
        }
    }

    fn repo(&self, _: &Path) -> RepoGit {
        RepoGit::default()
    }
}

struct App {
    backend: Arc<dyn Backend>,
    ctx: Ctx,
    service: Arc<GitService>,
    settings: Arc<Fixed>,
    /// Holds the context the repository registry lives in.
    sessions: Arc<dyn Backend>,
    folder: tempfile::TempDir,
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .status();
    assert!(status.is_ok_and(|status| status.success()), "git {args:?}");
}

impl App {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (sessions, sessions_ctx) = testkit::start(Vec::new()).unwrap();
        let runner = Arc::new(UserRunner::new());
        let registry = Registry::new(Deps {
            ctx: sessions_ctx,
            runner: runner.clone(),
            log: None,
            broker: None,
            settings: Arc::new(Plain),
            extensions: Vec::new(),
            linger: Duration::ZERO,
        });
        let prompts = rig().unwrap();
        let settings = Arc::new(Fixed::default());
        let service = GitService::new(Options {
            registry,
            discovery: Arc::new(Discovery::new(
                host_locator(),
                runner,
                Arc::new(SystemClock),
            )),
            settings: settings.clone(),
            relay: Relay::new(prompts.router),
            version: "9.9.9".to_owned(),
        });
        let (backend, ctx) = testkit::start(vec![service.clone() as Arc<dyn Service>]).unwrap();
        Self {
            backend,
            ctx,
            service,
            settings,
            sessions,
            folder,
        }
    }

    /// A repository with one commit per subject.
    fn repository(&self, subjects: &[&str]) -> PathBuf {
        let path = self.folder.path().canonicalize().unwrap().join("repo");
        std::fs::create_dir(&path).unwrap();
        git(&path, &["init", "-q"]);
        for (index, subject) in subjects.iter().enumerate() {
            std::fs::write(path.join(format!("file{index}.txt")), subject).unwrap();
            git(&path, &["add", "-A"]);
            git(&path, &["commit", "-qm", subject]);
        }
        path
    }

    fn call<A: Serialize, R: DeserializeOwned>(
        &self,
        method: Method<(A,), R>,
        window: &str,
        params: Value,
    ) -> Result<R, (String, String)>
    where
        A: DeserializeOwned,
    {
        let args: A =
            serde_json::from_value(json!({ "windowKey": window, "params": params })).unwrap();
        self.backend
            .call(method, (args,))
            .wait_blocking()
            .map_err(|error| match error {
                CallError::Remote(error) => (error.code, error.message),
                other => panic!("{other}"),
            })
    }

    /// Opens `path` in `window` and answers the repository's id.
    fn open(&self, window: &str, path: &Path) -> String {
        let opened = self
            .call(GIT_SERVICE_REPO_OPEN, window, json!({ "path": path }))
            .unwrap();
        assert_eq!(opened.kind, "ok");
        opened.repo.unwrap().repo_id
    }

    fn close_window(&self, window: &'static str) {
        let service = self.service.clone();
        testkit::wait(
            &self.ctx,
            async move { service.windows().close(window).await },
        )
        .unwrap();
    }

    fn end(self) {
        self.backend.shutdown();
        self.sessions.shutdown();
    }
}

fn refused<R: std::fmt::Debug>(result: Result<R, (String, String)>, code: &str, message: &str) {
    assert_eq!(result.unwrap_err(), (code.to_owned(), message.to_owned()));
}

#[test]
fn a_repository_is_opened_read_and_closed() {
    let app = App::new();
    let path = app.repository(&["first", "second needle"]);

    let init = app.call(GIT_SERVICE_APP_INIT, WINDOW, json!({})).unwrap();
    assert_eq!(
        (init.server_version.as_str(), init.git.kind.as_str()),
        ("9.9.9", "ok")
    );

    let plain = app.folder.path().to_path_buf();
    let opened = app
        .call(GIT_SERVICE_REPO_OPEN, WINDOW, json!({ "path": plain }))
        .unwrap();
    assert_eq!(opened.kind, "notARepository");

    let repo = app.open(WINDOW, &path);
    let of_repo = json!({ "repoId": repo });
    let refs = app
        .call(GIT_SERVICE_REFS_LIST, WINDOW, of_repo.clone())
        .unwrap();
    assert!(
        serde_json::to_string(&refs)
            .unwrap()
            .contains("refs/heads/main")
    );
    let work = app
        .call(GIT_SERVICE_WORKING_DETAIL, WINDOW, of_repo.clone())
        .unwrap();
    assert!(work.files.is_empty());
    let trees = app
        .call(GIT_SERVICE_WORKTREE_LIST, WINDOW, of_repo.clone())
        .unwrap();
    assert_eq!(trees.worktrees.len(), 1);
    let blame = app
        .call(
            GIT_SERVICE_BLAME_LINE,
            WINDOW,
            json!({ "repoId": repo, "path": "file0.txt", "line": 1 }),
        )
        .unwrap();
    assert!(serde_json::to_string(&blame).unwrap().contains("first"));

    let search = |query: Value| {
        app.call(
            GIT_SERVICE_SEARCH_RUN,
            WINDOW,
            json!({ "repoId": repo, "query": query }),
        )
        .unwrap()
    };
    let found = search(json!({ "text": "needle" }));
    assert_eq!(
        (found.kind.as_str(), found.hits.len(), found.complete),
        ("ok", 1, true)
    );
    let empty = search(json!({ "text": "" }));
    assert_eq!((empty.hits.len(), empty.complete), (0, true));
    let invalid = search(json!({ "text": "(", "regex": true }));
    assert_eq!(invalid.kind, "invalidPattern");

    // A window holds only what it opened itself.
    let not_open = SPACE_GITRPC_REPO_NOT_OPEN_BODY.text();
    let other = app.call(GIT_SERVICE_REFS_LIST, "w2", of_repo.clone());
    refused(other, codes::CONFLICT, &not_open);

    app.call(GIT_SERVICE_REPO_CLOSE, WINDOW, of_repo.clone())
        .unwrap();
    let after = app.call(GIT_SERVICE_REFS_LIST, WINDOW, of_repo.clone());
    refused(after, codes::CONFLICT, &not_open);

    app.close_window(WINDOW);
    let late = app.call(GIT_SERVICE_REPO_OPEN, WINDOW, json!({ "path": path }));
    refused(late, codes::CONFLICT, &not_open);
    app.call(GIT_SERVICE_RESET_WINDOW, WINDOW, json!({}))
        .unwrap();
    app.open(WINDOW, &path);
    app.end();
}

#[test]
fn a_bad_request_is_refused_before_git_runs() {
    let app = App::new();
    let missing = app.call(GIT_SERVICE_REPO_OPEN, WINDOW, json!({ "path": "" }));
    refused(
        missing,
        codes::CONTRACT,
        "gitrpc: repo.open: path is required",
    );
    let option = |field: &str| format!("gitrpc: {field} must not begin with '-'");
    let sha = json!({ "repoId": "/r", "sha": "--output=x", "path": "a" });
    refused(
        app.call(GIT_SERVICE_COMMIT_DETAIL, WINDOW, sha.clone()),
        codes::CONTRACT,
        &option("sha"),
    );
    refused(
        app.call(GIT_SERVICE_COMMIT_FILE_DIFF, WINDOW, sha),
        codes::CONTRACT,
        &option("sha"),
    );
    let rev = json!({ "repoId": "/r", "rev": "-x", "path": "a" });
    refused(
        app.call(GIT_SERVICE_FILE_READ, WINDOW, rev.clone()),
        codes::CONTRACT,
        &option("rev"),
    );
    refused(
        app.call(GIT_SERVICE_FILE_GO_TO_TARGET, WINDOW, rev),
        codes::CONTRACT,
        &option("rev"),
    );
    let push = json!({ "repoId": "/r", "branch": "main", "remote": "--receive-pack=x" });
    refused(
        app.call(GIT_SERVICE_REMOTE_PUSH_PREFLIGHT, WINDOW, push),
        codes::CONTRACT,
        &option("remote"),
    );
    let run = json!({ "repoId": "/r", "kind": "fetch", "remote": "-x" });
    refused(
        app.call(GIT_SERVICE_REMOTE_RUN, WINDOW, run),
        codes::CONTRACT,
        &option("remote"),
    );
    for (missing, op) in [
        (
            app.call(
                GIT_SERVICE_SEARCH_RUN,
                WINDOW,
                json!({ "repoId": "", "query": {} }),
            )
            .map(|_| ()),
            "search.run",
        ),
        (
            app.call(GIT_SERVICE_WORKING_DETAIL, WINDOW, json!({ "repoId": "" }))
                .map(|_| ()),
            "working.detail",
        ),
    ] {
        let message = format!("gitrpc: {op}: repoId is required");
        refused(missing, codes::CONTRACT, &message);
    }
    let blame = app.call(GIT_SERVICE_BLAME_LINE, WINDOW, json!({ "repoId": "/r" }));
    refused(
        blame,
        codes::CONTRACT,
        "gitrpc: blame.line: repoId, path and a 1-based line are required",
    );
    app.end();
}

#[test]
fn the_configured_git_is_the_one_run() {
    let app = App::new();
    let path = app.repository(&["first"]);
    let wrapper = app.folder.path().join("configured-git");
    std::fs::write(&wrapper, "#!/bin/sh\nexec git \"$@\"\n").unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    *app.settings.git_path.lock().unwrap() = wrapper.display().to_string();

    let init = app.call(GIT_SERVICE_APP_INIT, WINDOW, json!({})).unwrap();
    assert_eq!(Path::new(&init.git.path), wrapper);
    app.open(WINDOW, &path);
    app.end();
}

#[test]
fn stashes_are_in_the_graph_as_the_repository_has_it() {
    let app = App::new();
    let path = app.repository(&["first"]);
    std::fs::write(path.join("file0.txt"), "changed").unwrap();
    git(&path, &["stash", "push", "-qm", "parked"]);
    let repo = app.open(WINDOW, &path);
    let search = || {
        let params = json!({ "repoId": repo, "query": { "text": "parked" } });
        app.call(GIT_SERVICE_SEARCH_RUN, WINDOW, params)
            .unwrap()
            .hits
            .len()
    };
    let set = |patch: Value| {
        let params = json!({ "repoId": repo, "patch": patch });
        app.call(GIT_SERVICE_REPO_SETTINGS_SET, WINDOW, params)
            .unwrap();
    };
    assert_eq!(search(), 1);
    set(json!({ "kiraSpace.stash.showInGraph": false }));
    assert_eq!(search(), 0);
    set(json!({ "kiraSpace.stash.showInGraph": true }));
    assert_eq!(search(), 1);
    // The checked-out branch alone does not reach a stash.
    set(json!({ "kiraSpace.graph.scope": "head" }));
    assert_eq!(search(), 0);
    app.end();
}

#[test]
fn a_worktree_is_added_and_removed() {
    let app = App::new();
    let path = app.repository(&["first"]);
    let repo = app.open(WINDOW, &path);
    let main = app
        .call(
            GIT_SERVICE_PREFLIGHT_WORKTREE_REMOVE,
            WINDOW,
            json!({ "repoId": repo, "path": path }),
        )
        .unwrap();
    assert_eq!(main.verdict, "blocked");

    let tree = path.with_file_name("side");
    let new = json!({
        "repoId": repo, "path": tree, "mode": "newBranch", "branch": "topic", "startPoint": "main",
    });
    let add = app
        .call(GIT_SERVICE_PREFLIGHT_WORKTREE_ADD, WINDOW, new)
        .unwrap();
    assert_ne!(add.verdict, "blocked");
    let run = |op: Value| {
        let params = json!({ "repoId": repo, "op": op });
        app.call(GIT_SERVICE_OP_RUN, WINDOW, params).unwrap()
    };
    let added = run(json!({
        "kind": "worktreeAdd", "path": tree, "mode": "newBranch", "name": "topic",
        "branch": "topic", "startPoint": "main",
    }));
    assert!(added.ok, "{added:?}");
    assert!(run(json!({ "kind": "worktreeRemove", "path": tree })).ok);
    assert!(!tree.exists());
    app.end();
}

#[test]
fn an_operation_runs_and_an_unknown_one_is_named() {
    let app = App::new();
    let path = app.repository(&["first"]);
    let repo = app.open(WINDOW, &path);
    let unknown = app.call(
        GIT_SERVICE_OP_RUN,
        WINDOW,
        json!({ "repoId": repo, "op": { "kind": "nonsense" } }),
    );
    let (code, message) = unknown.unwrap_err();
    assert_eq!(code, codes::UNKNOWN_METHOD);
    assert!(message.contains("op.run nonsense"), "{message}");
    app.end();
}

#[test]
fn repository_settings_change_for_every_window() {
    let app = App::new();
    let events = app.backend.events();
    let script = json!({ "repoId": "/r", "patch": { "kiraSpace.worktree.prepareScript": "x" } });
    refused(
        app.call(GIT_SERVICE_REPO_SETTINGS_SET, WINDOW, script),
        codes::READ_ONLY,
        &SPACE_GITRPC_FIELD_UNAVAILABLE_BODY.text(),
    );
    let scope = json!({ "repoId": "/r", "patch": { "kiraSpace.graph.scope": "head" } });
    let after = app
        .call(GIT_SERVICE_REPO_SETTINGS_SET, WINDOW, scope)
        .unwrap();
    assert_eq!(after.kira_space_graph_scope, "head");
    let changed = std::iter::from_fn(|| events.try_recv().ok())
        .find(|event| event.channel == GIT_REPO_SETTINGS_CHANGED.name())
        .expect("no event");
    assert_eq!(changed.window, None);
    app.end();
}

/// The header of the next chunk, its rows decoded as far as a count.
fn graph_open(id: i64, repo: &str, credit: i64) -> Value {
    json!({
        "t": "open", "id": id, "windowKey": WINDOW,
        "params": { "repoId": repo }, "credit": credit,
    })
}

#[test]
fn the_graph_streams_and_a_closed_window_ends_a_stalled_stream() {
    let app = App::new();
    let path = app.repository(&["first", "second"]);
    let repo = app.open(WINDOW, &path);
    // The service's own stream handler, which the join registers on the app's backend.
    let (backend, ctx) = testkit::start(vec![Arc::new(Streaming(app.service.clone()))]).unwrap();
    let wire = Wire::open(backend, ctx);

    wire.send(&graph_open(1, &repo, 4));
    let (chunk, rows) = wire.next();
    assert_eq!(
        (&chunk["t"], &chunk["chunk"]["repoId"]),
        (&json!("chunk"), &json!(repo))
    );
    assert_eq!(chunk["chunk"]["to"], 2);
    assert!(!rows.is_empty());
    assert_eq!(wire.next().0["error"], Value::Null);

    let mut unknown = graph_open(2, &repo, 1);
    unknown["params"]["extra"] = json!(1);
    wire.send(&unknown);
    assert_eq!(wire.next().0["error"]["code"], codes::BAD_REQUEST);

    // Without credit the chunk waits, and the close does not wait for it.
    wire.send(&graph_open(3, &repo, 0));
    wire.quiet();
    app.close_window(WINDOW);
    let (end, _) = wire.next();
    assert_eq!(
        (&end["id"], &end["error"]["code"]),
        (&json!(3), &json!(codes::CONFLICT))
    );

    // A stream of a closed window does not bring its connection back.
    wire.send(&graph_open(4, &repo, 1));
    assert_eq!(wire.next().0["error"]["code"], codes::CONFLICT);
    assert!(app.service.windows().lookup(WINDOW).is_none());
    wire.close().shutdown();
    app.end();
}

struct Streaming(Arc<GitService>);

impl Service for Streaming {
    fn name(&self) -> &'static str {
        "Streaming"
    }

    fn register(self: Arc<Self>, to: &mut kira_service::Registry) {
        to.stream(
            kira_backend::message::StreamName::GitGraph,
            |held: Arc<Self>, ctx, stream| held.0.clone().graph_stream(ctx, stream),
        );
    }
}

#[test]
fn a_window_closing_while_it_opens_stays_closed() {
    let app = App::new();
    let path = app.repository(&["first"]);
    let args = serde_json::from_value(json!({ "windowKey": WINDOW, "params": { "path": path } }));
    let args: GitRepoOpenArgs = args.unwrap();
    let opening = app.backend.call(GIT_SERVICE_REPO_OPEN, (args,));
    app.close_window(WINDOW);
    // Either answer is right; what matters is what is held afterwards.
    let opened = opening.wait_blocking();
    assert!(app.service.windows().lookup(WINDOW).is_none(), "{opened:?}");
    let not_open = SPACE_GITRPC_REPO_NOT_OPEN_BODY.text();
    let late = app.call(GIT_SERVICE_STATUS_GET, WINDOW, json!({ "repoId": path }));
    refused(late, codes::CONFLICT, &not_open);
    app.end();
}
