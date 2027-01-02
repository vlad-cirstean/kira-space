//! Both providers through their public surface, over scripted `gh` and `az` runners.

use std::future::Future;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::azure::{self, Azure};
use crate::github::{self, ExecRunner, GitHub, RunError, RunOutput, Runner};
use crate::{BranchLink, GitHostService, Kind, LineComment, Provider, Registry, Repo, Review};
use futures_util::future::BoxFuture;
use kira_backend::Backend;
use kira_process::locate::Located;
use kira_process::probe::{Locator, Output};
use kira_process::tool::ToolError;
use kira_service::{Ctx, testkit};
use tokio_util::sync::CancellationToken;

const GH: &str = "/usr/local/bin/gh";

struct Found(Option<&'static str>);

impl Locator for Found {
    fn locate(&self, _: &str) -> Located {
        Located {
            path: self.0.map(PathBuf::from),
            probed: vec!["a".into(), "b".into()],
        }
    }
}

type Reply = Box<dyn Fn(&[String]) -> Option<RunOutput> + Send + Sync>;

/// Records every call; a reply of `None` waits for the cancel.
struct Gh {
    calls: Mutex<Vec<Vec<String>>>,
    reply: Mutex<Reply>,
}

fn text(stdout: &str) -> RunOutput {
    RunOutput {
        stdout: stdout.into(),
        ..RunOutput::default()
    }
}

fn failed(stderr: &str) -> RunOutput {
    RunOutput {
        stderr: stderr.into(),
        exit_code: 1,
        ..RunOutput::default()
    }
}

/// Answers the probe, and `api` calls with `api`.
fn signed_in(api: impl Fn(&[String]) -> RunOutput + Send + Sync + 'static) -> Arc<Gh> {
    Arc::new(Gh {
        calls: Mutex::default(),
        reply: Mutex::new(Box::new(move |args| {
            Some(match args[0].as_str() {
                "--version" => text("gh version 2.42.0 (2024-01-08)\n"),
                "auth" => text("github.com\n  Logged in to github.com account octocat (keyring)\n"),
                _ => api(args),
            })
        })),
    })
}

impl Gh {
    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }

    fn api_calls(&self) -> Vec<Vec<String>> {
        let mut calls = self.calls();
        calls.retain(|c| c[0] == "api");
        calls
    }

    fn reply_with(&self, reply: impl Fn(&[String]) -> Option<RunOutput> + Send + Sync + 'static) {
        *self.reply.lock().unwrap() = Box::new(reply);
    }
}

impl Runner for Gh {
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        _: &'a Path,
        args: &'a [String],
        _: Duration,
    ) -> BoxFuture<'a, Result<RunOutput, RunError>> {
        self.calls.lock().unwrap().push(args.to_vec());
        let reply = (self.reply.lock().unwrap())(args);
        Box::pin(async move {
            match reply {
                Some(out) => Ok(out),
                None => {
                    cancel.cancelled().await;
                    Err(RunError::Cancelled)
                }
            }
        })
    }
}

fn github(path: Option<&'static str>, runner: Arc<dyn Runner>) -> Arc<GitHub> {
    Arc::new(GitHub::new(github::Options {
        locator: Some(Arc::new(Found(path))),
        runner: Some(runner),
        clock: None,
    }))
}

fn backend() -> (Arc<dyn Backend>, Ctx) {
    testkit::start(Vec::new()).expect("a backend")
}

fn wait<T: Send + 'static>(ctx: &Ctx, work: impl Future<Output = T> + Send + 'static) -> T {
    testkit::wait(ctx, work).expect("the work ended")
}

fn repo(owner: &str, name: &str) -> Repo {
    Repo {
        host: "github.com".into(),
        owner: owner.into(),
        name: name.into(),
    }
}

fn rest_argv(path: &str) -> Vec<String> {
    [
        "api",
        "--hostname",
        "github.com",
        "--method",
        "GET",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "X-GitHub-Api-Version: 2022-11-28",
        path,
    ]
    .map(str::to_owned)
    .into()
}

fn testdata(name: &str) -> String {
    let path = format!("{}/testdata/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("a testdata file")
}

#[test]
fn reads_send_the_exact_argv() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|args| {
        let path = args.last().unwrap();
        let file = if path.contains("/commits/") {
            "commit_pulls.json"
        } else if path.contains("head=") {
            "branch_pulls.json"
        } else {
            "open_pulls_page1.json"
        };
        text(&testdata(file))
    });
    let host = github(Some(GH), runner.clone());
    let call = ctx.child();
    let (commit, branch, open) = wait(&ctx, async move {
        let r = repo("o", "r");
        (
            host.for_commit(&call, &r, "abc123").await.unwrap(),
            host.for_branch(&call, &r, "add-gizmo").await.unwrap(),
            host.open(&call, &r).await.unwrap(),
        )
    });
    assert_eq!(
        runner.api_calls(),
        [
            rest_argv("repos/o/r/commits/abc123/pulls?per_page=10"),
            rest_argv(
                "repos/o/r/pulls?head=o:add-gizmo&state=all&sort=updated&direction=desc&per_page=5"
            ),
            rest_argv("repos/o/r/pulls?state=open&sort=updated&direction=desc&per_page=100&page=1"),
        ]
    );
    assert_eq!(
        (
            commit[0].number,
            commit[0].state.as_str(),
            commit[0].head_sha.as_str()
        ),
        (123, "merged", "abc123")
    );
    assert_eq!((branch[0].number, branch[0].state.as_str()), (456, "draft"));
    assert_eq!(open.iter().map(|p| p.number).collect::<Vec<_>>(), [1]);
}

