use crate::interactive::{Interactive as _, InteractiveSpec};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kira_process::run::Env;
use kira_process::shell::quote;
use kira_process::tool;
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::headless::{ConfigScope, RunResult, STREAM_STDOUT, SandboxExec};
use crate::lookup::{Environ, LoginShell};
use crate::mcp::{ListCommand as _, OUTCOME_INSTALL_FAILED, OUTCOME_INSTALLED};
use crate::provider::AppConfig;
use crate::sandbox::Sandboxed as _;

fn claude(env: Env) -> Claude {
    let environ: Environ = Arc::new(move || env.clone());
    Claude::new(
        Arc::new(Lookup::new(environ, Arc::new(LoginShell))),
        Vec::new(),
    )
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn spec() -> HeadlessSpec {
    HeadlessSpec {
        bin: Some("claude".into()),
        session_id: "s-1".to_owned(),
        ..HeadlessSpec::default()
    }
}

fn script(spec: &HeadlessSpec) -> String {
    args::headless_script(spec).expect("script")
}

const HEAD: &str = "exec claude -p --output-format stream-json --verbose";

#[test]
fn script_session_shapes() {
    let mut s = HeadlessSpec {
        mcp_configs: vec!["/c/run.mcp.json".into()],
        config: ConfigScope::User,
        allowed_tools: strings(&["Write", "Bash(touch *)"]),
        ..spec()
    };
    let tail = "--mcp-config '/c/run.mcp.json' --setting-sources 'user' --allowedTools 'Write' 'Bash(touch *)'";
    assert_eq!(script(&s), format!("{HEAD} --session-id 's-1' {tail}"));
    s.resume = "r-9".to_owned();
    assert_eq!(script(&s), format!("{HEAD} --resume 'r-9' {tail}"));
}

#[test]
fn script_context_file() {
    let s = HeadlessSpec {
        config: ConfigScope::User,
        add_dirs: vec!["/d".into()],
        allowed_tools: strings(&["Write"]),
        context_file: Some("/h/ctx/AGENTS.md".into()),
        ..spec()
    };
    assert_eq!(
        script(&s),
        format!(
            "{HEAD} --session-id 's-1' --append-system-prompt-file '/h/ctx/AGENTS.md' \
             --setting-sources 'user' --add-dir '/d' --allowedTools 'Write'"
        )
    );
}

#[test]
fn script_sandbox_wrap() {
    let s = HeadlessSpec {
        mcp_configs: vec!["/c/run.mcp.json".into()],
        config: ConfigScope::User,
        sandbox: Some(SandboxExec {
            profile: "/p/it's.sb".to_owned(),
            unset: strings(&["SSH_AUTH_SOCK"]),
            env: vec![
                ("TMPDIR".to_owned(), "/s/tmp".to_owned()),
                ("GOFLAGS".to_owned(), "-modcacherw".to_owned()),
            ],
            bin: None,
        }),
        ..spec()
    };
    assert_eq!(
        script(&s),
        r"exec /usr/bin/env -u 'SSH_AUTH_SOCK' 'TMPDIR=/s/tmp' 'GOFLAGS=-modcacherw' '/usr/bin/sandbox-exec' -f '/p/it'\''s.sb' claude -p --output-format stream-json --verbose --session-id 's-1' --mcp-config '/c/run.mcp.json' --setting-sources 'user'"
    );
}

#[test]
fn script_isolated_user_mcp() {
    let mut s = HeadlessSpec {
        mcp_configs: vec!["/c/run.mcp.json".into()],
        isolated: true,
        grant_mcp: strings(&["kira-space"]),
        user_mcp: strings(&["fake", "b"]),
        ..spec()
    };
    assert_eq!(
        script(&s),
        format!(
            "{HEAD} --session-id 's-1' --mcp-config '/c/run.mcp.json' --setting-sources 'user' --settings \
             '{{\"disableAllHooks\":true,\"allowedMcpServers\":[{{\"serverName\":\"kira-space\"}},{{\"serverName\":\"fake\"}},{{\"serverName\":\"b\"}}],\"enableAllProjectMcpServers\":false,\"enabledMcpjsonServers\":[]}}' \
             --permission-prompts none"
        )
    );
    s.user_mcp.clear();
    assert_eq!(
        script(&s),
        format!(
            "{HEAD} --session-id 's-1' --mcp-config '/c/run.mcp.json' --setting-sources '' \
             --strict-mcp-config --permission-prompts none"
        )
    );
}

fn app(files: &[(&str, &Path)]) -> AppConfig {
    AppConfig {
        files: files
            .iter()
            .map(|(role, path)| ((*role).to_owned(), path.to_path_buf()))
            .collect(),
        ..AppConfig::default()
    }
}

#[test]
fn script_app_settings() {
    let s = HeadlessSpec {
        mcp_configs: vec!["/c/run.mcp.json".into()],
        config: ConfigScope::All,
        app: Some(app(&[
            ("mcp", Path::new("/c/run-app.mcp.json")),
            ("settings", Path::new("/c/run-app.settings.json")),
        ])),
        ..spec()
    };
    assert_eq!(
        script(&s),
        format!(
            "{HEAD} --session-id 's-1' --mcp-config '/c/run.mcp.json' --mcp-config '/c/run-app.mcp.json' \
             --setting-sources 'user,project,local' --settings '/c/run-app.settings.json'"
        )
    );
}

#[test]
fn script_hermetic() {
    for (config, isolated, tail) in [
        (ConfigScope::All, false, "--setting-sources 'project,local'"),
        (ConfigScope::User, false, "--setting-sources ''"),
        (
            ConfigScope::All,
            true,
            "--setting-sources '' --strict-mcp-config --permission-prompts none",
        ),
    ] {
        let s = HeadlessSpec {
            config,
            isolated,
            hermetic: true,
            ..spec()
        };
        assert_eq!(script(&s), format!("{HEAD} --session-id 's-1' {tail}"));
    }
}

#[test]
fn interactive_hermetic() {
    let launch = claude(Env::new()).interactive_command(&InteractiveSpec {
        bin: Some("claude".into()),
        session_id: "s-1".to_owned(),
        hermetic: true,
        ..InteractiveSpec::default()
    });
    assert_eq!(
        launch.command,
        "claude --session-id 's-1' '--setting-sources' 'project,local'"
    );
    assert_eq!(launch.env, hermetic::env());
}

#[test]
fn interactive_sandbox() {
    let launch = claude(Env::new()).interactive_command(&InteractiveSpec {
        bin: Some("claude".into()),
        session_id: "s-1".to_owned(),
        sandbox: Some(SandboxExec {
            profile: "/p/profile.sb".to_owned(),
            env: vec![("TMPDIR".to_owned(), "/s/tmp".to_owned())],
            unset: strings(&["SSH_AUTH_SOCK"]),
            bin: None,
        }),
        disallowed_tools: strings(&["WebFetch"]),
        ..InteractiveSpec::default()
    });
    assert_eq!(
        launch.command,
        "/usr/bin/env -u 'SSH_AUTH_SOCK' 'TMPDIR=/s/tmp' '/usr/bin/sandbox-exec' -f '/p/profile.sb' \
         claude --session-id 's-1' '--disallowedTools' 'WebFetch'"
    );
}

#[test]
fn isolated_app_settings_merge() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("run-app.settings.json");
    fs::write(
        &file,
        r#"{"permissions":{"allow":["Read"],"defaultMode":"acceptEdits"},"disableAllHooks":false}"#,
    )
    .expect("write app settings");
    let s = HeadlessSpec {
        isolated: true,
        grant_mcp: strings(&["kira-space"]),
        user_mcp: strings(&["fake"]),
        app: Some(app(&[("settings", &file)])),
        ..spec()
    };
    let merged = dir.path().join("run-app.settings.isolated.json");
    let guard = args::write_merged(&s).expect("merge");
    let text = fs::read_to_string(&merged).expect("merged file");
    for want in [
        r#""defaultMode":"acceptEdits""#,
        r#""disableAllHooks":true"#,
        r#""serverName":"fake""#,
    ] {
        assert!(text.contains(want), "{want} in {text}");
    }
    let mode = fs::metadata(&merged)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let shell = script(&s);
    assert_eq!(shell.matches("--settings").count(), 1, "{shell}");
    assert!(shell.contains(&format!(
        "--settings {}",
        quote(&merged.display().to_string())
    )));
    drop(guard);
    assert!(!merged.exists(), "the merged file outlived the run");
}

