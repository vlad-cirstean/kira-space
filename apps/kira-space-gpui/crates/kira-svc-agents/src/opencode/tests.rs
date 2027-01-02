use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use kira_base::clock::SystemClock;
use kira_process::run::Env;
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::headless::{SandboxExec, capture};
use crate::interactive::InteractiveSpec;
use crate::lookup::{Environ, LoginShell};
use crate::mcp::ListCommand;
use crate::provider::AppConfig;
use crate::user_servers::{LIST_TTL, PRESENCE_TTL};

const TOOL_TIMEOUT: Duration = Duration::from_secs(60);

/// Records the links instead of making them.
#[derive(Default)]
struct Linked(Mutex<Vec<(PathBuf, PathBuf)>>);

impl Links for Linked {
    fn link(&self, target: &Path, link: &Path) -> Result<(), String> {
        lock(&self.0).push((target.to_path_buf(), link.to_path_buf()));
        Ok(())
    }
}

struct NoProfile;

impl Profile for NoProfile {
    fn config_home<'a>(&'a self, _: &'a CancellationToken) -> BoxFuture<'a, Option<OsString>> {
        Box::pin(async { Some(OsString::new()) })
    }
}

fn opencode(env: Env, links: Arc<dyn Links>) -> Opencode {
    let environ: Environ = Arc::new(move || env.clone());
    let clock = Arc::new(SystemClock);
    Opencode::new(Seams {
        lookup: Arc::new(Lookup::new(environ, Arc::new(LoginShell))),
        system_paths: Vec::new(),
        clock: clock.clone(),
        links,
        profile: Arc::new(NoProfile),
        user_servers: Arc::new(UserServers::new(clock, LIST_TTL, PRESENCE_TTL)),
    })
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn session_list_takes_the_one_new_session_of_the_folder() {
    let dir = tempfile::tempdir().expect("dir");
    let at = dir.path().display().to_string();
    let item = |id: &str, directory: &str, created: &str| {
        format!(r#"{{"id":"{id}","directory":"{directory}","created":{created}}}"#)
    };
    let cases: [(&str, String, Option<&str>, &[&str]); 7] = [
        (
            "one candidate in the folder",
            format!(
                "[{},{},{}]",
                item("ses_old", &at, "900"),
                item("ses_new", &at, "2500"),
                item("ses_other", "/elsewhere", "9000")
            ),
            Some("ses_new"),
            &[],
        ),
        (
            "two candidates are ambiguous",
            format!(
                "[{},{}]",
                item("ses_a", &at, "1500"),
                item("ses_b", &at, "2500")
            ),
            Some(""),
            &[],
        ),
        (
            "a taken id leaves one",
            format!(
                "[{},{}]",
                item("ses_a", &at, "1500"),
                item("ses_b", &at, "2500")
            ),
            Some("ses_b"),
            &["ses_a"],
        ),
        (
            "older than the launch",
            format!("[{}]", item("ses_a", &at, "900")),
            Some(""),
            &[],
        ),
        (
            "RFC 3339 time",
            format!("[{}]", item("ses_a", &at, r#""1970-01-01T00:00:03Z""#)),
            Some("ses_a"),
            &[],
        ),
        (
            "foreign prefix and unsafe id",
            format!(
                "[{},{}]",
                item("x_a", &at, "2000"),
                item("ses_a b", &at, "2000")
            ),
            Some(""),
            &[],
        ),
        ("not a list", r#"{"error":"x"}"#.to_owned(), None, &[]),
    ];
    for (name, out, want, taken) in cases {
        let taken = |id: &str| taken.contains(&id);
        let query = SessionQuery {
            cwd: dir.path(),
            since: UNIX_EPOCH + Duration::from_millis(1000),
            taken: &taken,
        };
        let got = sessions::parse_session_list(&out, &query);
        assert_eq!(got.as_deref(), want, "{name}");
    }
}

#[test]
fn events_give_the_id_the_error_and_the_text() {
    let cases = [
        (
            r#"{"type":"error","sessionID":"ses_a","error":{"name":"X","data":{"message":"boom"}}}"#,
            Some((Some("ses_a"), Some("boom"), None)),
        ),
        (
            r#"{"type":"error","error":{"name":"NotFoundError"}}"#,
            Some((None, Some("NotFoundError"), None)),
        ),
        (
            r#"{"type":"text","sessionID":"ses_a","part":{"text":"hi\nthere"}}"#,
            Some((Some("ses_a"), None, Some("hi\nthere"))),
        ),
        (
            r#"{"type":"step_start","part":{"sessionID":"ses_b"}}"#,
            Some((Some("ses_b"), None, None)),
        ),
        (r#"{"sessionID":"ses_a"}"#, None),
        ("plain text", None),
    ];
    for (line, want) in cases {
        let got = stream::parse_event(line);
        let got = got.as_ref().map(|event| {
            (
                event.session_id.as_deref(),
                event.error.as_deref(),
                event.text.as_deref(),
            )
        });
        assert_eq!(got, want, "{line}");
    }
}

#[test]
fn server_list_keeps_names_targets_and_status() {
    let out = "\x1b[0m┌  MCP Servers\n│\n•  \x1b[32m✓\x1b[0m docs connected\n\
        |      https://mcp.example.com/sse\n│\n•  ✗ local failed\n|      /usr/bin/node server.js\n│\n\
        •  ⚠ wiki needs authentication\n|      https://wiki.example.com/mcp\n└  3 server(s)\n";
    let server = |name: &str, transport: &str, target: &str, status: &str| UserServer {
        name: name.to_owned(),
        transport: transport.to_owned(),
        target: target.to_owned(),
        status: status.to_owned(),
    };
    let command = servers::ListServers;
    assert_eq!(
        command.parse(out),
        Some(vec![
            server("docs", "http", "mcp.example.com", "connected"),
            server("local", "stdio", "node", "failed"),
            server("wiki", "http", "wiki.example.com", "needsAuth"),
        ])
    );
    assert_eq!(command.parse("garbled"), None);
}

fn headless(allowed: &[&str], disallowed: &[&str], isolated: bool) -> HeadlessSpec {
    HeadlessSpec {
        allowed_tools: strings(allowed),
        disallowed_tools: strings(disallowed),
        isolated,
        ..HeadlessSpec::default()
    }
}

fn content(spec: &HeadlessSpec) -> String {
    run::content(spec, &[]).expect("content")
}

#[test]
fn permission_doc_orders_and_translates_rules() {
    assert_eq!(
        content(&headless(
            &["Read", "Bash(git diff:*)", "Bash(git *)"],
            &["Bash(git *)"],
            false
        )),
        r#"{"permission":{"bash":{"git diff*":"allow","git *":"deny"},"doom_loop":"deny","external_directory":"deny","read":"allow"}}"#
    );
    let isolated = content(&headless(&["Bash(go test:*)"], &[], true));
    assert!(
        isolated.contains(r#""bash":{"*":"deny","go test*":"allow"}"#),
        "{isolated}"
    );
    let mcp = content(&headless(
        &["mcp__kira__finish_step", "mcp__docs"],
        &[],
        false,
    ));
    assert!(mcp.contains(r#""docs_*":"allow""#), "{mcp}");
    assert!(mcp.contains(r#""kira_finish_step":"allow""#), "{mcp}");
    for bad in ["NotATool", "Read(x)", "Bash()"] {
        let error = run::content(&headless(&[bad], &[], false), &[]).expect_err(bad);
        assert!(error.message.contains(bad), "{bad}: {error}");
    }
}

#[test]
fn a_pattern_allowed_denied_then_allowed_stays_in_order() {
    let mut rules = rules::translate_rules(&strings(&["Bash(b)", "Bash(a)"]), "allow").expect("a");
    for action in ["deny", "allow"] {
        let more = rules::translate_rules(&strings(&["Bash(b)"]), action).expect("more");
        rules::merge_rules(&mut rules, more);
    }
    assert_eq!(
        serde_json::to_string(&rules).expect("json"),
        r#"{"bash":{"a":"allow","b":"allow"}}"#
    );
}

#[test]
fn a_deny_joins_the_allows_of_its_key_and_comes_last() {
    let mut allow = rules::translate_rules(&strings(&["Edit(//t/**)", "Write(//t/**)"]), "allow")
        .expect("allow");
    let deny = rules::translate_rules(
        &strings(&["Edit(//t/README.md)", "Write(//t/README.md)"]),
        "deny",
    )
    .expect("deny");
    rules::merge_rules(&mut allow, deny);
    assert_eq!(
        serde_json::to_string(&allow).expect("json"),
        r#"{"edit":{"/t/**":"allow","/t/README.md":"deny"}}"#
    );
}

#[test]
fn the_rules_of_a_run_come_after_the_owners() {
    let app = AppConfig {
        inline: [(
            settings::CONFIG_ROLE.to_owned(),
            br#"{"permission":{"bash":{"z":"allow","*":"allow"},"read":"allow"}}"#.to_vec(),
        )]
        .into(),
        ..AppConfig::default()
    };
    let spec = HeadlessSpec {
        app: Some(app),
        ..headless(&[], &["Bash(rm:*)"], true)
    };
    let got = content(&spec);
    assert!(
        got.contains(r#""bash":{"z":"allow","*":"allow","rm*":"deny"}"#),
        "{got}"
    );
    assert!(got.contains(r#""read":"deny""#), "{got}");
}

/// The last matching rule wins, so merge order decides whether a Kira allow can widen a user
/// deny.
#[test]
fn a_merged_permission_never_widens_the_users() {
    let cases = [
        (
            r#"{"*":"ask","git push *":"deny"}"#,
            r#""allow""#,
            r#"{"*":"allow","git push *":"deny"}"#,
        ),
        (
            r#"{"*":"ask","git push *":"deny"}"#,
            r#"{"git status *":"allow"}"#,
            r#"{"*":"ask","git status *":"allow","git push *":"deny"}"#,
        ),
        (
            r#"{"git push *":"deny"}"#,
            r#"{"git push *":"allow"}"#,
            r#"{"git push *":"deny"}"#,
        ),
        (
            r#"{"*":"allow","git *":"deny"}"#,
            r#"{"git status *":"allow"}"#,
            r#"{"*":"allow","git *":"deny"}"#,
        ),
        (
            r#"{"*":"allow","git push *":"ask"}"#,
            r#"{"git *":"allow"}"#,
            r#"{"*":"allow","git *":"allow","git push *":"ask"}"#,
        ),
        (
            r#"{"git push *":"ask"}"#,
            r#"{"git *":"allow"}"#,
            r#"{"git *":"allow","git push *":"ask"}"#,
        ),
        (
            r#"{"*":"ask"}"#,
            r#"{"git *":"allow"}"#,
            r#"{"*":"ask","git *":"allow"}"#,
        ),
        (
            r#"{"git push *":"deny","*":"ask"}"#,
            r#"{"rm *":"deny"}"#,
            r#"{"git push *":"deny","*":"ask","rm *":"deny"}"#,
        ),
    ];
    for (user, add, want) in cases {
        let (got, _) = port::merge_permission(user, add).expect("merge");
        assert_eq!(got, want, "{user} + {add}");
    }
}

#[test]
fn merged_mcp_file_matches_the_sandbox_name() {
    for last in ["/c/run-1-3.mcp.json", "/c/run-1-app.mcp.json"] {
        assert_eq!(
            args::merged_mcp_path(Path::new(last)),
            Path::new("/c/run-1-app.merged.json"),
            "{last}"
        );
    }
}

#[test]
fn interactive_sandbox_wraps_the_command_and_denies_tools() {
    let spec = InteractiveSpec {
        sandbox: Some(SandboxExec {
            profile: "/p/profile.sb".to_owned(),
            env: vec![("TMPDIR".to_owned(), "/s/tmp".to_owned())],
            unset: strings(&["SSH_AUTH_SOCK"]),
            bin: None,
        }),
        disallowed_tools: strings(&["WebFetch"]),
        ..InteractiveSpec::default()
    };
    let launch = args::interactive(&spec);
    assert_eq!(
        launch.command,
        "/usr/bin/env -u 'SSH_AUTH_SOCK' 'TMPDIR=/s/tmp' '/usr/bin/sandbox-exec' -f '/p/profile.sb' opencode"
    );
    assert_eq!(
        launch.env,
        vec![(
            "OPENCODE_PERMISSION".into(),
            r#"{"webfetch":"deny"}"#.into()
        )]
    );
}

#[tokio::test]
async fn the_redirected_home_links_all_but_the_cli() {
    let dir = tempfile::tempdir().expect("dir");
    let real = dir.path().join("config");
    for entry in ["git", "opencode"] {
        fs::create_dir_all(real.join(entry)).expect("entry");
    }
    let links = Arc::new(Linked::default());
    let provider = opencode(Vec::new(), links.clone());
    let iso = dir.path().join("iso");
    let environ = vec![("XDG_CONFIG_HOME".into(), real.clone().into_os_string())];
    provider
        .isolate(&CancellationToken::new(), &iso, &environ)
        .await
        .expect("isolate");
    assert!(iso.join("xdg").is_dir());
    assert_eq!(
        *lock(&links.0),
        vec![(real.join("git"), iso.join("xdg/git"))]
    );
}

async fn tool(program: &Path, args: &[&OsStr], dir: &Path, env: &Env) -> String {
    let args: Vec<OsString> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let cancel = CancellationToken::new();
    capture(&cancel, program, &args, Some(dir), env, TOOL_TIMEOUT)
        .await
        .expect("tool")
}

/// Makes real links, for the run against the real CLI.
struct Symlinked;

impl Links for Symlinked {
    fn link(&self, target: &Path, link: &Path) -> Result<(), String> {
        let args = ["-s".into(), target.into(), link.into()];
        let cancel = CancellationToken::new();
        let env = Env::new();
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(capture(
                &cancel,
                Path::new("/bin/ln"),
                &args,
                None,
                &env,
                TOOL_TIMEOUT,
            ))
        })
        .map(drop)
        .map_err(|error| error.to_string())
    }
}

/// The redirected config home hides the user's `model`, `mcp` and `plugin` and keeps a project's
/// `mcp`. Opt in with `KIRA_OPENCODE_BIN=<cli> bun run test:opencode`; without it nothing runs.
#[tokio::test(flavor = "multi_thread")]
async fn hermetic_debug_config() {
    let Some(bin) = std::env::var_os("KIRA_OPENCODE_BIN") else {
        return;
    };
    let dir = tempfile::tempdir().expect("dir");
    let (home, repo) = (dir.path().join("home"), dir.path().join("repo"));
    let write = |path: PathBuf, text: &str| {
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(path, text).expect("write");
    };
    write(
        home.join(".config/opencode/opencode.json"),
        r#"{"model":"anthropic/user-model","mcp":{"user-srv":{"type":"remote","url":"http://127.0.0.1:1/u"}},"plugin":["file:///tmp/user-plugin.js"]}"#,
    );
    write(
        repo.join("opencode.json"),
        r#"{"mcp":{"proj-srv":{"type":"local","command":["true"]}}}"#,
    );
    let base: Env = vec![
        ("HOME".into(), home.clone().into_os_string()),
        ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
    ];
    tool(
        Path::new("/usr/bin/git"),
        &["init".as_ref(), "-q".as_ref()],
        &repo,
        &base,
    )
    .await;
    let provider = opencode(base.clone(), Arc::new(Symlinked));
    let iso = dir.path().join("iso");
    provider
        .isolate(&CancellationToken::new(), &iso, &base)
        .await
        .expect("isolate");
    let debug_config = async |extra: &[(&str, OsString)]| {
        let mut env = base.clone();
        env.extend(
            extra
                .iter()
                .map(|(name, value)| (OsString::from(name), value.clone())),
        );
        let args: [&OsStr; 2] = ["debug".as_ref(), "config".as_ref()];
        tool(Path::new(&bin), &args, &repo, &env).await
    };
    let hidden = debug_config(&[
        ("XDG_CONFIG_HOME", iso.join("xdg").into_os_string()),
        ("OPENCODE_DISABLE_CLAUDE_CODE_PROMPT", "1".into()),
    ])
    .await;
    for absent in ["user-model", "user-srv", "user-plugin.js"] {
        assert!(!hidden.contains(absent), "still has {absent}");
    }
    assert!(hidden.contains("proj-srv"), "lost the project server");
    assert!(
        debug_config(&[]).await.contains("user-srv"),
        "the control run proves nothing"
    );
}