#[test]
fn a_branch_or_commit_cannot_reshape_the_path() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text("[]"));
    let host = github(Some(GH), runner.clone());
    let call = ctx.child();
    wait(&ctx, async move {
        let r = repo("o", "r");
        host.for_branch(&call, &r, "feature/a+b&c#d").await.unwrap();
        host.for_commit(&call, &r, "../etc/passwd?x=1")
            .await
            .unwrap();
    });
    assert_eq!(
        runner.api_calls(),
        [
            rest_argv(
                "repos/o/r/pulls?head=o:feature%2Fa%2Bb%26c%23d&state=all&sort=updated&direction=desc&per_page=5"
            ),
            rest_argv("repos/o/r/commits/..%2Fetc%2Fpasswd%3Fx=1/pulls?per_page=10"),
        ]
    );
}

#[test]
fn the_open_list_stops_at_three_pages_and_keeps_what_it_has() {
    let full = format!("[{}]", vec![r#"{"number":1}"#; 100].join(","));
    let (_backend, ctx) = backend();
    let page = full.clone();
    let runner = signed_in(move |_| text(&page));
    let host = github(Some(GH), runner.clone());
    let call = ctx.child();
    let found = wait(&ctx, async move { host.open(&call, &repo("o", "r")).await });
    assert_eq!(found.unwrap().len(), 300);
    assert_eq!(runner.api_calls().len(), 3);

    let runner = signed_in(move |args| {
        if args.last().unwrap().ends_with("page=1") {
            text(&full)
        } else {
            failed("gh: (HTTP 502)")
        }
    });
    let host = github(Some(GH), runner);
    let call = ctx.child();
    let found = wait(&ctx, async move { host.open(&call, &repo("o", "r")).await });
    assert_eq!(found.unwrap().len(), 100);
}

#[test]
fn a_gh_that_is_not_ready_is_never_asked() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text("[]"));
    let host = github(None, runner.clone());
    let call = ctx.child();
    let found = wait(&ctx, async move {
        host.for_commit(&call, &repo("o", "r"), "abc").await
    });
    assert_eq!(found.unwrap_err().kind, Kind::NotFound);
    assert!(runner.calls().is_empty());
}

#[test]
fn a_bad_answer_reaches_the_caller_as_its_status() {
    let (_backend, ctx) = backend();
    for (out, kind, reason) in [
        (text("not json"), Kind::Forbidden, "unreadable"),
        (
            failed("gh: Bad credentials (HTTP 401)"),
            Kind::Unauthenticated,
            "gh auth login",
        ),
    ] {
        let runner = signed_in(move |_| out.clone());
        let host = github(Some(GH), runner);
        let call = ctx.child();
        let status = wait(&ctx, async move {
            host.for_commit(&call, &repo("o", "r"), "abc").await
        })
        .unwrap_err();
        assert_eq!(status.kind, kind);
        assert!(status.reason.contains(reason), "{}", status.reason);
    }
}

/// `-F` reads `@` values from files, so only integers may use it.
#[test]
fn writes_keep_text_away_from_the_file_reading_flag() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text("{}"));
    let host = github(Some(GH), runner.clone());
    let call = ctx.child();
    let sha = "a".repeat(40);
    let commit = sha.clone();
    wait(&ctx, async move {
        let r = repo("o", "r");
        let reviews = host.reviews().unwrap();
        let mut review = Review {
            event: "approve".into(),
            body: String::new(),
            commit_sha: commit.clone(),
        };
        reviews.submit_review(&call, &r, 7, &review).await.unwrap();
        review.event = "requestChanges".into();
        review.body = "@alice fix this".into();
        reviews.submit_review(&call, &r, 7, &review).await.unwrap();
        reviews.comment(&call, &r, 7, "@bob thanks").await.unwrap();
        let lines = host.line_comments().unwrap();
        for (start, end) in [(3, 5), (4, 4)] {
            let comment = LineComment {
                path: "src/a.ts".into(),
                start,
                end,
                end_column: 0,
                commit_sha: commit.clone(),
                body: "@alice why?".into(),
            };
            lines
                .comment_on_lines(&call, &r, 7, &comment)
                .await
                .unwrap();
        }
    });
    let calls = runner.api_calls();
    let fields = |at: usize| -> Vec<(String, String)> {
        calls[at][10..]
            .chunks(2)
            .map(|p| (p[0].clone(), p[1].clone()))
            .collect()
    };
    let field = |flag: &str, value: String| (flag.to_owned(), value);
    assert_eq!(calls[0][4], "POST");
    assert_eq!(calls[0][9], "repos/o/r/pulls/7/reviews");
    assert_eq!(
        fields(0),
        [
            field("-f", "event=APPROVE".into()),
            field("-f", format!("commit_id={sha}")),
        ]
    );
    assert_eq!(
        fields(1),
        [
            field("-f", "event=REQUEST_CHANGES".into()),
            field("-f", format!("commit_id={sha}")),
            field("-f", "body=@alice fix this".into()),
        ]
    );
    assert_eq!(calls[2][9], "repos/o/r/issues/7/comments");
    assert_eq!(fields(2), [field("-f", "body=@bob thanks".into())]);
    assert_eq!(calls[3][9], "repos/o/r/pulls/7/comments");
    let common = |line: &str| {
        vec![
            field("-f", "body=@alice why?".into()),
            field("-f", format!("commit_id={sha}")),
            field("-f", "path=src/a.ts".into()),
            field("-f", "side=RIGHT".into()),
            field("-F", line.into()),
        ]
    };
    let mut range = common("line=5");
    range.push(field("-F", "start_line=3".into()));
    range.push(field("-f", "start_side=RIGHT".into()));
    assert_eq!(fields(3), range);
    assert_eq!(fields(4), common("line=4"));
}