#[test]
fn api_hosts_cloud_exact_only() {
    let mut env = BTreeMap::from([
        ("CLAUDE_CODE_USE_BEDROCK", "1"),
        ("AWS_REGION", "eu-west-1"),
        ("CLAUDE_CODE_USE_VERTEX", "1"),
        ("CLOUD_ML_REGION", "us-east5"),
    ]);
    let hosts = |env: &BTreeMap<&str, &str>| {
        claude(Env::new()).api_hosts(&|name| env.get(name).map(|v| (*v).to_owned()))
    };
    let got = hosts(&env);
    assert!(
        !got.suffixes
            .iter()
            .any(|s| s == "amazonaws.com" || s == "googleapis.com")
    );
    for host in [
        "bedrock-runtime.eu-west-1.amazonaws.com",
        "us-east5-aiplatform.googleapis.com",
    ] {
        assert!(
            got.exact.iter().any(|h| h == host),
            "{host}: {:?}",
            got.exact
        );
    }
    env.insert("AWS_REGION", "x.evil.com/");
    let got = hosts(&env);
    assert!(
        !got.exact.iter().any(|h| h.starts_with('b')),
        "{:?}",
        got.exact
    );
}

#[test]
fn load_hint_names_tools() {
    let tool = |name: &str| McpTool {
        server: "kira-space".to_owned(),
        tool: name.to_owned(),
    };
    let provider = claude(Env::new());
    assert_eq!(
        provider.load_hint(&[tool("state"), tool("create_task")]),
        r#"Load the tools first: ToolSearch with query "select:mcp__kira-space__state,mcp__kira-space__create_task"."#
    );
    assert_eq!(provider.load_hint(&[]), "");
}

