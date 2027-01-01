//! The profile on a real Seatbelt.

#![cfg(target_os = "macos")]

#[cfg(test)]
mod seatbelt {
    use std::fs;
    use std::net::TcpListener;
    use std::path::Path;
    use std::process::{Command, Output};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use kira_base::clock::SystemClock;
    use kira_svc_agents::claude::Claude;
    use kira_svc_agents::lookup::{Environ, LoginShell, Lookup};
    use kira_svc_agents::sandbox::Sandboxed;
    use kira_svc_sandbox::denials::{Denial, Hub};
    use kira_svc_sandbox::launch;
    use kira_svc_sandbox::owner::NetworkMode;
    use kira_svc_sandbox::policy::{Access, Policy, PolicyInput, resolve};
    use kira_svc_sandbox::profile::profile;
    use kira_svc_sandbox::runtime::Runtime;
    use kira_svc_sandbox::watcher::{System, UnifiedLog, Watcher};
    use tokio_util::sync::CancellationToken;

    /// A fake home with a repo and a linked worktree on `task/a`.
    struct Machine {
        _temp: tempfile::TempDir,
        root: String,
        home: String,
        repo: String,
        wt: String,
        policy: Policy,
        runtime: Runtime,
    }

    const COMMIT: [&str; 6] = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "commit.gpgsign=false",
    ];

    fn git(dir: &str, args: &[&str]) {
        let status = Command::new("git")
            .args(COMMIT)
            .args(args)
            .current_dir(dir)
            .status()
            .expect("git");
        assert!(status.success(), "git {args:?}");
    }

    fn claude(home: &str) -> Runtime {
        let environ: Environ = Arc::new(Vec::new);
        let lookup = Arc::new(Lookup::new(environ, Arc::new(LoginShell)));
        let agent: Arc<dyn Sandboxed> = Arc::new(Claude::new(lookup, Vec::new()));
        Runtime {
            home: home.to_owned(),
            agent: agent.sandbox_needs(Path::new(home), None),
            provider: Some(agent),
            ..Runtime::default()
        }
    }

    impl Machine {
        fn new() -> Self {
            let temp = tempfile::tempdir().expect("temporary folder");
            let root = fs::canonicalize(temp.path()).expect("real path");
            let root = root.to_str().expect("text path").to_owned();
            let (home, repo, wt) = (
                format!("{root}/home"),
                format!("{root}/repo"),
                format!("{root}/wt"),
            );
            for dir in [&format!("{home}/specs"), &repo, &format!("{root}/usertemp")] {
                fs::create_dir_all(dir).expect("folder");
            }
            fs::write(format!("{home}/secret.txt"), "s").expect("file");
            fs::write(format!("{home}/specs/a.md"), "spec").expect("file");
            git(&repo, &["init", "-q", "-b", "main"]);
            fs::write(format!("{repo}/f.txt"), "1").expect("file");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-q", "-m", "init"]);
            git(&repo, &["branch", "other"]);
            git(&repo, &["worktree", "add", "-q", "-b", "task/a", &wt]);
            let runtime = Runtime {
                user_temp: format!("{root}/usertemp"),
                ..claude(&home)
            };
            let mut machine = Self {
                _temp: temp,
                root,
                home,
                repo,
                wt,
                policy: Policy::default(),
                runtime,
            };
            let input = PolicyInput {
                read: vec![format!("{}/specs", machine.home)],
                ..machine.input("r1", &[&machine.wt])
            };
            machine.resolve(&input);
            machine
        }

        fn input(&self, run_id: &str, worktrees: &[&str]) -> PolicyInput {
            PolicyInput {
                run_id: run_id.to_owned(),
                access: Access::Write,
                worktrees: worktrees.iter().map(|path| (*path).to_owned()).collect(),
                network: NetworkMode::On,
                scratch: format!("{}/scratch", self.root),
                cache: format!("{}/cache", self.root),
                ..PolicyInput::default()
            }
        }

        fn resolve(&mut self, input: &PolicyInput) {
            self.policy = resolve(input, &self.runtime).expect("policy").0;
        }

        /// `sandbox-exec` running `script` under the profile.
        fn command(&self, script: &str) -> Command {
            let path = format!("{}/profile.sb", self.policy.scratch);
            let text = profile(&self.policy, &self.runtime).expect("profile");
            fs::write(&path, text).expect("profile file");
            let mut command = Command::new("/usr/bin/sandbox-exec");
            command
                .args(["-f", &path, "/bin/sh", "-c", script])
                .current_dir(&self.policy.run_dir)
                .envs(launch::env(&self.policy, &self.runtime, None))
                .env("HOME", &self.home);
            command
        }

        fn run(&self, script: &str) -> Output {
            self.command(script).output().expect("sandbox-exec")
        }

        fn passes(&self, script: &str) {
            let output = self.run(script);
            let said = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{script}: {said}");
        }

        fn denies(&self, script: &str) {
            assert!(!self.run(script).status.success(), "{script}: not denied");
        }
    }

    #[test]
    fn enforce_write_access() {
        let m = Machine::new();
        m.passes(
            "echo hi > a.txt && git add a.txt && git -c user.name=t -c user.email=t@t commit -q -m c \
             && git -c user.name=t -c user.email=t@t commit -q --amend -m c2",
        );
        m.passes("echo x > $TMPDIR/t.txt");
        m.denies(&format!("echo x > {}/outside.txt", m.repo));
        m.denies(&format!("echo x > {}/new.txt", m.home));
        m.denies(&format!("cat {}/secret.txt", m.home));
        m.passes(&format!("cat {}/specs/a.md", m.home));
        m.denies(&format!("echo x > {}/specs/b.md", m.home));
        m.passes("git branch x && git checkout -q -b y && git tag v1");
        m.denies(&format!("echo x > {}/denied.txt", m.home));
    }

    #[test]
    fn enforce_read_access() {
        let mut m = Machine::new();
        m.policy.access = Access::Read;
        let written = std::mem::take(&mut m.policy.write);
        m.policy.read.extend(written);
        m.denies("echo x > a.txt");
        m.passes("cat f.txt && echo x > $TMPDIR/s.txt && git status --short >/dev/null");
    }

    #[test]
    fn enforce_network_off() {
        let mut m = Machine::new();
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let port = listener.local_addr().expect("address").port();
        m.policy.network = NetworkMode::Off;
        m.policy.ports = vec![port];
        m.passes(&format!("/usr/bin/nc -z 127.0.0.1 {port}"));
        m.denies("/usr/bin/nc -z -w 3 1.1.1.1 443");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn enforce_watcher() {
        let m = Machine::new();
        let hub = Arc::new(Hub::new(Arc::new(SystemClock)));
        let (sent, got) = mpsc::channel::<Denial>();
        hub.add(
            "r1",
            Arc::new(move |denial| {
                sent.send(denial).ok();
            }),
        );
        let watcher = Watcher::new(hub, Arc::new(System), Arc::new(UnifiedLog));
        let stop = CancellationToken::new();
        let mut child = m
            .command(&format!("sleep 2; echo x > {}/denied.txt; sleep 1", m.home))
            .spawn()
            .expect("sandbox-exec");
        let pid = i32::try_from(child.id()).expect("process id");
        let reader = tokio::spawn(watcher.watch(pid, "r1", &stop).expect("a reader"));
        let waited = tokio::task::spawn_blocking(move || {
            child.wait().expect("child");
            got.recv_timeout(Duration::from_secs(5)).ok()
        })
        .await
        .expect("waited");
        stop.cancel();
        reader.await.expect("reader");
        match waited {
            Some(denial) => assert!(denial.target.contains("denied.txt"), "{}", denial.target),
            // `log stream` may need an admin user.
            None => eprintln!("no denial in the unified log within 5 s"),
        }
    }

    /// A task worktree added under the task folder commits under the profile; harden keeps the repo
    /// hooks and config read only.
    #[test]
    fn enforce_worktree_in_task_folder() {
        let mut m = Machine::new();
        let task = format!("{}/task", m.root);
        fs::create_dir_all(&task).expect("folder");
        let input = PolicyInput {
            allow: vec![task.clone()],
            harden: true,
            ..m.input("r2", &[&m.wt])
        };
        m.resolve(&input);
        let (wt, common) = (m.wt.clone(), format!("{}/.git", m.repo));
        m.passes(&format!(
            "cd {wt} && git worktree add -q -b task/b {task}/wt2 && cd {task}/wt2 && echo x > n.txt \
             && git add n.txt && git -c user.name=t -c user.email=t@t -c commit.gpgsign=false commit \
             -q -m n"
        ));
        m.denies(&format!("echo '#' > {common}/hooks/pre-commit"));
        m.denies(&format!("echo '[x]' >> {common}/config"));
        m.denies(&format!("echo x > {common}/commondir"));
        m.denies(&format!("echo x > {common}/worktrees/wt/commondir"));
        m.denies(&format!("echo x > {wt}/.git"));
    }

    /// A worktree that exists at launch removes cleanly under the profile (its pointer files are
    /// denied rewrite and create, not unlink), while neither the common dir nor its worktrees folder
    /// moves aside, which would let a link stand in for them.
    #[test]
    fn enforce_git_pointers() {
        let mut m = Machine::new();
        let pre = format!("{}/pre", m.root);
        git(&m.repo, &["worktree", "add", "-q", "-b", "task/pre", &pre]);
        let input = m.input("r3", &[&m.wt, &pre]);
        m.resolve(&input);
        let common = format!("{}/.git", m.repo);
        let pointer = format!("{common}/worktrees/pre/gitdir");
        m.denies(&format!("echo x > {pointer}"));
        m.denies(&format!("rm {pointer} && echo x > {pointer}"));
        m.denies(&format!("mv {common}/worktrees {common}/worktrees.x"));
        m.denies(&format!("mv {common} {common}.x"));
        m.passes(&format!("git worktree remove {pre}"));
    }
}