#[test]
fn a_write_that_timed_out_is_not_sent_again() {
    struct Slow(Mutex<u32>);
    impl Runner for Slow {
        fn run<'a>(
            &'a self,
            _: &'a CancellationToken,
            _: &'a Path,
            args: &'a [String],
            _: Duration,
        ) -> BoxFuture<'a, Result<RunOutput, RunError>> {
            let out = match args[0].as_str() {
                "--version" => Ok(text("gh version 2.42.0\n")),
                "auth" => Ok(text("")),
                _ => {
                    *self.0.lock().unwrap() += 1;
                    Err(RunError::Timeout)
                }
            };
            Box::pin(async move { out })
        }
    }
    let (_backend, ctx) = backend();
    let runner = Arc::new(Slow(Mutex::new(0)));
    let host = github(Some(GH), runner.clone());
    let call = ctx.child();
    let status = wait(&ctx, async move {
        let reviews = host.reviews().unwrap();
        reviews.comment(&call, &repo("o", "r"), 7, "hi").await
    })
    .unwrap_err();
    assert!(
        status.reason.contains("may have been recorded"),
        "{}",
        status.reason
    );
    assert_eq!(*runner.0.lock().unwrap(), 1);
}

#[test]
fn the_probe_classifies_and_keeps_the_answer() {
    let (_backend, ctx) = backend();
    let status_of = |host: Arc<GitHub>| {
        let call = ctx.child();
        wait(
            &ctx,
            async move { host.status(&call, &repo("o", "r")).await },
        )
    };

    let missing = status_of(github(None, signed_in(|_| text(""))));
    assert_eq!((missing.kind, missing.probed.len()), (Kind::NotFound, 2));

    let runner = signed_in(|_| text(""));
    let host = github(Some(GH), runner.clone());
    let ok = status_of(host.clone());
    assert_eq!(
        (ok.kind, ok.version.as_str(), ok.account.as_str()),
        (Kind::Ok, "2.42.0", "octocat")
    );
    status_of(host);
    let started: Vec<String> = runner.calls().iter().map(|c| c.join(" ")).collect();
    assert_eq!(
        started,
        ["--version", "auth status --hostname github.com"],
        "version first, one probe for two reads"
    );

    let runner = signed_in(|_| text(""));
    runner.reply_with(|args| {
        Some(match args[0].as_str() {
            "--version" => text("gh version 2.42.0\n"),
            _ => failed("You are not logged into any GitHub hosts.\n"),
        })
    });
    let refused = status_of(github(Some(GH), runner));
    assert_eq!(refused.kind, Kind::Unauthenticated);
    assert!(refused.reason.contains("gh auth login"));

    for version in [text("garbage\n"), failed("")] {
        let runner = signed_in(|_| text(""));
        runner.reply_with(move |_| Some(version.clone()));
        let bad = status_of(github(Some(GH), runner.clone()));
        assert_eq!(bad.kind, Kind::NotFound);
        assert_eq!(
            runner.calls().len(),
            1,
            "no sign-in check without a version"
        );
    }
}

#[test]
fn a_cancelled_probe_is_not_kept() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text(""));
    runner.reply_with(|_| None);
    let host = github(Some(GH), runner.clone());
    let (call, cancel) = ctx.cancellable();
    cancel.cancel();
    let first = host.clone();
    let status = wait(
        &ctx,
        async move { first.status(&call, &repo("o", "r")).await },
    );
    assert_eq!(status.kind, Kind::NotFound);

    runner.reply_with(|args| {
        Some(match args[0].as_str() {
            "--version" => text("gh version 2.42.0\n"),
            _ => text(""),
        })
    });
    let call = ctx.child();
    let status = wait(
        &ctx,
        async move { host.status(&call, &repo("o", "r")).await },
    );
    assert_eq!(status.kind, Kind::Ok);
}

