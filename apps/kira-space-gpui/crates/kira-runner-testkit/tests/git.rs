//! Git over a runner link: one-off runs and pack streams both ways.

mod common;
#[cfg(test)]
mod serial;

#[cfg(test)]
mod cases {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures_util::future::join_all;
    use kira_base::sync::lock;
    use kira_process::{Env, Group, Kill, Options, Sink, Stdin, own_env};
    use kira_runner_client::{Conn, Error, drive, serve_pack};
    use kira_runner_proto::message::{self, CODE_BAD_REQUEST, CODE_NO_SESSION, Message};
    use kira_runner_proto::message::{MAX_GIT_STDIN, MAX_GIT_STDOUT, SERVICE_UPLOAD_PACK};
    use kira_runner_proto::write_frame;
    use kira_runner_testkit::client::{MemStore, client, pipe_spec, unix};
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::program::{self, Kind, Peer, PeerOptions};
    use kira_runner_testkit::seeds;
    use tempfile::TempDir;
    use tokio::time::timeout;
    use tokio_util::sync::CancellationToken;

    use crate::common::{Running, run};
    use crate::serial::test;

    const LIMIT: Duration = Duration::from_secs(60);
    const IDENT: [&str; 4] = [
        "GIT_AUTHOR_NAME=t",
        "GIT_AUTHOR_EMAIL=t@t",
        "GIT_COMMITTER_NAME=t",
        "GIT_COMMITTER_EMAIL=t@t",
    ];

    /// Git on this machine, with a home and a global config of its own and no system config.
    struct Git {
        temp: TempDir,
        vars: Env,
    }

    impl Git {
        fn new() -> Self {
            let temp = tempfile::tempdir().expect("temp dir");
            let home = temp.path().join("home");
            fs::create_dir_all(&home).expect("home");
            let config = home.join("gitconfig");
            fs::write(&config, "[user]\n\tname = t\n\temail = t@t\n").expect("gitconfig");
            let mut vars: Env = vec![
                ("HOME".into(), home.into()),
                ("GIT_CONFIG_GLOBAL".into(), config.into()),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ("GIT_TERMINAL_PROMPT".into(), "0".into()),
                ("LC_ALL".into(), "C".into()),
            ];
            for pair in IDENT {
                let (name, value) = pair.split_once('=').expect("pair");
                vars.push((name.into(), value.into()));
            }
            Self { temp, vars }
        }

        /// The exit code and everything git said.
        async fn attempt(
            &self,
            dir: &Path,
            args: &[&str],
            extra: &[(&str, String)],
        ) -> (i32, String) {
            let mut env = own_env();
            env.extend(self.vars.iter().cloned());
            env.extend(
                extra
                    .iter()
                    .map(|(name, value)| (name.into(), value.into())),
            );
            let argv: Vec<OsString> = ["git"].iter().chain(args).map(OsString::from).collect();
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let mut keep_out = |bytes: &[u8]| out.extend_from_slice(bytes);
            let mut keep_err = |bytes: &[u8]| err.extend_from_slice(bytes);
            let options = Options {
                dir: Some(dir),
                env,
                group: Group::Group,
                stdin: Stdin::Null,
                stdout: Sink::Each(&mut keep_out),
                stderr: Sink::Each(&mut keep_err),
                timeout: Some(LIMIT),
                grace: Duration::from_secs(1),
                kill: Kill::Term,
                on_start: None,
            };
            let exit = kira_process::run(&CancellationToken::new(), &argv, options)
                .await
                .expect("git runs");
            out.extend(err);
            (exit.code, String::from_utf8_lossy(&out).trim().to_owned())
        }

        /// What a git that must succeed said.
        async fn ok(&self, dir: &Path, args: &[&str]) -> String {
            let (code, out) = self.attempt(dir, args, &[]).await;
            assert_eq!(code, 0, "git {args:?}: {out}");
            out
        }

        fn folder(&self) -> PathBuf {
            tempfile::tempdir_in(self.temp.path())
                .expect("folder")
                .keep()
        }

        /// A repository on `main` with one commit of `kb` KiB of random bytes, so its pack is
        /// that large.
        async fn repo(&self, kb: usize) -> PathBuf {
            let dir = self.folder();
            self.ok(&dir, &["init", "-q", "-b", "main"]).await;
            let mut rng = seeds::rng(kb as u64);
            let blob: Vec<u8> = std::iter::repeat_with(|| rng.u8(..))
                .take(kb << 10)
                .collect();
            fs::write(dir.join("data.bin"), blob).expect("blob");
            self.ok(&dir, &["add", "."]).await;
            self.ok(&dir, &["commit", "-q", "-m", "one"]).await;
            dir
        }