#[test]
fn parse_mcp_list() {
    let raw = include_str!("../../testdata/mcp-list-2.1.316.txt");
    let parse = |out: &str| servers::ListServers.parse(out).expect("list");
    let want = [
        ("local", "stdio", "python3", "connected"),
        ("remote", "http", "127.0.0.1:9", "failed"),
        ("stream", "sse", "127.0.0.1:9", "failed"),
        ("authy", "http", "mcp.example.com:8443", "failed"),
        ("my_srv-2", "stdio", "true", "failed"),
        ("tick", "stdio", "npx", "connected"),
        ("cross", "stdio", "node", "failed"),
    ]
    .map(|(name, transport, target, status)| UserServer {
        name: name.to_owned(),
        transport: transport.to_owned(),
        target: target.to_owned(),
        status: status.to_owned(),
    });
    assert_eq!(parse(raw), want);
    let none = "No MCP servers configured. Use `claude mcp add` to add a server.\n";
    assert!(parse(none).is_empty());
    for (line, status) in [
        ("a: x - ! Needs authentication", "needsAuth"),
        ("a: x - … Pending…", "pending"),
        ("a: x - ? what", "unknown"),
    ] {
        let got = parse(line);
        assert_eq!(got.len(), 1, "{line}");
        assert_eq!(got[0].status, status, "{line}");
    }
}

fn log_of(recorded: &str) -> String {
    recorded
        .lines()
        .flat_map(stream::parse_line)
        .map(|line| line.text + "\n")
        .collect()
}