fn script(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::OpenOptionsExt as _;

    let path = dir.join("fake-gh");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o755)
        .open(&path)
        .unwrap();
    file.write_all(body.as_bytes()).unwrap();
    path
}

fn run_script(
    ctx: &Ctx,
    runner: ExecRunner,
    path: PathBuf,
    args: &[&str],
    timeout: Duration,
) -> Result<RunOutput, RunError> {
    let args: Vec<String> = args.iter().map(|&a| a.into()).collect();
    wait(ctx, async move {
        runner
            .run(&CancellationToken::new(), &path, &args, timeout)
            .await
    })
}

#[test]
fn the_real_runner_passes_the_environment_and_the_exit() {
    let (_backend, ctx) = backend();
    let dir = tempfile::tempdir().unwrap();
    let path = script(
        dir.path(),
        "#!/bin/sh\nprintf %s \"$1\"\nprintf '|%s|%s' \"$GH_PROMPT_DISABLED\" \"$NO_COLOR\" >&2\nexit 3\n",
    );
    let runner = ExecRunner::default();
    let out = run_script(&ctx, runner, path, &["hello"], Duration::from_secs(30)).unwrap();
    assert_eq!(
        (out.stdout.as_slice(), out.stderr.as_slice(), out.exit_code),
        (b"hello".as_slice(), b"|1|1".as_slice(), 3)
    );
}

#[test]
fn a_timeout_kills_the_whole_group() {
    let (_backend, ctx) = backend();
    let dir = tempfile::tempdir().unwrap();
    let child = dir.path().join("child");
    let body = format!(
        "#!/bin/sh\nsleep 30 &\necho $! > '{}'\nwait\n",
        child.display()
    );
    let path = script(dir.path(), &body);
    let started = ctx.clock().now().timestamp();
    let ran = run_script(
        &ctx,
        ExecRunner::default(),
        path,
        &[],
        Duration::from_millis(500),
    );
    assert!(matches!(ran, Err(RunError::Timeout)), "{ran:?}");
    let took = ctx.clock().now().timestamp().duration_since(started);
    assert!(took.as_secs() < 10, "{took:?}");
    let pid = std::fs::read_to_string(&child).unwrap();
    let status = format!("/proc/{}/stat", pid.trim());
    // Gone, or a zombie no one reaped yet.
    for _ in 0..200 {
        match std::fs::read_to_string(&status) {
            Ok(stat) if !stat.contains(") Z ") => std::thread::sleep(Duration::from_millis(10)),
            _ => return,
        }
    }
    panic!("the child of gh is still running");
}

#[test]
fn a_page_over_the_cap_is_refused_as_too_large() {
    let body = "x".repeat(48 << 10);
    let pull = format!(r#"{{"number":1,"title":"t","state":"open","body":"{body}"}}"#);
    let page = format!("[{}]", vec![pull; 100].join(","));
    assert!(page.len() > 4 << 20);
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("page.json");
    std::fs::write(&fixture, page).unwrap();
    let path = script(
        dir.path(),
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n--version) echo 'gh version 2.42.0';;\napi) cat '{}';;\nesac\n",
            fixture.display()
        ),
    );
    let path: &'static str = Box::leak(path.to_string_lossy().into_owned().into_boxed_str());

    let (_backend, ctx) = backend();
    let read = |runner: ExecRunner| {
        let host = github(Some(path), Arc::new(runner));
        let call = ctx.child();
        wait(&ctx, async move { host.open(&call, &repo("o", "r")).await })
    };
    assert_eq!(read(ExecRunner::default()).unwrap().len(), 300);
    let refused = read(ExecRunner::with_max_stdout(1 << 20)).unwrap_err();
    assert_eq!(refused.kind, Kind::Forbidden);
    assert!(refused.reason.contains("too large"), "{}", refused.reason);
}

#[test]
fn github_remote_forms() {
    let host = github(None, signed_in(|_| text("")));
    for (url, host_name) in [
        ("https://github.com/owner/repo.git", "github.com"),
        ("https://github.com/owner/repo", "github.com"),
        (
            "http://github.example.com/owner/repo.git",
            "github.example.com",
        ),
        ("ssh://git@github.com/owner/repo.git", "github.com"),
        (
            "ssh://git@ghe.example.com:2222/owner/repo.git",
            "ghe.example.com",
        ),
        ("git@github.com:owner/repo.git", "github.com"),
        ("git@github.com:owner/repo", "github.com"),
        ("git://github.com/owner/repo.git", "github.com"),
        ("https://vlad@github.com/owner/repo.git", "github.com"),
        (
            "https://x-access-token:TOKEN@github.com/owner/repo",
            "github.com",
        ),
        ("https://GitHub.com/owner/repo", "github.com"),
        (
            "https://git.corp.example/owner/repo.git",
            "git.corp.example",
        ),
        ("git@github.com:owner/repo?x=1", "github.com"),
        ("git@github.com:owner/repo#frag", "github.com"),
        ("git@github.com:owner/repo.git?x=1", "github.com"),
    ] {
        let want = Repo {
            host: host_name.into(),
            owner: "owner".into(),
            name: "repo".into(),
        };
        assert_eq!(host.parse_remote(url), Some(want), "{url}");
    }
    for url in [
        "",
        "not a url at all",
        "https://github.com",
        "https://github.com/",
        "https://github.com/onlyowner",
        "https://github.com/group/subgroup/repo",
        "git@github.com",
        "ftp://github.com/owner/repo",
    ] {
        assert_eq!(host.parse_remote(url), None, "{url}");
    }
}

