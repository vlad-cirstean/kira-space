//! `testdata/*.sb` are the golden profiles and `testdata/go.json` holds the answers recorded from
//! the Go package these rules were ported from.

#[cfg(test)]
mod support;

#[cfg(test)]
mod parity {
    use super::support;

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use futures_util::future::BoxFuture;
    use kira_base::clock::SystemClock;
    use kira_base::sync::lock;
    use kira_messages::text::backend::SpaceAdeSandboxPathMissingBody;
    use kira_svc_agents::opencode::{Inert, Opencode, Seams};
    use kira_svc_agents::sandbox::{ApiHosts, SandboxDenyInput, SandboxNeeds, Sandboxed};
    use kira_svc_agents::user_servers::{LIST_TTL, PRESENCE_TTL, UserServers};
    use regex::Regex;
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpStream;
    use tokio_util::sync::CancellationToken;

    use kira_svc_sandbox::denials::{Denial, Hub};
    use kira_svc_sandbox::launch;
    use kira_svc_sandbox::owner::{NetworkMode, Owner, Places, check_host, owner_policy};
    use kira_svc_sandbox::policy::{Access, GitLayout, Policy, PolicyInput, resolve};
    use kira_svc_sandbox::profile::profile;
    use kira_svc_sandbox::proxy::{Dial, HostAllowlist, Proxy, ProxyUrl, Upstream, UserRoute};
    use kira_svc_sandbox::runtime::{Runtime, path_prefixes};
    use kira_svc_sandbox::watcher::parse_denial;

    fn provider(name: &str) -> Arc<dyn Sandboxed> {
        if name != "opencode" {
            return support::claude();
        }
        let clock = Arc::new(SystemClock);
        Arc::new(Opencode::new(Seams {
            lookup: support::lookup(),
            system_paths: Vec::new(),
            clock: clock.clone(),
            links: Arc::new(Inert),
            profile: Arc::new(Inert),
            user_servers: Arc::new(UserServers::new(clock, LIST_TTL, PRESENCE_TTL)),
        }))
    }

    fn runtime_of(name: &str, home: &str, bin: &str) -> Runtime {
        support::runtime(provider(name), home, bin)
    }

    fn claude_on(home: &str) -> Runtime {
        runtime_of("claude", home, "")
    }

    fn fake_runtime() -> Runtime {
        Runtime {
            path_prefixes: strings(&["/Users/ada/.nvm/versions/node/v22.1.0", "/Users/ada/go"]),
            user_temp: "/private/var/folders/ab/cd/T".to_owned(),
            user_cache: "/private/var/folders/ab/cd/C".to_owned(),
            ssh_auth_sock: "/private/tmp/com.apple.launchd.X/Listeners".to_owned(),
            ..runtime_of(
                "claude",
                "/Users/ada",
                "/Users/ada/.local/share/claude/bin/claude",
            )
        }
    }

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    const SCRATCH: &str = "/Users/ada/Library/Application Support/Kira/agent/sandbox/run-1";
    const CACHE: &str = "/Users/ada/Library/Application Support/Kira/agent/sandbox-cache";
    const CONFIG_DIR: &str = "/Users/ada/Library/Application Support/Kira/agent";
    const WT: &str = "/Users/ada/src/app-wt/feat";

    fn linked(worktree: &str, name: &str) -> GitLayout {
        GitLayout {
            worktree: worktree.to_owned(),
            git_dir: format!("/Users/ada/src/app/.git/worktrees/{name}"),
            common_dir: "/Users/ada/src/app/.git".to_owned(),
        }
    }

    fn base_policy() -> Policy {
        Policy {
            run_id: "run-1".to_owned(),
            access: Access::Write,
            write: strings(&[WT]),
            run_dir: WT.to_owned(),
            network: NetworkMode::On,
            git: vec![linked(WT, "feat")],
            git_common: strings(&["/Users/ada/src/app/.git"]),
            git_protect: strings(&[
                "/Users/ada/src/app/.git/commondir",
                "/Users/ada/src/app/.git/config.worktree",
                "/Users/ada/src/app/.git/worktrees/feat/gitdir",
                "/Users/ada/src/app/.git/worktrees/feat/commondir",
                "/Users/ada/src/app-wt/feat/.git",
            ]),
            scratch: SCRATCH.to_owned(),
            cache: CACHE.to_owned(),
            config_dir: CONFIG_DIR.to_owned(),
            ports: vec![4100],
            ..Policy::default()
        }
    }

