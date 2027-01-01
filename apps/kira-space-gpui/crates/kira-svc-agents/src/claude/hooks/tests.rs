use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use kira_process::run::Env;
use kira_process::tool;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::*;
use crate::cut::{MAX_HOOK_MESSAGE_BYTES, MAX_REPLY_BYTES, was_cut};
use crate::provider::HookCodec as _;

#[test]
fn a_path_that_cannot_be_quoted_is_refused() {
    assert_eq!(
        quoted(Path::new("/tmp/kira-agent-abc/hook")).ok(),
        Some("'/tmp/kira-agent-abc/hook'".to_owned())
    );
    assert!(quoted(Path::new("/tmp/kira-agent-'abc/hook")).is_err());
    assert!(quoted(Path::new("/tmp/kira-agent-\nabc/hook")).is_err());
}

#[test]
fn dropped_fields_never_reach_the_event() {
    let body = json!({
        "hook_event_name": "PostToolUse",
        "session_id": "sess-1",
        "cwd": "/repo",
        "tool_name": "Write",
        "tool_use_id": "tu-2",
        "transcript_path": "/h/.claude/projects/foo/transcript.jsonl",
        "tool_input": {"file_path": "/repo/secret.txt", "content": "seeded-content"},
        "tool_response": {"content": "seeded-content"},
        "background_tasks": [
            {"id": "a", "status": "running", "command": "seeded-content", "description": "seeded-content"},
        ],
    });
    let event = ClaudeHooks
        .decode_hook("term-1", body.to_string().as_bytes())
        .ok()
        .flatten()
        .expect("a tracked event");
    assert_eq!(event.data.tool_name, "Write");
    assert_eq!(event.data.tool_use_id, "tu-2");
    let kept = serde_json::to_string(&event.data).expect("encodes");
    assert!(
        !kept.contains("seeded-content") && !kept.contains("transcript"),
        "{kept}"
    );
}

#[test]
fn messages_are_cut_on_a_character_boundary() {
    // Three bytes a character, so a cut by bytes alone would split one.
    let long = "€".repeat(MAX_REPLY_BYTES);
    let body = json!({"hook_event_name": "Stop", "message": long, "last_assistant_message": long});
    let event = ClaudeHooks
        .decode_hook("term-1", body.to_string().as_bytes())
        .ok()
        .flatten()
        .expect("a tracked event");
    for (text, limit) in [
        (&event.data.message, MAX_HOOK_MESSAGE_BYTES),
        (&event.data.last_assistant_message, MAX_REPLY_BYTES),
    ] {
        assert!(
            text.len() <= limit && was_cut(text, limit),
            "{}",
            text.len()
        );
    }
}

#[test]
fn a_text_cut_inside_an_emoji_still_decodes() {
    let body = br#"{"hook_event_name":"Stop","last_assistant_message":"done \ud83d"}"#;
    let event = ClaudeHooks
        .decode_hook("term-1", body)
        .ok()
        .flatten()
        .expect("a tracked event");
    assert_eq!(event.data.last_assistant_message, "done \u{fffd}");
}

/// The user's hooks, folders and status line stay, with Kira's in front.
#[test]
fn hooks_join_the_settings_kira_already_wrote() {
    let paths = HookPaths {
        dir: PathBuf::from("/k"),
        socket: PathBuf::from("/k/s"),
        curl: Some(PathBuf::from("/usr/bin/curl")),
    };
    let own = json!({
        "model": "opus",
        "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine"}]}]},
        "permissions": {"additionalDirectories": ["/a"]},
        "statusLine": {"type": "command", "command": "my-line", "padding": 2},
    });
    let launch = HookLaunch {
        terminal_id: "t1".to_owned(),
        token: "tok".to_owned(),
        command: "claude".to_owned(),
        add_dirs: vec![PathBuf::from("/a"), PathBuf::from("/b")],
        status_line: true,
        config: Some(own.to_string().into_bytes()),
    };
    let composed = ClaudeHooks.compose(&launch, &paths).expect("composes");
    assert_eq!(composed.command, "claude");
    let doc: Value = serde_json::from_slice(&composed.config.expect("merged")).expect("json");
    assert_eq!(doc["model"], "opus");
    assert_eq!(doc["hooks"]["Stop"][0]["hooks"][0]["command"], "'/k/hook'");
    assert_eq!(doc["hooks"]["Stop"][1]["hooks"][0]["command"], "mine");
    assert_eq!(
        doc["permissions"]["additionalDirectories"],
        json!(["/a", "/b"])
    );
    assert_eq!(doc["statusLine"]["command"], "'/k/hook' statusline");
    assert_eq!(doc["statusLine"]["padding"], 2);
    assert!(
        composed
            .env
            .contains(&("KIRA_USER_STATUSLINE".to_owned(), "my-line".to_owned()))
    );
}

/// Nothing is posted without the whole session environment, and the shim still exits 0.
#[tokio::test]
async fn the_shim_is_inert_without_the_session_environment() {
    let dir = tempfile::tempdir().expect("folder");
    let shim = dir.path().join("hook");
    let curl = dir.path().join("curl");
    let posted = dir.path().join("posted");
    let fake = format!(
        "#!/bin/sh\ncat >/dev/null\necho post >> '{}'\n",
        posted.display()
    );
    for (path, text) in [(&shim, SHIM), (&curl, fake.as_str())] {
        std::fs::write(path, text).expect("written");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).expect("mode");
    }
    let cancel = CancellationToken::new();
    let run = async |session: &[(&str, &str)]| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut env: Env = vec![
            ("PATH".into(), path),
            ("KIRA_AGENT_CURL".into(), curl.clone().into()),
        ];
        env.extend(
            session
                .iter()
                .map(|&(name, value)| (name.into(), value.into())),
        );
        let sh = Path::new("/bin/sh");
        let event = br#"{"hook_event_name":"Stop"}"#;
        let out = tool::run_io(&cancel, sh, &[&shim], None, Some(&env), event).await;
        assert!(out.result.is_ok(), "{:?}", out.result);
    };
    let posts = || std::fs::read_to_string(&posted).map_or(0, |text| text.lines().count());
    run(&[]).await;
    run(&[(TOKEN_ENV, "tok")]).await;
    run(&[(TERMINAL_ENV, "t1")]).await;
    assert_eq!(posts(), 0);
    run(&[
        (TOKEN_ENV, "tok"),
        (TERMINAL_ENV, "t1"),
        (SOCKET_ENV, "/nowhere"),
    ])
    .await;
    assert_eq!(posts(), 1);
}