#[test]
fn github_branch_links() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text(""));
    let host = github(Some(GH), runner);
    let call = ctx.child();
    let probe = host.clone();
    let enterprise = Repo {
        host: "ghes.example.com".into(),
        owner: "acme".into(),
        name: "api".into(),
    };
    let signed = enterprise.clone();
    wait(&ctx, async move { probe.status(&call, &signed).await });

    let base = repo("acme", "api");
    let pull = |number| {
        Some(BranchLink {
            repo: base.clone(),
            number,
            ..BranchLink::default()
        })
    };
    let issue = Some(BranchLink {
        issue: true,
        ..pull(5).unwrap()
    });
    let tree = |path: &str| {
        Some(BranchLink {
            repo: base.clone(),
            tree_path: path.into(),
            ..BranchLink::default()
        })
    };
    let rows = vec![
        ("https://github.com/acme/api/pull/12", pull(12)),
        ("https://github.com/acme/api/pull/12/files", pull(12)),
        (
            "https://github.com/acme/api/pull/12/commits?x=1#a",
            pull(12),
        ),
        ("https://github.com/acme/api/pull/12/", pull(12)),
        ("https://github.com/acme/api/pull/12/changes", pull(12)),
        (
            "https://github.com/acme/api/pull/12/changes/abc123",
            pull(12),
        ),
        (
            "https://github.com/acme/api/pull/12/files/abc..def",
            pull(12),
        ),
        ("https://github.com/acme/api/pull/12/files/", pull(12)),
        (
            "https://github.com/acme/api/pull/12/commits/abc123",
            pull(12),
        ),
        ("https://github.com/acme/api/pull/12/checks/9", None),
        ("https://github.com/acme/api/pull/12/foo", None),
        (
            "https://github.com/acme/api/tree/feat/x/src",
            tree("feat/x/src"),
        ),
        ("https://github.com/acme/api/tree/feat%2Fx", tree("feat/x")),
        ("https://github.com/acme/api/tree/", None),
        ("https://github.com/acme/api/issues/5/", issue.clone()),
        ("https://github.com/acme/api/tree/main/", tree("main")),
        ("https://github.com/acme/api/issues/5", issue),
        ("http://github.com/acme/api/pull/12", pull(12)),
        ("https://example.com/acme/api/pull/12", None),
        (
            "https://ghes.example.com/acme/api/pull/3",
            Some(BranchLink {
                repo: enterprise,
                number: 3,
                ..BranchLink::default()
            }),
        ),
        ("https://github.com/acme/api.git/pull/12", pull(12)),
        ("https://github.com/a/b/c/pull/12", None),
        ("https://github.com/acme/api/pull/0", None),
        ("https://github.com/acme/api/pull/+1", None),
        ("https://github.com/acme/api/pull/%zz", None),
        (
            "https://github.com/acme/../pull/1",
            Some(BranchLink {
                repo: repo("acme", ".."),
                number: 1,
                ..BranchLink::default()
            }),
        ),
        ("https://github.com:443/acme/api/pull/12", None),
    ];
    let call = ctx.child();
    wait(&ctx, async move {
        let links = host.branch_links().unwrap();
        for (raw, want) in rows {
            // `http` is upgraded by the registry, not by the provider.
            let want = if raw.starts_with("http://") {
                None
            } else {
                want
            };
            assert_eq!(links.parse_branch_link(&call, raw).await, want, "{raw}");
        }
    });
}

#[test]
fn a_pasted_link_has_one_spelling() {
    let registry = Registry::new(vec![github(None, signed_in(|_| text("")))]);
    const CANON: &str = "https://github.com/acme/api/issues/7";
    let kept = format!("{CANON}?x=1#issuecomment-1");
    let azure = "https://dev.azure.com/org/proj/_git/repo/pullrequest/5";
    for (raw, want) in [
        (CANON, CANON),
        (&*format!("  {CANON}\n"), CANON),
        (&*format!("<{CANON}>"), CANON),
        ("http://github.com/acme/api/issues/7", CANON),
        ("https://GitHub.com/acme/api/issues/7", CANON),
        ("https://www.github.com/acme/api/issues/7", CANON),
        ("www.github.com/acme/api/issues/7", CANON),
        ("github.com/acme/api/issues/7", CANON),
        ("GitHub.com/acme/api/issues/7", CANON),
        (&*kept, &*kept),
        ("acme/api#7", CANON),
        ("PROJ-12", "PROJ-12"),
        ("feat/login", "feat/login"),
        ("a b/c#1", "a b/c#1"),
        (azure, azure),
        // A pasted project name keeps its space; a host takes none.
        (
            " <https://dev.azure.com/org/My Project/_git/repo/pullrequest/5> ",
            "https://dev.azure.com/org/My Project/_git/repo/pullrequest/5",
        ),
        ("https://%zz", "https://%zz"),
    ] {
        assert_eq!(registry.normalize_link(raw), want, "{raw}");
    }
}