        async fn bare(&self) -> PathBuf {
            let dir = self.folder();
            self.ok(&dir, &["init", "-q", "--bare", "-b", "main"]).await;
            dir
        }
    }

    /// The helper binary. Read at run time: `cargo check` sets no `env!` for it.
    fn helper() -> String {
        std::env::var("CARGO_BIN_EXE_runner-suite-helper").expect("the helper's path from cargo")
    }

    fn text(path: &Path) -> &str {
        path.to_str().expect("a UTF-8 path")
    }

    /// The desktop repositories the client serves, by id.
    type Repos = Arc<Mutex<HashMap<String, PathBuf>>>;

    /// The desktop side: a client that answers pack streams.
    struct Desk {
        client: Running,
        state: PathBuf,
        repos: Repos,
        /// The released program, whose `pack-bridge` a git on the host runs.
        runner: PathBuf,
    }

    impl Desk {
        async fn new(state: &Path, serves: bool) -> Self {
            let repos = Repos::default();
            let held = repos.clone();
            let store = Arc::new(MemStore::default());
            let client = run(client(Arc::new(unix(state)), store, |config| {
                if !serves {
                    return;
                }
                config.options.on_peer_stream = Some(Arc::new(move |first, mut stream, cancel| {
                    let held = held.clone();
                    Box::pin(async move {
                        let Message::PackStream(request) = first else {
                            return;
                        };
                        let dir = lock(&held).get(&request.repo).cloned();
                        match dir {
                            // The host's git reports how the exchange ended.
                            Some(dir) => {
                                serve_pack(&cancel, &request, &mut stream, &dir).await.ok();
                            }
                            None => {
                                let unknown = message::Error {
                                    code: CODE_NO_SESSION.to_owned(),
                                    message: format!("unknown repo {}", request.repo),
                                    ..message::Error::default()
                                };
                                write_frame(&mut stream, &unknown.into()).await.ok();
                            }
                        }
                    })
                }));
            }));
            client.wait().await.expect("link");
            Self {
                client,
                state: state.to_owned(),
                repos,
                runner: program::runner(Kind::Released).await.expect("runner"),
            }
        }

        async fn link(&self) -> Conn {
            self.client.wait().await.expect("link")
        }

        /// Runs git on the runner host through the link.
        async fn host_git(&self, dir: &Path, args: &[&str]) -> message::GitResult {
            let spec = message::GitExec {
                dir: text(dir).to_owned(),
                args: args.iter().map(|&arg| arg.to_owned()).collect(),
                env: IDENT.map(str::to_owned).to_vec(),
                ..message::GitExec::default()
            };
            let link = self.link().await;
            timeout(LIMIT, link.git_exec(spec))
                .await
                .expect("git exec in time")
                .expect("git exec")
        }

        /// The `ext::` URL a desktop git uses to reach `repo` on the host through the daemon.
        fn host_url(&self, repo: &Path) -> String {
            let (state, repo) = (text(&self.state), text(repo));
            format!("ext::{} pack-client {state} %S {repo}", helper())
        }

        /// The `ext::` URL a host git uses to reach the desktop repository `id`.
        fn desktop_url(&self, id: &str) -> String {
            format!("ext::{} pack-bridge %S desktop:{id}", text(&self.runner))
        }

        /// Fetches `main` of the host repository into `mirror` over a pack stream.
        async fn fetch_host(
            &self,
            git: &Git,
            mirror: &Path,
            host: &Path,
            extra: &[(&str, String)],
        ) -> (i32, String) {
            let url = self.host_url(host);
            let args = [
                "-c",
                "protocol.ext.allow=always",
                "fetch",
                &url,
                "+refs/heads/main:refs/heads/main",
            ];
            git.attempt(mirror, &args, extra).await
        }
    }

    /// Runs `body` beside a daemon whose environment is git's, and closes the daemon after it.
    async fn with_daemon(git: &Git, mut options: PeerOptions, body: impl AsyncFnOnce(&Path)) {
        options.vars.extend(git.vars.iter().cloned());
        let state = git.temp.path().join("state");
        let (peer, driver) = Peer::start(&state, options).await.expect("daemon");
        drive(driver, async {
            body(&state).await;
            peer.close().await.expect("daemon closed");
        })
        .await;
    }