    #[test]
    fn profile_golden() {
        let write_main = {
            let main = "/Users/ada/src/app";
            let git = format!("{main}/.git");
            Policy {
                write: strings(&[main]),
                run_dir: main.to_owned(),
                git: vec![GitLayout {
                    worktree: main.to_owned(),
                    git_dir: git.clone(),
                    common_dir: git.clone(),
                }],
                git_common: vec![git.clone()],
                git_protect: vec![format!("{git}/commondir"), format!("{git}/config.worktree")],
                ..base_policy()
            }
        };
        let read_folders = Policy {
            access: Access::Read,
            write: Vec::new(),
            read: strings(&[WT, "/Users/ada/specs/payments"]),
            allow: strings(&["/Users/ada/.cache/my-tool"]),
            ..base_policy()
        };
        let network_off = Policy {
            network: NetworkMode::Off,
            ports: vec![4100, 4200],
            ..base_policy()
        };
        let smart_run_dir = Policy {
            write: strings(&["/Users/ada/scripts/nightly"]),
            run_dir: "/Users/ada/scripts/nightly".to_owned(),
            read: strings(&[WT]),
            git_common: Vec::new(),
            git_protect: Vec::new(),
            ..base_policy()
        };
        let allow_over_common = Policy {
            allow: strings(&[
                "/Users/ada/src/app/.git",
                "/Users/ada/.cache/my-tool",
                "/Users/ada/.claude/hooks",
            ]),
            ..base_policy()
        };
        let write_hardened = Policy {
            harden: true,
            ..base_policy()
        };
        let read_files = Policy {
            read_files: vec![
                format!("{CONFIG_DIR}/task-t1-2.mcp.json"),
                format!("{CONFIG_DIR}/tui-s1.settings.json"),
            ],
            ..base_policy()
        };
        let folder = "/Users/ada/Library/Application Support/Kira/tasks/t1";
        let task_folder = Policy {
            allow: strings(&[folder]),
            deny_write: vec![
                format!("{folder}/README.md"),
                format!("{folder}/state.yaml"),
            ],
            ..base_policy()
        };
        let path_escaping = Policy {
            allow: strings(&["/Users/ada/we\"ird\\dir", "/Users/ada/sp ace"]),
            read: strings(&["/Users/ada/dots.and+plus"]),
            ..base_policy()
        };
        let cases = [
            ("write_linked", base_policy()),
            ("write_main", write_main),
            ("read_folders", read_folders),
            ("network_off", network_off),
            ("smart_run_dir", smart_run_dir),
            ("allow_over_common", allow_over_common),
            ("write_hardened", write_hardened),
            ("read_files", read_files),
            ("task_folder", task_folder),
            ("path_escaping", path_escaping),
        ];
        let runtime = fake_runtime();
        for (name, policy) in cases {
            let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("testdata")
                .join(format!("{name}.sb"));
            let want = fs::read_to_string(golden).expect("golden profile");
            assert_eq!(profile(&policy, &runtime).expect("profile"), want, "{name}");
        }
    }