#[test]
fn an_enterprise_link_is_read_once_gh_has_listed_the_host() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text(""));
    runner.reply_with(|args| {
        Some(match args[0].as_str() {
            "--version" => text("gh version 2.42.0\n"),
            _ => text("github.com\n  Logged in\nghe.acme.test\n  Logged in\n"),
        })
    });
    let host = github(Some(GH), runner);
    const GHES: &str = "https://ghe.acme.test/acme/api/issues/3";
    assert_eq!(host.parse_link(GHES), None, "gh was not asked yet");
    let mut tries = 0;
    loop {
        let (probe, call) = (host.clone(), ctx.child());
        let found = wait(&ctx, async move {
            let links = probe.branch_links().unwrap();
            links.parse_branch_link(&call, GHES).await
        });
        if found.is_some() {
            break;
        }
        tries += 1;
        assert!(tries < 5_000, "never claimed");
        std::thread::sleep(Duration::from_millis(1));
    }
    let link = host.parse_link(GHES).unwrap();
    assert_eq!(
        (link.kind.as_str(), link.r#ref.as_str()),
        ("issue", "api#3")
    );
    assert_eq!(
        host.parse_link("https://github.com/acme/api/tree/main"),
        None
    );
    let tab = host.parse_link("https://github.com/acme/api/pull/9/files");
    assert_eq!(tab.unwrap().kind, "changeRequest");
}

#[test]
fn only_a_change_request_address_of_a_known_host_opens() {
    let (_backend, ctx) = backend();
    let runner = signed_in(|_| text(""));
    let host = github(Some(GH), runner);
    let (probe, call) = (host.clone(), ctx.child());
    wait(&ctx, async move {
        let enterprise = Repo {
            host: "ghe.example.com".into(),
            owner: "o".into(),
            name: "r".into(),
        };
        probe.status(&call, &enterprise).await
    });
    let registry = Arc::new(Registry::new(vec![
        host,
        Arc::new(Azure::new(azure::Options::default())),
    ]));
    let call = ctx.child();
    wait(&ctx, async move {
        for (url, opens) in [
            ("https://github.com/owner/repo/pull/42", true),
            ("https://ghe.example.com/owner/repo/pull/42", true),
            ("https://dev.azure.com/o/p/_git/r/pullrequest/4", true),
            ("https://evil.example.com/owner/repo/pull/42", false),
            ("http://ghe.example.com/owner/repo/pull/42", false),
            ("https://ghe.example.com/owner/repo/issues/42", false),
            ("https://github.com/owner/repo/pull/42/files", false),
            ("https://github.com.evil/owner/repo/pull/42", false),
            ("https://github.com\\@evil/owner/repo/pull/42", false),
            ("file://github.com/owner/repo/pull/42", false),
            ("file:///Applications/Calculator.app", false),
            ("javascript:alert(1)", false),
        ] {
            assert_eq!(
                registry.is_change_request_url(&call, url).await,
                opens,
                "{url}"
            );
        }
        let service = GitHostService::new(registry);
        let refused = service
            .open_change_request_url(&call, "file:///tmp/x".into())
            .await
            .unwrap_err();
        assert!(refused.message.contains("pull request"), "{refused:?}");
    });
}

fn azure_host(runner: Arc<dyn azure::Runner>) -> Azure {
    Azure::new(azure::Options {
        locator: Some(Arc::new(Found(Some("/usr/local/bin/az")))),
        runner: Some(runner),
        clock: None,
    })
}

#[derive(Default)]
struct Az(Mutex<Vec<String>>);

impl azure::Runner for Az {
    fn run<'a>(
        &'a self,
        _: CancellationToken,
        _: &'a Path,
        args: &'a [String],
    ) -> BoxFuture<'a, Result<Output, ToolError>> {
        let line = args.join(" ");
        self.0.lock().unwrap().push(line.clone());
        let stdout = match () {
            () if line.starts_with("version") => testdata("version.json"),
            () if line.starts_with("account") => "someone@acme.test\n".into(),
            () if line.starts_with("devops configure") => testdata("configure_list.txt"),
            () if line.starts_with("repos pr list") => testdata("pr_list.json"),
            () => "[]".into(),
        };
        Box::pin(async move {
            Ok(Output {
                stdout: stdout.into_bytes(),
                ..Output::default()
            })
        })
    }
}