#[test]
fn parser_log_lines() {
    let text = log_of(include_str!("../../testdata/taskcreate.jsonl"));
    for part in [
        "session 33f903aa",
        "▸ Bash echo hi",
        "▸ TaskCreate",
        "result: success · 7 turns",
        "Done.",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}

#[test]
fn parser_denial_and_oversize() {
    let recorded = include_str!("../../testdata/denied.jsonl");
    let text = log_of(recorded);
    for part in [
        "▸ Bash touch x",
        "denied: Bash",
        "✕ Permission to use Bash has been denied.",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains("rm y") && !text.contains("more"), "{text}");
    let got = stream::parse_line(r#"{"type":"assistant","message":{"content":[{"type":"tex…"#);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].stream, STREAM_STDOUT);
    let result = recorded.lines().find_map(stream::parse_result);
    let want = RunResult {
        denials: strings(&["Bash"]),
        ..RunResult::default()
    };
    assert_eq!(result, Some(want));
}

fn program(dir: &Path, body: &str) {
    let path = dir.join("claude");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write program");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
}

/// A `claude` on `PATH` that appends each argument it gets to a file, one per line.
fn recorder(dir: &Path) -> (Claude, PathBuf) {
    let log = dir.join("argv");
    program(
        dir,
        &format!(
            "for a; do printf '%s\\n' \"$a\"; done >>{}",
            quote(&log.display().to_string())
        ),
    );
    let path = OsString::from(dir);
    (claude(vec![("PATH".into(), path)]), log)
}

const URL: &str = "http://127.0.0.1:8766/mcp";

#[test]
fn quote_round_trips() {
    for path in [
        "/plain/path/mcp-header-helper.sh",
        "/Users/vlad cirstean/.kira/mcp-header-helper.sh",
        "/tmp/weird's path/mcp-header-helper.sh",
    ] {
        let quoted = quote(path);
        assert!(
            quoted.starts_with('\'') && quoted.ends_with('\''),
            "{quoted}"
        );
    }
}

#[tokio::test]
async fn command_round_trips_through_shell() {
    for helper in [
        "/Users/a/.kira/mcp-header-helper.sh",
        "/Users/a b/.kira/mcp-header-helper.sh",
        "/Users/o'n/.kira/mcp-header-helper.sh",
    ] {
        let dir = tempfile::tempdir().expect("temp dir");
        let (provider, log) = recorder(dir.path());
        let cancel = CancellationToken::new();
        let installed = provider
            .installer()
            .install(&cancel, "kira-studio", URL, Path::new(helper))
            .await;
        assert_eq!(installed.outcome, OUTCOME_INSTALLED, "{}", installed.detail);
        let run = fs::read_to_string(&log).expect("argv");

        let copied = provider
            .installer()
            .command("kira-studio", URL, Path::new(helper));
        let text = format!("claude() {{ for a; do printf '%s\\n' \"$a\"; done; }}\n{copied}");
        let sh = Path::new("/bin/sh");
        let out = tool::run_io(&cancel, sh, &["-c", &text], None, None, &[]).await;
        assert!(out.result.is_ok(), "{:?}", out.result);
        assert_eq!(String::from_utf8_lossy(&out.stdout), run, "{helper}");
    }
}

#[tokio::test]
async fn install_quotes_the_header_helper_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (provider, log) = recorder(dir.path());
    let helper = "/Users/vlad cirstean/.kira/mcp-header-helper.sh";
    let cancel = CancellationToken::new();
    let result = provider
        .installer()
        .install(&cancel, "kira-studio", URL, Path::new(helper))
        .await;
    assert_eq!(result.outcome, OUTCOME_INSTALLED, "{}", result.detail);
    let argv = fs::read_to_string(log).expect("argv");
    let payload: serde_json::Value =
        serde_json::from_str(argv.lines().last().expect("payload")).expect("json");
    assert_eq!(payload["headersHelper"], quote(helper).as_str());
}

#[tokio::test]
async fn install_refuses_a_relative_header_helper_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (provider, log) = recorder(dir.path());
    let cancel = CancellationToken::new();
    let result = provider
        .installer()
        .install(&cancel, "kira-studio", URL, Path::new("relative/path.sh"))
        .await;
    assert_eq!(result.outcome, OUTCOME_INSTALL_FAILED);
    assert!(!log.exists(), "claude ran despite a relative helper path");
}