    /// [`with_daemon`] with a desktop that serves pack streams.
    fn with_desk(body: impl AsyncFnOnce(&Git, &Desk)) {
        test(async || {
            let git = Git::new();
            with_daemon(&git, PeerOptions::default(), async |state| {
                let desk = Desk::new(state, true).await;
                body(&git, &desk).await;
                desk.client.close().await;
            })
            .await;
        });
    }

    fn assert_refused<T>(result: Result<T, Error>, what: &str) {
        match result {
            Err(Error::Runner(error)) if error.code == CODE_BAD_REQUEST => {}
            other => panic!("{what}: want a badRequest refusal, got {:?}", other.err()),
        }
    }

    #[test]
    fn git_exec() {
        with_desk(async |git, desk| {
            let repo = git.repo(2).await;
            let log = desk.host_git(&repo, &["log", "--format=%s"]).await;
            assert_eq!(log.code, 0, "{log:?}");
            assert_eq!(String::from_utf8_lossy(&log.stdout).trim(), "one");
            let failed = desk.host_git(&repo, &["checkout", "no-such-branch"]).await;
            let said = String::from_utf8_lossy(&failed.stderr);
            assert!(
                failed.code != 0 && said.contains("no-such-branch"),
                "{failed:?}"
            );
            let big = git.repo(800).await;
            let cut = desk.host_git(&big, &["show", "HEAD:data.bin"]).await;
            assert!(cut.truncated, "output past the cap is flagged");
            assert_eq!(cut.stdout.len(), MAX_GIT_STDOUT);

            let dir = text(&repo).to_owned();
            let spec = |dir: &str, args: &[&str]| message::GitExec {
                dir: dir.to_owned(),
                args: args.iter().map(|&arg| arg.to_owned()).collect(),
                ..message::GitExec::default()
            };
            let mut foreign = spec(&dir, &["status"]);
            foreign.env = vec!["PATH=/x".to_owned()];
            let mut oversize = spec(&dir, &["status"]);
            oversize.stdin = vec![0; MAX_GIT_STDIN + 1];
            let refused = [
                ("relative dir", spec("x", &["status"])),
                ("missing dir", spec(&format!("{dir}/none"), &["status"])),
                ("no args", spec(&dir, &[])),
                ("foreign env", foreign),
                ("oversize", oversize),
            ];
            for (what, spec) in refused {
                let link = desk.link().await;
                assert_refused(link.git_exec(spec).await, what);
            }
        });
    }

    #[test]
    fn pack_both_ways() {
        with_desk(async |git, desk| {
            let host = git.repo(64).await;
            let mirror = git.bare().await;
            let (code, out) = desk.fetch_host(git, &mirror, &host, &[]).await;
            assert_eq!(code, 0, "desktop fetch from host: {out}");
            let tip = git.ok(&host, &["rev-parse", "main"]).await;
            assert_eq!(git.ok(&mirror, &["rev-parse", "main"]).await, tip);

            // The host pulls a desktop commit through a reverse stream.
            let desktop = git.repo(32).await;
            lock(&desk.repos).insert("r1".to_owned(), desktop.clone());
            let host_bare = git.bare().await;
            let url = desk.desktop_url("r1");
            let args = [
                "-c",
                "protocol.ext.allow=always",
                "fetch",
                &url,
                "+refs/heads/main:refs/heads/main",
            ];
            let fetched = desk.host_git(&host_bare, &args).await;
            let said = String::from_utf8_lossy(&fetched.stderr);
            assert_eq!(fetched.code, 0, "host fetch from desktop: {said}");
            let tip = git.ok(&desktop, &["rev-parse", "main"]).await;
            assert_eq!(git.ok(&host_bare, &["rev-parse", "main"]).await, tip);
            git.ok(&host_bare, &["fsck", "--strict"]).await;

            // receive-pack: the desktop pushes into the host repository.
            git.ok(&desktop, &["commit", "-q", "--allow-empty", "-m", "two"])
                .await;
            let url = desk.host_url(&host_bare);
            let args = [
                "-c",
                "protocol.ext.allow=always",
                "push",
                &url,
                "main:refs/heads/pushed",
            ];
            git.ok(&desktop, &args).await;
            let tip = git.ok(&desktop, &["rev-parse", "main"]).await;
            assert_eq!(git.ok(&host_bare, &["rev-parse", "pushed"]).await, tip);
        });
    }