#[test]
fn az_calls_name_their_organization() {
    let (_backend, ctx) = backend();
    let runner = Arc::new(Az::default());
    let host = azure_host(runner.clone());
    let call = ctx.child();
    let (status, found) = wait(&ctx, async move {
        let cli = host.cli().unwrap().cli_status(&call, false).await;
        let r = Repo {
            host: "dev.azure.com".into(),
            owner: "acme/Web App".into(),
            name: "api".into(),
        };
        (cli, host.for_branch(&call, &r, "feature/login").await)
    });
    assert_eq!(
        (status.kind, status.account.as_str()),
        (Kind::Ok, "someone@acme.test")
    );
    assert!(found.unwrap().windows(2).all(|w| w[0].number > w[1].number));
    let calls = runner.0.lock().unwrap().clone();
    let tail = " --org https://dev.azure.com/acme --detect false --only-show-errors -o json";
    assert_eq!(
        calls[..4],
        [
            "version --only-show-errors -o json".to_owned(),
            "devops configure --list --only-show-errors".to_owned(),
            format!("devops project list --top 1{tail}"),
            "account show --query user.name -o tsv --only-show-errors".to_owned(),
        ]
    );
    let list = calls.last().unwrap();
    assert!(
        list.starts_with("repos pr list --project Web App --repository api --query "),
        "{list}"
    );
    assert!(
        list.ends_with(&format!(
            " --source-branch=refs/heads/feature/login --status all --top 5{tail}"
        )),
        "{list}"
    );
}

/// `az` would read the file `notes/todo` for a bare `@notes/todo`.
#[test]
fn az_never_gets_a_branch_it_reads_as_a_file() {
    let (_backend, ctx) = backend();
    let runner = Arc::new(Az::default());
    let host = azure_host(runner.clone());
    let call = ctx.child();
    wait(&ctx, async move {
        let r = Repo {
            host: "dev.azure.com".into(),
            owner: "acme/Web App".into(),
            name: "api".into(),
        };
        host.for_branch(&call, &r, "@notes/todo").await
    })
    .unwrap();
    let calls = runner.0.lock().unwrap().clone();
    let list = calls.last().unwrap();
    assert!(
        list.contains(" --source-branch=refs/heads/@notes/todo "),
        "{list}"
    );
}

