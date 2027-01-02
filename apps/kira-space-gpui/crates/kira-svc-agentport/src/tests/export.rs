//! The export cases: the recorded previews, the order of an apply, restore and the JSON edit.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use kira_base::json::indent;
use kira_wire::Secret;
use kira_wire::agentport::{
    Backup, BackupsArgs, ExportApplyArgs, ExportPreview, ExportPreviewArgs, PortResult, RestoreArgs,
};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use super::rig::{Rig, masked, recorded, save_settings};
use crate::error::PortError;
use crate::jsonc::Edit;

#[derive(Deserialize)]
struct Case {
    name: String,
    before: String,
    steps: Vec<Step>,
    after: String,
}

#[derive(Deserialize)]
struct Step {
    op: String,
    path: Vec<String>,
    value: String,
}

#[test]
fn the_json_edit_writes_what_the_go_app_wrote() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../../testdata/jsonc.json")).expect("cases");
    for case in cases {
        let mut edit = Edit::new(&case.before).expect("object");
        for step in &case.steps {
            let path: Vec<&str> = step.path.iter().map(String::as_str).collect();
            let done = match step.op.as_str() {
                "set" => edit.set(&path, &step.value),
                _ => edit.append(&path, &step.value),
            };
            done.expect("edit");
        }
        // The recorded text keeps Go's compact insertions; a file in the canonical layout is
        // written back in it.
        let canonical = |text: &str| indent(text).map(|text| text + "\n");
        let want = if canonical(&case.before).as_ref() == Some(&case.before) {
            canonical(&case.after).expect("json")
        } else {
            case.after
        };
        assert_eq!(edit.finish().expect("finish"), want, "{}", case.name);
    }
}

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/import")
        .join(name);
    fs::read_to_string(path).expect("fixture")
}

fn program(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("script");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("mode");
}

/// A `claude` that lists one server and logs its other calls, under a shell that reads no
/// profile and sees only `bin`.
fn fake_claude(rig: &mut Rig) {
    let bin = rig.bin.display().to_string();
    program(
        &rig.bin.join("claude"),
        &format!(
            "if [ \"$2\" = list ]; then\n  \
             echo 'gh: https://api.example.com/mcp (HTTP) - ✓ Connected'\n\
             else\n  echo \"$*\" >> '{bin}/argv'\nfi"
        ),
    );
    let shell = rig.bin.join("shell");
    program(
        &shell,
        &format!("for last; do :; done\nPATH='{bin}'\neval \"$last\""),
    );
    rig.port.options.environ = vec![("SHELL".into(), shell.into())];
}

fn save_secret(rig: &Rig, name: &str, value: &str) {
    let saved: &dyn kira_svc_agentcfg::secrets::SecretStore = rig.secrets.as_ref();
    saved.put(name, &Secret(value.to_owned())).expect("secret");
}

async fn preview(rig: &Rig, provider: &str) -> ExportPreview {
    let args = ExportPreviewArgs {
        provider: provider.to_owned(),
    };
    rig.port
        .export_preview(&CancellationToken::new(), &args)
        .await
        .expect("preview")
}

async fn apply(
    rig: &Rig,
    token: &str,
    files: &[&str],
    servers: bool,
) -> Result<PortResult, PortError> {
    let args = ExportApplyArgs {
        token: token.to_owned(),
        files: files.iter().map(|role| (*role).to_owned()).collect(),
        servers,
    };
    rig.port
        .export_apply(&CancellationToken::new(), &args)
        .await
}

async fn backups(rig: &Rig, provider: &str) -> Vec<Backup> {
    let args = BackupsArgs {
        provider: provider.to_owned(),
    };
    rig.port
        .backups(&CancellationToken::new(), &args)
        .await
        .expect("backups")
}

async fn restore(rig: &Rig, provider: &str, file: &str) -> Result<PortResult, PortError> {
    let args = RestoreArgs {
        provider: provider.to_owned(),
        file: file.to_owned(),
    };
    rig.port.restore(&CancellationToken::new(), &args).await
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("read")
}

const CLAUDE_SETTINGS: &str = r#"env:
  P454_E: ${secret:gh-token}
  PLAIN: x
permissions:
  allow:
    - Bash(ls)
mcp_servers:
  gh:
    url: https://api.example.com/mcp
    headers:
      Authorization: Bearer ${secret:gh-token}
  tool:
    command: /usr/bin/tool
    args: ["--home", "${HOME}"]
hooks:
  mark:
    event: tool_end
    matcher: Edit
    command: echo marked
claude:
  model: sonnet
"#;