    #[test]
    fn pack_refusals() {
        with_desk(async |git, desk| {
            let empty = git.folder();
            let link = desk.link().await;
            let shell = link.pack_stream("git-shell", text(&empty), "").await;
            assert_refused(shell, "an unlisted service");
            let none = link
                .pack_stream(SERVICE_UPLOAD_PACK, text(&empty), "")
                .await;
            assert_refused(none, "a directory that is no repository");
            let relative = link.pack_stream(SERVICE_UPLOAD_PACK, "rel", "").await;
            assert!(matches!(relative, Err(Error::Runner(_))), "a relative repo");
            let repo = git.repo(1).await;
            let odd = link
                .pack_stream(SERVICE_UPLOAD_PACK, text(&repo), "bad value!")
                .await;
            assert!(matches!(odd, Err(Error::Runner(_))), "a malformed protocol");

            // A host cannot push into a desktop repository: a reverse stream serves upload-pack
            // only.
            let desktop = git.repo(2).await;
            lock(&desk.repos).insert("r2".to_owned(), desktop.clone());
            let source = git.repo(2).await;
            let url = desk.desktop_url("r2");
            let args = [
                "-c",
                "protocol.ext.allow=always",
                "push",
                &url,
                "main:refs/heads/injected",
            ];
            let pushed = desk.host_git(&source, &args).await;
            assert_ne!(pushed.code, 0, "a host push to the desktop: {pushed:?}");
            let verify = ["rev-parse", "--verify", "-q", "refs/heads/injected"];
            let (code, out) = git.attempt(&desktop, &verify, &[]).await;
            assert_ne!(code, 0, "the host's push created a ref: {out}");

            // An unknown desktop id comes back through the daemon's bridge as the desktop's error.
            let url = desk.desktop_url("nope");
            let args = [
                "-c",
                "protocol.ext.allow=always",
                "fetch",
                &url,
                "+refs/heads/main:refs/heads/main",
            ];
            let bare = git.bare().await;
            let fetched = desk.host_git(&bare, &args).await;
            let said = String::from_utf8_lossy(&fetched.stderr);
            assert!(
                fetched.code != 0 && said.contains("unknown repo nope"),
                "{said}"
            );
        });
    }

    #[test]
    fn bridge_desktop_offline() {
        test(async || {
            let git = Git::new();
            with_daemon(&git, PeerOptions::default(), async |state| {
                // No peer role: the daemon has no desktop.
                let desk = Desk::new(state, false).await;
                let url = desk.desktop_url("r1");
                let args = ["-c", "protocol.ext.allow=always", "fetch", &url];
                let fetched = desk.host_git(&git.bare().await, &args).await;
                let said = String::from_utf8_lossy(&fetched.stderr);
                assert!(
                    fetched.code != 0 && said.contains("desktop offline"),
                    "{said}"
                );
                desk.client.close().await;
            })
            .await;
        });
    }

    /// The pack stream is cut at a seeded byte offset. The fetch fails without moving a ref, and a
    /// repeat over a clean link finishes.
    #[test]
    fn pack_interrupted() {
        with_desk(async |git, desk| {
            let host = git.repo(512).await;
            seeds::each("pack_interrupted", 6, async |_, mut rng| {
                let mirror = git.bare().await;
                let cut = 200 + rng.usize(0..300 << 10);
                let extra = [("KIRA_PACKTEST_CUT", cut.to_string())];
                let (code, out) = desk.fetch_host(git, &mirror, &host, &extra).await;
                assert_ne!(code, 0, "a cut at {cut} bytes: {out}");
                let verify = ["rev-parse", "--verify", "-q", "refs/heads/main"];
                let (code, out) = git.attempt(&mirror, &verify, &[]).await;
                assert_ne!(code, 0, "a failed fetch moved a ref: {out}");
                let (code, out) = desk.fetch_host(git, &mirror, &host, &[]).await;
                assert_eq!(code, 0, "repeat fetch: {out}");
                assert_eq!(
                    git.ok(&mirror, &["rev-parse", "main"]).await,
                    git.ok(&host, &["rev-parse", "main"]).await
                );
                git.ok(&mirror, &["fsck", "--strict"]).await;
            })
            .await
            .expect("seeds");
        });
    }