/// GitHub nulls what it cannot read beside its errors.
#[test]
fn a_null_review_or_commit_does_not_lose_the_page() {
    let (_backend, ctx) = backend();
    let pull = |number: i64, reviews: &str, commits: &str| {
        format!(
            r#"{{"number":{number},"state":"OPEN","latestOpinionatedReviews":{{"nodes":{reviews}}},"commits":{{"nodes":{commits}}}}}"#
        )
    };
    let body = format!(
        r#"{{"data":{{"repository":{{"pullRequests":{{"pageInfo":{{"endCursor":"c","hasNextPage":false}},"nodes":[{},{}]}}}}}},"errors":[{{"message":"timeout"}}]}}"#,
        pull(1, r#"[null,{"state":"APPROVED"}]"#, "[null]"),
        pull(2, "null", "null"),
    );
    let host = github(Some(GH), signed_in(move |_| text(&body)));
    let call = ctx.child();
    let page = wait(&ctx, async move {
        let sync = host.sync().unwrap();
        sync.page(&call, &repo("o", "r"), "", 100).await
    })
    .unwrap();
    let got: Vec<_> = page
        .items
        .iter()
        .map(|c| (c.number, &*c.review_decision, &*c.checks_state))
        .collect();
    assert_eq!(got, [(1, "APPROVED", ""), (2, "", "")]);
    assert_eq!(page.end_cursor, "c");
}

#[test]
fn azure_remote_forms() {
    let host = azure_host(Arc::new(Az::default()));
    let good = Repo {
        host: "dev.azure.com".into(),
        owner: "acme/Web App".into(),
        name: "api".into(),
    };
    for raw in [
        "https://dev.azure.com/acme/Web%20App/_git/api",
        "https://acme@dev.azure.com/acme/Web%20App/_git/api",
        "https://dev.azure.com/acme/Web%20App/_git/api.git",
        "https://acme.visualstudio.com/Web%20App/_git/api",
        "https://acme.visualstudio.com/DefaultCollection/Web%20App/_git/api",
        "git@ssh.dev.azure.com:v3/acme/Web%20App/api",
        "acme@vs-ssh.visualstudio.com:v3/acme/Web%20App/api",
        "ssh://git@ssh.dev.azure.com:22/v3/acme/Web%20App/api",
        "ssh://git@ssh.dev.azure.com/v3/acme/Web%20App/api",
        "ssh://acme@acme.visualstudio.com:22/Web%20App/_ssh/api",
    ] {
        assert_eq!(host.parse_remote(raw), Some(good.clone()), "{raw}");
    }
    for raw in [
        "https://eve@dev.azure.com/acme/Web%20App/_git/api",
        "https://dev.azure.com/acme/_git/api",
        "https://a.b.visualstudio.com/P/_git/api",
        "git@github.com:acme/api.git",
        "git@ssh.dev.azure.com:v3/acme/api",
        "ssh://git@ssh.dev.azure.com:2222/v3/acme/Web%20App/api",
        "https://dev.azure.com/acme/Web App/_git/api",
        r"https://dev.azure.com/acme/Web\App/_git/api",
        "https://dev.azure.com/acme/Web%0aApp/_git/api",
        "https://dev.azure.com/acme/Web%2fApp/_git/api",
        "https://dev.azure.com/acme//_git/api",
        "https://github.com/acme/api",
        "https://dev.azure.com/acme/Web%20App/_git/api?x=1",
        "git://dev.azure.com/acme/Web%20App/_git/api",
        "https://dev.azure.com:8443/acme/Web%20App/_git/api",
    ] {
        assert_eq!(host.parse_remote(raw), None, "{raw}");
    }
}

#[test]
fn azure_links() {
    let (_backend, ctx) = backend();
    let host = azure_host(Arc::new(Az::default()));
    let call = ctx.child();
    wait(&ctx, async move {
        let links = host.branch_links().unwrap();
        let repo = |name: &str| Repo {
            host: "dev.azure.com".into(),
            owner: "acme/Web App".into(),
            name: name.into(),
        };
        let pull = |number| {
            Some(BranchLink {
                repo: repo("api"),
                number,
                ..BranchLink::default()
            })
        };
        let tree = |path: &str| {
            Some(BranchLink {
                repo: repo("api"),
                tree_path: path.into(),
                ..BranchLink::default()
            })
        };
        let item = Some(BranchLink {
            repo: repo(""),
            number: 55,
            issue: true,
            ..BranchLink::default()
        });
        const BASE: &str = "https://dev.azure.com/acme/Web%20App";
        let rows = [
            (
                format!("{BASE}/_git/api/pullrequest/12"),
                Some("api!12"),
                pull(12),
            ),
            (
                format!("{BASE}/_git/api/pullrequest/12/?_a=files"),
                Some("api!12"),
                pull(12),
            ),
            (
                "https://acme.visualstudio.com/DefaultCollection/Web%20App/_git/api/pullrequest/7"
                    .into(),
                Some("api!7"),
                pull(7),
            ),
            (
                format!("{BASE}/_git/api?version=GBfeature%2Flogin"),
                None,
                tree("feature/login"),
            ),
            (
                format!("{BASE}/_git/api?path=%2Fsrc%2Fmain.go&version=GBmain"),
                None,
                tree("main"),
            ),
            (format!("{BASE}/_git/api?version=GTv1"), None, None),
            (format!("{BASE}/_git/api"), None, None),
            (
                format!("{BASE}/_workitems/edit/55?x=1#y"),
                Some("#55"),
                item,
            ),
            (format!("{BASE}/_git/api/pullrequest/x"), None, None),
            (
                "http://dev.azure.com/acme/Web%20App/_git/api/pullrequest/12".into(),
                None,
                None,
            ),
            ("https://github.com/acme/api/pull/12".into(), None, None),
            ("not a url".into(), None, None),
        ];
        for (raw, reference, branch) in rows {
            let link = host.parse_link(&raw).map(|l| l.r#ref);
            assert_eq!(link.as_deref(), reference, "{raw}");
            assert_eq!(links.parse_branch_link(&call, &raw).await, branch, "{raw}");
        }

        // What the provider composes, it reads back.
        for (owner, name) in [("acme/Web App", "api"), ("acme/Plain", "my repo")] {
            let composed = Repo {
                owner: owner.into(),
                ..repo(name)
            };
            let url = host.change_request_url(&composed, 12);
            let registry = Registry::new(vec![Arc::new(Azure::new(azure::Options::default()))]);
            assert!(registry.is_change_request_url(&call, &url).await, "{url}");
            let found = links.parse_branch_link(&call, &url).await.unwrap();
            assert_eq!((found.repo, found.number), (composed.clone(), 12));
            assert!(host.parse_link(&url).is_some());
            let branch = host.branch_url(&composed, "feature/a b");
            let found = links.parse_branch_link(&call, &branch).await.unwrap();
            assert_eq!(
                (found.repo, found.tree_path.as_str()),
                (composed.clone(), "feature/a b")
            );
            assert_eq!(host.parse_remote(&host.repo_url(&composed)), Some(composed));
        }
        let registry = Registry::new(vec![Arc::new(Azure::new(azure::Options::default()))]);
        for bad in [
            "https://dev.azure.com.evil/acme/P/_git/api/pullrequest/12",
            "https://dev.azure.com:8443/acme/P/_git/api/pullrequest/12",
            "https://user@dev.azure.com/acme/P/_git/api/pullrequest/12",
            "http://dev.azure.com/acme/P/_git/api/pullrequest/12",
            "https://dev.azure.com/acme/P/_apis/git/repositories/api/pullRequests/12",
            "https://dev.azure.com/acme/P/_git/api/pullrequest/12/extra",
        ] {
            assert!(!registry.is_change_request_url(&call, bad).await, "{bad}");
        }
    });
}