    #[test]
    fn profile_allows_mcp_configs() {
        let policy = base_policy();
        let text = profile(&policy, &fake_runtime()).expect("profile");
        let (_, reads) = text.split_once("(allow file-read-data").expect("reads");
        let reads = reads.split_once("))\n").map_or(reads, |(head, _)| head);
        let rule = Regex::new(r##"\(regex #"([^"]+)"\)"##).expect("pattern");
        let allows: Vec<Regex> = rule
            .captures_iter(&format!("{reads})"))
            .map(|found| Regex::new(&found[1]).expect("profile pattern"))
            .collect();
        let readable = |name: &str| {
            let path = format!("{CONFIG_DIR}/{name}");
            allows.iter().any(|allow| allow.is_match(&path))
        };
        for name in [
            "run-1-7.mcp.json",
            "run-1-app.mcp.json",
            "run-1-app.settings.json",
            "run-1-app.merged.json",
        ] {
            assert!(readable(name), "no read allow for {name}");
        }
        for name in [
            "run-2-7.mcp.json",
            "run-1-7.mcp.json.bak",
            "run-1-x.mcp.json",
            "run-1-user.mcp.json",
            "run-2-app.mcp.json",
            "run-1-app.mcp.json.bak",
        ] {
            assert!(!readable(name), "read allow too wide: {name}");
        }
    }

    #[test]
    fn profile_network_off_narrow() {
        let policy = Policy {
            network: NetworkMode::Off,
            ports: vec![4100, 4200],
            ..base_policy()
        };
        let text = profile(&policy, &fake_runtime()).expect("profile");
        assert!(!text.contains("(remote unix-socket))"));
        assert!(!text.contains("\"localhost:*\") (remote ip"));
        for port in [4100, 4200] {
            let rule = format!("(allow network-outbound (remote ip \"localhost:{port}\"))");
            assert!(text.contains(&rule), "profile lacks {rule}");
        }
        assert!(!text.contains("localhost:*\"))\n(allow network-outbound"));
        assert!(text.contains("docker"), "Docker's socket is not closed");
    }

    #[test]
    fn path_prefixes_shared_home_dirs() {
        let path = "/Users/ada/.cargo/bin:/Users/ada/.local/bin:/Users/ada/.docker/bin:\
                    /Users/ada/.nvm/versions/node/v22/bin";
        assert_eq!(
            path_prefixes(path, "/Users/ada"),
            strings(&[
                "/Users/ada/.cargo",
                "/Users/ada/.local/bin",
                "/Users/ada/.docker/bin",
                "/Users/ada/.nvm/versions/node/v22",
            ])
        );
    }

    #[test]
    fn profile_credential_reads_denied() {
        let runtime = Runtime {
            path_prefixes: strings(&["/Users/ada/.cargo"]),
            ..fake_runtime()
        };
        let plain = profile(&base_policy(), &runtime).expect("profile");
        let hardened = Policy {
            harden: true,
            ..base_policy()
        };
        let text = profile(&hardened, &runtime).expect("profile");
        assert!(!plain.contains(".docker/config.json"));
        assert!(plain.matches("Keychains").count() < text.matches("Keychains").count());
        assert!(!text.contains("(subpath \"/Users/ada/.config/git\")"));
        let allow = text.find("(allow file-read-data").expect("reads");
        for file in [
            "/Users/ada/.cargo/credentials.toml",
            "/Users/ada/.docker/config.json",
            "/Users/ada/.config/git/credentials",
        ] {
            let deny = text.find(&format!("(literal \"{file}\")")).expect(file);
            let rule = text[..deny].rfind("\n(").expect("rule");
            assert!(
                deny > allow && text[rule + 1..deny].contains("deny file-read-data"),
                "{file} is not denied after the read allow"
            );
        }
    }

    #[derive(Default)]
    struct DenyProbe(Mutex<bool>);

    impl Sandboxed for DenyProbe {
        fn sandbox_needs(&self, _: &Path, _: Option<&Path>) -> SandboxNeeds {
            SandboxNeeds::default()
        }

        fn sandbox_denies(
            &self,
            input: &SandboxDenyInput,
            _: &dyn Fn(&Path) -> Vec<PathBuf>,
        ) -> Vec<String> {
            *lock(&self.0) = input.read_only;
            Vec::new()
        }

        fn api_hosts(&self, _: &dyn Fn(&str) -> Option<String>) -> ApiHosts {
            ApiHosts::default()
        }
    }

    #[test]
    fn flags_read_access_task_folder() {
        for (allow, read_only) in [(Vec::new(), true), (strings(&["/tasks/t1"]), false)] {
            let probe = Arc::new(DenyProbe::default());
            let runtime = Runtime {
                provider: Some(probe.clone()),
                ..Runtime::default()
            };
            let policy = Policy {
                access: Access::Read,
                allow: allow.clone(),
                read: strings(&["/wt"]),
                scratch: "/s".to_owned(),
                ..Policy::default()
            };
            let flags = launch::flags(&policy, &runtime);
            assert_eq!(*lock(&probe.0), read_only);
            assert!(allow.iter().all(|dir| flags.add_dirs.contains(dir)));
        }
    }

    #[test]
    fn git_layout_write_protected() {
        let layout = |worktree: &str, git_dir: &str| GitLayout {
            worktree: worktree.to_owned(),
            git_dir: git_dir.to_owned(),
            common_dir: "/w/main/.git".to_owned(),
        };
        let main = layout("/w/main", "/w/main/.git");
        let linked = layout("/w/wt", "/w/main/.git/worktrees/wt");
        for (layout, path, protected) in [
            (&main, "/w/main/.git/config", true),
            (&main, "/w/main/src/a.go", false),
            (&main, "/w/main/.github/x", false),
            (&linked, "/w/wt/.git", true),
            (&linked, "/w/main/.git/worktrees/wt/config.worktree", true),
            (&linked, "/w/wt/src/a.go", false),
        ] {
            assert_eq!(layout.write_protected(path), protected, "{path}");
        }
    }

    /// A temporary folder with its links resolved.
    fn real_temp() -> (tempfile::TempDir, String) {
        let temp = tempfile::tempdir().expect("temporary folder");
        let root = fs::canonicalize(temp.path()).expect("real path");
        let root = root.to_str().expect("text path").to_owned();
        (temp, root)
    }

    fn mkdirs(root: &str, dirs: &[&str]) {
        for dir in dirs {
            fs::create_dir_all(format!("{root}/{dir}")).expect("folder");
        }
    }

    fn write(path: &str, body: &str) {
        fs::write(path, body).expect("file");
    }

    fn link(target: &str, link: &str) {
        std::os::unix::fs::symlink(target, link).expect("link");
    }

    #[test]
    fn resolve_policy() {
        let (_temp, real) = real_temp();
        let (home, repo, wt) = (
            format!("{real}/home"),
            format!("{real}/repo"),
            format!("{real}/wt"),
        );
        mkdirs(&real, &["home/specs", "repo/.git/worktrees/wt", "wt"]);
        write(
            &format!("{wt}/.git"),
            &format!("gitdir: {repo}/.git/worktrees/wt\n"),
        );
        write(&format!("{repo}/.git/worktrees/wt/commondir"), "../..\n");
        let linked = format!("{real}/link");
        link(&wt, &linked);
        let runtime = claude_on(&home);
        let input = PolicyInput {
            run_id: "r".to_owned(),
            access: Access::Write,
            worktrees: vec![linked.clone()],
            read: strings(&["~/specs", "~/nope"]),
            scratch: format!("{real}/scratch"),
            cache: format!("{real}/cache"),
            deny_write: vec![format!("{linked}/state.yaml")],
            ..PolicyInput::default()
        };
        let (policy, notes) = resolve(&input, &runtime).expect("policy");
        assert_eq!(policy.write, std::slice::from_ref(&wt));
        assert_eq!(policy.run_dir, wt);
        assert_eq!(policy.read, [format!("{home}/specs")]);
        let missing = SpaceAdeSandboxPathMissingBody { path: &"~/nope" }.to_string();
        assert_eq!(notes, [missing]);
        let common = format!("{repo}/.git");
        let layout = GitLayout {
            worktree: wt.clone(),
            git_dir: format!("{common}/worktrees/wt"),
            common_dir: common.clone(),
        };
        assert_eq!(policy.git, [layout]);
        assert_eq!(policy.deny_write, [format!("{wt}/state.yaml")]);
        assert_eq!(policy.git_common, std::slice::from_ref(&common));
        let text = profile(&policy, &runtime).expect("profile");
        for file in [
            format!("{common}/commondir"),
            format!("{common}/config.worktree"),
            format!("{common}/worktrees/wt/gitdir"),
            format!("{common}/worktrees/wt/commondir"),
            format!("{wt}/.git"),
        ] {
            assert!(policy.git_protect.contains(&file), "{file}");
            assert!(text.contains(&format!("(literal \"{file}\")")), "{file}");
        }
        let gone = PolicyInput {
            worktrees: vec![format!("{real}/gone")],
            ..input
        };
        assert!(resolve(&gone, &runtime).is_err(), "a missing worktree");
    }

    #[test]
    fn resolve_policy_rejects_protected_paths() {
        let (_temp, real) = real_temp();
        let home = format!("{real}/home");
        mkdirs(
            &real,
            &[
                "home/.claude/projects",
                "home/Library/Keychains/db",
                "home/src",
                "wt",
            ],
        );
        let runtime = claude_on(&home);
        let tried = |read: &[&str], allow: &[&str]| {
            let input = PolicyInput {
                run_id: "r".to_owned(),
                access: Access::Write,
                worktrees: vec![format!("{real}/wt")],
                read: strings(read),
                allow: strings(allow),
                scratch: format!("{real}/s"),
                cache: format!("{real}/c"),
                ..PolicyInput::default()
            };
            resolve(&input, &runtime).map(drop)
        };
        let claude = format!("{home}/.claude");
        for bad in [
            "~",
            &home,
            "~/.claude",
            &claude,
            "~/Library",
            "~/Library/Keychains",
            "~/Library/Keychains/db",
            &real,
        ] {
            assert!(tried(&[], &[bad]).is_err(), "allow {bad} accepted");
            assert!(tried(&[bad], &[]).is_err(), "read {bad} accepted");
        }
        for ok in ["~/src", "~/.claude/projects"] {
            assert!(tried(&[], &[ok]).is_ok(), "allow {ok}");
        }
    }

    fn recorded() -> Value {
        serde_json::from_str(include_str!("../testdata/go.json")).expect("recorded answers")
    }

    fn list(value: &Value) -> Vec<String> {
        value.as_array().map_or_else(Vec::new, |items| {
            items.iter().map(|item| text(item).to_owned()).collect()
        })
    }

    fn text(value: &Value) -> &str {
        value.as_str().unwrap_or_default()
    }

    fn rows(value: &Value) -> &[Value] {
        value.as_array().expect("recorded rows")
    }

    fn access(value: &Value) -> Access {
        Access::of_owner(text(value))
    }

    fn network(value: &Value) -> NetworkMode {
        match text(value) {
            "on" => NetworkMode::On,
            "allowlist" => NetworkMode::Allowlist,
            _ => NetworkMode::Off,
        }
    }

    fn ports(value: &Value) -> Vec<u16> {
        rows(value)
            .iter()
            .map(|port| u16::try_from(port.as_u64().expect("port")).expect("port"))
            .collect()
    }

    fn policy_of(value: &Value) -> Policy {
        Policy {
            run_id: text(&value["run_id"]).to_owned(),
            access: access(&value["access"]),
            write: list(&value["write"]),
            run_dir: text(&value["run_dir"]).to_owned(),
            read: list(&value["read"]),
            read_given: list(&value["read_given"]),
            allow: list(&value["allow"]),
            deny_write: list(&value["deny_write"]),
            network: network(&value["network"]),
            hosts: list(&value["hosts"]),
            harden: value["harden"].as_bool().expect("harden"),
            git: rows(&value["git"])
                .iter()
                .map(|layout| GitLayout {
                    worktree: text(&layout["worktree"]).to_owned(),
                    git_dir: text(&layout["git_dir"]).to_owned(),
                    common_dir: text(&layout["common_dir"]).to_owned(),
                })
                .collect(),
            git_common: list(&value["git_common"]),
            git_protect: list(&value["git_protect"]),
            scratch: text(&value["scratch"]).to_owned(),
            cache: text(&value["cache"]).to_owned(),
            config_dir: text(&value["config_dir"]).to_owned(),
            context_dir: text(&value["context_dir"]).to_owned(),
            read_files: list(&value["read_files"]),
            ports: ports(&value["ports"]),
        }
    }

    #[test]
    fn profiles_flags_and_environment_match_go() {
        let recorded = recorded();
        // A run's own address stands where the record holds a fixed one.
        let hub = Arc::new(Hub::new(Arc::new(SystemClock)));
        let (proxy, _serving) =
            Proxy::start(hub, Arc::new(Echo::default()), CancellationToken::new()).expect("proxy");
        let address = proxy
            .register("run-1", HostAllowlist::default())
            .expect("token");
        for (index, row) in rows(&recorded["profiles"]).iter().enumerate() {
            let spec = &row["runtime"];
            let runtime = Runtime {
                path_prefixes: list(&spec["path_prefixes"]),
                user_temp: text(&spec["user_temp"]).to_owned(),
                user_cache: text(&spec["user_cache"]).to_owned(),
                ssh_auth_sock: text(&spec["ssh_auth_sock"]).to_owned(),
                ..runtime_of(
                    text(&spec["agent"]),
                    text(&spec["home"]),
                    text(&spec["bin"]),
                )
            };
            let policy = policy_of(&row["policy"]);
            let at = format!("row {index}: {spec}");
            assert_eq!(
                profile(&policy, &runtime).expect("profile"),
                text(&row["profile"]),
                "{at}"
            );
            let flags = launch::flags(&policy, &runtime);
            assert_eq!(flags.add_dirs, list(&row["add_dirs"]), "{at}");
            assert_eq!(flags.disallowed, list(&row["disallowed"]), "{at}");
            let url = (!policy.network_on()).then_some(&address);
            let env: Vec<String> = launch::env(&policy, &runtime, url)
                .into_iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            let want: Vec<String> = list(&row["env"])
                .iter()
                .map(|entry| entry.replace("http://kira:t@127.0.0.1:9", address.expose()))
                .collect();
            assert_eq!(env, want, "{at}");
        }
    }

    #[test]
    fn hosts_and_paths_match_go() {
        let recorded = recorded();
        for row in rows(&recorded["path_prefixes"]) {
            assert_eq!(
                path_prefixes(text(&row["path"]), text(&row["home"])),
                list(&row["prefixes"]),
                "{row}"
            );
        }
        for row in rows(&recorded["hosts"]) {
            let refused = check_host(text(&row["host"])).is_err();
            assert_eq!(refused, !text(&row["error"]).is_empty(), "{row}");
        }
        let allow = HostAllowlist {
            exact: strings(&["api.a.com"]),
            suffixes: strings(&["b.com"]),
        };
        for row in rows(&recorded["allowlist"]) {
            let allowed = allow.allows(text(&row["host"]));
            assert_eq!(Value::Bool(allowed), row["allowed"], "{row}");
        }
    }

    #[test]
    fn denial_lines_match_go() {
        for row in rows(&recorded()["denials"]) {
            let found = parse_denial(text(&row["line"]).as_bytes());
            assert_eq!(Value::Bool(found.is_some()), row["ok"], "{row}");
            let Some((pid, denial)) = found else {
                continue;
            };
            assert_eq!(denial.op, text(&row["op"]), "{row}");
            assert_eq!(denial.target, text(&row["target"]), "{row}");
            assert_eq!(denial.process, text(&row["process"]), "{row}");
            // A number past the range of a process id names none.
            let recorded = row["pid"].as_i64().and_then(|pid| i32::try_from(pid).ok());
            assert_eq!(pid, recorded.unwrap_or(0), "{row}");
        }
    }

    #[test]
    fn owner_policies_match_go() {
        for row in rows(&recorded()["owners"]) {
            let owner = Owner {
                access: access(&row["access"]),
                harden: row["harden"].as_bool().expect("harden"),
                // The record holds network words the owner type does not have; Go passes an
                // unknown one through, and `from_wire` reads it as `on` before it gets here.
                network: NetworkMode::of_owner(text(&row["network"])),
                hosts: list(&row["hosts"]),
            };
            if text(&row["network"]) == "nope" {
                continue;
            }
            let mut places = Places {
                worktrees: strings(&["/w"]),
                ..Places::default()
            };
            if row["full"] == Value::Bool(true) {
                places.task_folder = Some("/t".to_owned());
                places.task_worktrees = Some("/tw".to_owned());
                places.git_roots = strings(&["/g"]);
                places.deny_write = strings(&["/t/x"]);
                places.clone_root = Some("/c".to_owned());
            }
            let input = owner_policy(&owner, &places);
            assert_eq!(Value::Bool(input.is_some()), row["sandboxed"], "{row}");
            let Some(input) = input else {
                continue;
            };
            let got = json!({
                "access": input.access.as_str(),
                "harden": input.harden,
                "network": input.network.as_str(),
                "hosts": input.hosts,
                "worktrees": input.worktrees,
                "git_roots": input.git_roots,
                "deny_write": input.deny_write,
                "read": input.read,
                "allow": input.allow,
            });
            assert_eq!(got, row["input"], "{row}");
        }
    }

    #[test]
    fn resolved_policies_match_go() {
        let recorded = recorded();
        let (_temp, root) = real_temp();
        let at = |path: &str| path.replace("$ROOT", &root);
        let tree = &recorded["tree"];
        for dir in list(&tree["dirs"]) {
            mkdirs(&root, &[&dir]);
        }
        for (file, body) in tree["files"].as_object().expect("files") {
            write(&format!("{root}/{file}"), &at(text(body)));
        }
        for (name, target) in tree["links"].as_object().expect("links") {
            link(
                &format!("{root}/{}", text(target)),
                &format!("{root}/{name}"),
            );
        }
        let runtime = claude_on(&format!("{root}/home"));
        for row in rows(&recorded["resolve"]) {
            let given = &row["input"];
            let all = |name: &str| list(&given[name]).iter().map(|s| at(s)).collect();
            let one = |name: &str| at(text(&given[name]));
            let some = |name: &str| Some(one(name)).filter(|path| !path.is_empty());
            let input = PolicyInput {
                run_id: one("run_id"),
                access: access(&given["access"]),
                worktrees: all("worktrees"),
                read_worktrees: all("read_worktrees"),
                git_roots: all("git_roots"),
                run_dir: some("run_dir"),
                read: all("read"),
                allow: all("allow"),
                deny_write: all("deny_write"),
                network: network(&given["network"]),
                hosts: Vec::new(),
                harden: given["harden"].as_bool().expect("harden"),
                scratch: one("scratch"),
                cache: one("cache"),
                config_dir: some("config_dir"),
                context_dir: some("context_dir"),
                read_files: all("read_files"),
                ports: ports(&given["ports"]),
            };
            let got = resolve(&input, &runtime);
            // The recording takes a grant of `/`, which covers the keychain and the agents'
            // config: Go compares a path's prefix there and finds nothing inside `/`.
            let whole_disk = ["allow", "read"]
                .iter()
                .any(|name| list(&given[*name]).iter().any(|entry| entry == "/"));
            let refused = whole_disk || row["failed"] == Value::Bool(true);
            assert_eq!(got.is_err(), refused, "{given}");
            let Ok((policy, notes)) = got else {
                continue;
            };
            let want: Value =
                serde_json::from_str(&at(&row["policy"].to_string())).expect("policy");
            assert_eq!(policy, policy_of(&want), "{given}");
            let want: Vec<String> = list(&row["notes"]).iter().map(|note| at(note)).collect();
            assert_eq!(notes, want, "{given}");
        }
    }

    /// A far end held in memory, which records what was asked for.
    #[derive(Default)]
    struct Echo(Mutex<Vec<(String, u16)>>);

    impl Dial for Echo {
        fn dial<'a>(
            &'a self,
            host: &'a str,
            port: u16,
        ) -> BoxFuture<'a, std::io::Result<Box<dyn Upstream>>> {
            lock(&self.0).push((host.to_owned(), port));
            Box::pin(async {
                let (near, far) = tokio::io::duplex(64);
                tokio::spawn(async move {
                    let (mut read, mut write) = tokio::io::split(far);
                    tokio::io::copy(&mut read, &mut write).await.ok();
                });
                Ok(Box::new(near) as Box<dyn Upstream>)
            })
        }
    }

    fn basic(url: &ProxyUrl) -> String {
        use base64::Engine as _;
        let (user, _) = url
            .expose()
            .trim_start_matches("http://")
            .split_once('@')
            .expect("userinfo");
        let coded = base64::engine::general_purpose::STANDARD.encode(user);
        format!("Proxy-Authorization: Basic {coded}\r\n")
    }

    /// Sends `head` and returns the connection and the status of the answer.
    async fn send(port: u16, head: &str) -> (TcpStream, u16) {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("proxy");
        stream.write_all(head.as_bytes()).await.expect("request");
        let mut answer = Vec::new();
        while !answer.windows(4).any(|end| end == b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).await.expect("answer");
            answer.push(byte[0]);
        }
        let status = String::from_utf8_lossy(&answer[9..12]).parse();
        (stream, status.expect("status"))
    }

    fn connect(host: &str, auth: &str) -> String {
        format!("CONNECT {host} HTTP/1.1\r\nHost: {host}\r\n{auth}\r\n")
    }

    #[tokio::test]
    async fn proxy_refusals() {
        let hub = Arc::new(Hub::new(Arc::new(SystemClock)));
        let denied = Arc::new(Mutex::new(Vec::<Denial>::new()));
        let seen = Arc::clone(&denied);
        hub.add("run-1", Arc::new(move |denial| lock(&seen).push(denial)));
        let dialled = Arc::new(Echo::default());
        let stop = CancellationToken::new();
        let (proxy, serving) = Proxy::start(hub, dialled.clone(), stop.clone()).expect("proxy");
        let serving = tokio::spawn(serving);
        let allow = HostAllowlist {
            exact: strings(&["api.anthropic.com"]),
            suffixes: Vec::new(),
        };
        let url = proxy.register("run-1", allow).expect("token");
        let auth = basic(&url);
        let port = proxy.port();

        let plain =
            format!("GET http://u:p@example.com/x HTTP/1.1\r\nHost: example.com\r\n{auth}\r\n");
        assert_eq!(send(port, &plain).await.1, 403);
        assert_eq!(lock(&denied).len(), 1);
        assert_eq!(lock(&denied)[0].op, "network");
        assert_eq!(lock(&denied)[0].target, "example.com");

        assert_eq!(send(port, &connect("evil.example:443", "")).await.1, 403);
        for host in [
            "evil.example:443",
            "api.anthropic.com:80",
            "x@api.anthropic.com:443",
        ] {
            assert_eq!(send(port, &connect(host, &auth)).await.1, 403, "{host}");
        }
        assert_eq!(lock(&denied).len(), 4);
        assert!(lock(&dialled.0).is_empty(), "a refused host was dialled");

        let (mut tunnel, status) = send(port, &connect("API.anthropic.com:443", &auth)).await;
        assert_eq!(status, 200);
        tunnel.write_all(b"ping").await.expect("write");
        let mut back = [0; 4];
        tunnel.read_exact(&mut back).await.expect("read");
        assert_eq!(&back, b"ping");
        assert_eq!(*lock(&dialled.0), [("api.anthropic.com".to_owned(), 443)]);

        proxy.release("run-1");
        let late = connect("api.anthropic.com:443", &auth);
        assert_eq!(send(port, &late).await.1, 403, "a released token");

        stop.cancel();
        serving.await.expect("served");
        assert_eq!(tunnel.read(&mut back).await.unwrap_or(0), 0);
    }

    #[tokio::test]
    async fn an_allowed_host_is_dialled_through_the_users_proxy() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listen");
        let address = listener.local_addr().expect("address");
        let user_proxy = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(stream.read_u8().await.expect("head"));
            }
            stream
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await
                .expect("answer");
            String::from_utf8(head).expect("ascii")
        });
        let route = UserRoute::new(Arc::new(move || {
            vec![("HTTPS_PROXY".into(), format!("http://{address}").into())]
        }));

        route.dial("api.invalid", 443).await.expect("tunnel");

        let head = user_proxy.await.expect("proxy");
        assert!(
            head.starts_with("CONNECT api.invalid:443 HTTP/1.1\r\n"),
            "{head}"
        );
    }
}