    /// A first fetch fails and the host moves on; the next fetch brings the whole history.
    #[test]
    fn pack_resumed() {
        with_desk(async |git, desk| {
            let host = git.repo(256).await;
            let mirror = git.bare().await;
            let extra = [("KIRA_PACKTEST_CUT", "4000".to_owned())];
            let (code, out) = desk.fetch_host(git, &mirror, &host, &extra).await;
            assert_ne!(code, 0, "a cut fetch: {out}");
            git.ok(&host, &["commit", "-q", "--allow-empty", "-m", "two"])
                .await;
            let (code, out) = desk.fetch_host(git, &mirror, &host, &[]).await;
            assert_eq!(code, 0, "{out}");
            assert_eq!(git.ok(&mirror, &["rev-list", "--count", "main"]).await, "2");
            let (code, out) = desk.fetch_host(git, &mirror, &host, &[]).await;
            assert_eq!(code, 0, "a fetch with nothing new: {out}");
        });
    }

    /// Every stream gets a service process of its own, so the same fetch many times at once
    /// against one host repository and one mirror leaves the mirror valid.
    #[test]
    fn pack_duplicated() {
        with_desk(async |git, desk| {
            let host = git.repo(256).await;
            let mirror = git.bare().await;
            let storm = (0..6).map(|_| desk.fetch_host(git, &mirror, &host, &[]));
            for (code, out) in join_all(storm).await {
                assert!(code == 0 || out.contains("lock"), "{code}: {out}");
            }
            let (code, out) = desk.fetch_host(git, &mirror, &host, &[]).await;
            assert_eq!(code, 0, "fetch after the storm: {out}");
            git.ok(&mirror, &["fsck", "--strict"]).await;
        });
    }

    fn script(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(path, body).expect("script");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("mode");
    }

    /// The daemon resolves the user environment once: a hook git starts, and a session spawned
    /// without `env`, find a tool only the login shell's `PATH` holds.
    #[test]
    fn git_exec_user_env() {
        test(async || {
            let git = Git::new();
            let work = git.folder();
            let tools = work.join("tools");
            let marker = work.join("hook-ran");
            let tool = format!(
                "#!/bin/sh\nif [ -e \"$PWD/.block\" ]; then echo 'pre-commit blocked by hooktool' >&2; \
                 exit 1; fi\ntouch {}\n",
                text(&marker)
            );
            script(&tools.join("hooktool"), &tool);
            let shell = work.join("fakesh");
            let login = format!(
                "#!/bin/sh\nPATH=\"{}:$PATH\"; export PATH\nexec /bin/sh -c \"$4\"\n",
                text(&tools)
            );
            script(&shell, &login);
            let options = PeerOptions {
                env: "probe".to_owned(),
                vars: vec![("SHELL".into(), shell.into())],
                ..PeerOptions::default()
            };
            with_daemon(&git, options, async |state| {
                let desk = Desk::new(state, false).await;
                let repo = git.repo(1).await;
                let hooks = work.join("hooks");
                script(
                    &hooks.join("pre-commit"),
                    "#!/usr/bin/env sh\nexec hooktool\n",
                );
                git.ok(&repo, &["config", "core.hooksPath", text(&hooks)])
                    .await;
                let commit = async |name: &str| {
                    fs::write(repo.join(name), name).expect("file");
                    git.ok(&repo, &["add", name]).await;
                    desk.host_git(&repo, &["commit", "-q", "-m", name]).await
                };

                let first = commit("a").await;
                let said = String::from_utf8_lossy(&first.stderr);
                assert_eq!(first.code, 0, "{said}");
                assert!(marker.exists(), "the hook did not find hooktool");

                fs::write(repo.join(".block"), b"").expect("block");
                let blocked = commit("b").await;
                let said = String::from_utf8_lossy(&blocked.stderr);
                assert_eq!(blocked.code, 1, "{said}");
                assert!(said.contains("pre-commit blocked by hooktool"), "{said}");

                // A session without `env` gets the user environment.
                let found = work.join("where");
                let lookup = format!("command -v hooktool > {}", text(&found));
                desk.client
                    .start(pipe_spec("env1", &lookup))
                    .await
                    .expect("start");
                let session = desk
                    .client
                    .open("env1", Arc::new(Ledger::default()))
                    .await
                    .expect("open");
                timeout(Duration::from_secs(20), session.done())
                    .await
                    .expect("session to end");
                let got = fs::read_to_string(&found).expect("where");
                assert_eq!(got.trim(), text(&tools.join("hooktool")));
                desk.client.close().await;
            })
            .await;
        });
    }
}