#[tokio::test]
async fn a_claude_export_matches_the_recorded_preview_writes_it_and_restores() {
    let mut rig = Rig::new(Vec::new());
    fake_claude(&mut rig);
    let seed = fixture("claude-settings.json");
    let dotfiles = rig.write("dotfiles/settings.json", &seed);
    let link = rig.home.join(".claude/settings.json");
    fs::create_dir_all(link.parent().expect("parent")).expect("folder");
    symlink(&dotfiles, &link).expect("link");
    let main = rig.write(".claude.json", &fixture("claude.json"));
    let memory = rig.write(".claude/CLAUDE.md", &fixture("CLAUDE.md"));
    save_secret(&rig, "gh-token", "hdr-p1049-value");
    save_settings(&rig, CLAUDE_SETTINGS);
    rig.context
        .save("Be brief.\n\nUse tabs.\n", "")
        .expect("context");

    let stale = preview(&rig, "claude").await;
    assert_eq!(
        masked(&stale),
        recorded("agent-port-export.json", "preview")
    );
    fs::write(&dotfiles, format!("{seed}\n")).expect("edit");
    let refused = apply(&rig, &stale.token, &["settings", "context"], true).await;
    assert_eq!(refused, Err(PortError::stale()));
    assert_eq!(read(&memory), "Use tabs.\n");
    fs::write(&dotfiles, &seed).expect("edit");

    let shown = preview(&rig, "claude").await;
    let done = apply(&rig, &shown.token, &["settings", "context"], true)
        .await
        .expect("apply");
    assert!(link.symlink_metadata().expect("link").is_symlink());
    assert_eq!(read(&memory), "Be brief.\n\nUse tabs.\n");
    assert_eq!(done.backups.len(), 3);
    assert_eq!(done.servers.len(), 2);
    let argv = read(&rig.bin.join("argv"));
    assert!(argv.contains("Bearer ${KIRA_SECRET_GH_TOKEN}"), "{argv}");
    assert!(!argv.contains("hdr-p1049-value"));
    assert!(!read(&dotfiles).contains("hdr-p1049-value"));

    let list = backups(&rig, "claude").await;
    let roles: Vec<&str> = list.iter().map(|backup| backup.role.as_str()).collect();
    assert_eq!(roles, ["settings", "context", "mcp"]);
    assert!(list[0].restorable && !list[2].restorable);
    assert_eq!(list[0].target, "~/.claude/settings.json");
    let mcp = restore(&rig, "claude", &list[2].file).await;
    assert!(matches!(mcp, Err(PortError::BadRequest(_))));
    assert_eq!(read(&main), fixture("claude.json"));
    let unknown = restore(&rig, "claude", "settings.json.kira-backup-../x").await;
    assert!(matches!(unknown, Err(PortError::BadRequest(_))));

    let undone = restore(&rig, "claude", &list[0].file)
        .await
        .expect("restore");
    assert_eq!(read(&dotfiles), seed);
    assert_eq!(undone.backups.len(), 1);
    let again = restore(&rig, "claude", &list[0].file)
        .await
        .expect("restore");
    assert!(again.written.is_empty() && again.notes.len() == 1);
}

#[tokio::test]
async fn an_opencode_export_matches_the_recorded_preview_and_restores() {
    let rig = Rig::new(Vec::new());
    let config_home = rig.home.join("xdg").into_os_string();
    rig.shell
        .lock()
        .expect("shell")
        .insert("XDG_CONFIG_HOME".to_owned(), config_home);
    let seed = fixture("opencode.jsonc");
    let config = rig.write("xdg/opencode/opencode.jsonc", &seed);
    rig.write("xdg/opencode/AGENTS.md", &fixture("AGENTS.md"));
    save_secret(&rig, "oc-token", "tok-p1049-value");
    save_settings(
        &rig,
        r#"permissions:
  deny:
    - Bash(rm:*)
mcp_servers:
  fresh:
    url: https://fresh.example.com/mcp
    headers:
      Authorization: Bearer ${secret:oc-token}
opencode:
  model: anthropic/claude-opus-4-1
"#,
    );
    rig.context
        .save("Prefer small PRs.\n", "")
        .expect("context");

    let shown = preview(&rig, "opencode").await;
    assert_eq!(
        masked(&shown),
        recorded("agent-port-export.json", "opencode")
    );
    // A `$schema` that OpenCode added since the preview is no change.
    let touched = seed.replacen('{', "{\"$schema\":\"https://opencode.ai/config.json\",", 1);
    fs::write(&config, &touched).expect("edit");
    let done = apply(&rig, &shown.token, &["config", "context"], false)
        .await
        .expect("apply");
    assert_eq!(done.written, [config.display().to_string()]);
    let written = read(&config);
    assert!(written.contains("// user comment"));
    assert!(!written.contains("tok-p1049-value"));

    let list = backups(&rig, "opencode").await;
    assert_eq!(list.len(), 1);
    restore(&rig, "opencode", &list[0].file)
        .await
        .expect("restore");
    assert_eq!(read(&config), seed);
}
