//! The import cases: the recorded item lists, the states against the current settings and the
//! order of an apply.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use kira_base::sync::lock;
use kira_svc_agentcfg::secrets::{Opened, SecretStore, SecretStoreError};
use kira_wire::Secret;
use kira_wire::agentport::{
    ImportApplyArgs, ImportPreview, ImportPreviewArgs, ImportSelection, Item, PortResult,
};
use kira_wire::secrets::Status;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::rig::{Rig, Secrets, masked, recorded, save_settings};
use crate::error::PortError;
use crate::item::{CONFLICT, NEW, Node, Op, PlanItem, SAME, SKIPPED};

/// A fixture with its `@NAME@` marks filled with `<prefix><name>`.
fn fixture(name: &str, prefix: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/import")
        .join(name);
    let mut text = fs::read_to_string(path).expect("fixture");
    for mark in [
        "JIRA", "APIKEY", "OAUTH", "GH", "NOTES", "TEAM", "OCTOKEN", "OCHDR", "OCKEY",
    ] {
        text = text.replace(&format!("@{mark}@"), &format!("{prefix}{mark}"));
    }
    text
}

const SHAPED: &str = "sk-p454-0123456789abcdef0123456789abcdef";
/// No shape gives these away: the place and the name must.
const SHAPELESS: &str = "p635-plain-";

async fn preview(rig: &Rig, provider: &str) -> ImportPreview {
    let args = ImportPreviewArgs {
        provider: provider.to_owned(),
    };
    let cancel = CancellationToken::new();
    rig.port
        .import_preview(&cancel, &args)
        .await
        .expect("preview")
}

async fn apply(rig: &Rig, args: &ImportApplyArgs) -> Result<PortResult, PortError> {
    rig.port.import_apply(&CancellationToken::new(), args).await
}

/// Every new or conflicting item but `skip`, the context in `mode`.
fn select(preview: &ImportPreview, mode: &str, skip: &[&str]) -> ImportApplyArgs {
    let items = preview
        .items
        .iter()
        .filter(|item| item.state == NEW || item.state == CONFLICT)
        .filter(|item| !skip.contains(&item.id.as_str()))
        .map(|item| ImportSelection {
            id: item.id.clone(),
            mode: if item.kind == "context" {
                mode.to_owned()
            } else {
                String::new()
            },
        })
        .collect();
    ImportApplyArgs {
        token: preview.token.clone(),
        items,
    }
}

fn settings_text(rig: &Rig) -> String {
    rig.settings.view().expect("view").text
}

fn state<'a>(items: &'a [Item], id: &str) -> &'a str {
    let item = items.iter().find(|item| item.id == id);
    item.map_or("absent", |item| item.state.as_str())
}

#[tokio::test]
async fn a_claude_import_matches_the_recorded_items_and_writes_them() {
    let rig = Rig::new(Vec::new());
    let native = [
        (".claude/settings.json", "claude-settings.json"),
        (".claude.json", "claude.json"),
        (".claude/CLAUDE.md", "CLAUDE.md"),
    ];
    for (to, from) in native {
        rig.write(to, &fixture(from, SHAPED));
    }
    save_settings(&rig, &fixture("settings.yaml", SHAPED));
    rig.context
        .save(&fixture("context.md", SHAPED), "")
        .expect("context");

    let first = preview(&rig, "claude").await;
    assert_eq!(
        masked(&first),
        recorded("agent-port-import.json", "preview")
    );

    let args = select(&first, "append", &["claude/model"]);
    let result = apply(&rig, &args).await.expect("apply");
    assert_eq!(apply(&rig, &args).await, Err(PortError::expired()));
    assert_eq!(
        result.secrets,
        ["env-jira_token", "gh-authorization", "notes-api_key"]
    );
    assert_eq!(result.written.len(), 2);
    let yaml = settings_text(&rig);
    for want in [
        "# kept by the import",
        "Bearer ${secret:gh-authorization}",
        "model: sonnet",
    ] {
        assert!(yaml.contains(want), "{want} not in {yaml}");
    }
    assert!(!yaml.contains(SHAPED));
    assert_eq!(rig.context.view().text, "Be brief.\n\nUse tabs.\n");
    assert_eq!(
        lock(&rig.secrets.values).get("gh-authorization"),
        Some(&format!("{SHAPED}GH"))
    );

    let again = preview(&rig, "claude").await;
    // A saved hook is found again under the next free name.
    for id in [
        "mcp/gh",
        "mcp/notes",
        "env/JIRA_TOKEN",
        "claude/status_line",
        "allow/Read",
        "hook/posttooluse-2",
    ] {
        assert_eq!(state(&again.items, id), SAME, "{id}");
    }
}

#[tokio::test]
async fn a_journey_import_matches_and_orders_a_new_file() {
    let rig = Rig::new(Vec::new());
    let native = [
        (".claude/settings.json", "journey-settings.json"),
        (".claude.json", "journey-claude.json"),
        (".claude/CLAUDE.md", "journey-CLAUDE.md"),
    ];
    for (to, from) in native {
        rig.write(to, &fixture(from, SHAPELESS));
    }
    let first = preview(&rig, "claude").await;
    assert_eq!(
        masked(&first),
        recorded("agent-port-journey.json", "import")
    );

    apply(&rig, &select(&first, "replace", &[]))
        .await
        .expect("apply");
    let yaml = settings_text(&rig);
    assert!(!yaml.contains(SHAPELESS), "{yaml}");
    let keys: Vec<&str> = yaml.lines().filter(|line| !line.starts_with(' ')).collect();
    assert_eq!(
        keys,
        ["env:", "permissions:", "mcp_servers:", "hooks:", "claude:"]
    );
}

#[tokio::test]
async fn an_opencode_import_matches_the_recorded_items() {
    let rig = Rig::new(Vec::new());
    let xdg = rig.home.join("xdg");
    {
        let mut shell = lock(&rig.shell);
        shell.insert("XDG_CONFIG_HOME".to_owned(), xdg.into());
        shell.insert("HOME".to_owned(), rig.home.clone().into());
    }
    rig.write(
        "xdg/opencode/opencode.jsonc",
        &fixture("opencode.jsonc", SHAPED),
    );
    rig.write("xdg/opencode/AGENTS.md", &fixture("AGENTS.md", SHAPED));
    let first = preview(&rig, "opencode").await;
    assert_eq!(
        masked(&first),
        recorded("agent-port-import.json", "opencode")
    );
    apply(&rig, &select(&first, "append", &[]))
        .await
        .expect("apply");
    assert_eq!(lock(&rig.secrets.values).len(), 2);
}

#[test]
fn a_state_is_the_worst_of_what_its_edits_meet() {
    let current = json!({
        "claude": {"status_line": {"command": "x", "padding": 1.0}},
        "permissions": {"allow": ["Read"]},
    });
    let line = |padding| Node::Map(vec![("command".into(), Node::text("x")), padding]);
    let padded = |n| line(("padding".into(), Node::Int(n)));
    let read = || Op::append(&["permissions", "allow"], Node::text("Read"));
    let bash = || Op::append(&["permissions", "allow"], Node::text("Bash"));
    let model = || Op::set(&["claude", "model"], Node::text("opus"));
    let status = |n| Op::set(&["claude", "status_line"], padded(n));
    let cases = [
        (
            "an equal value, however typed",
            vec![status(1)],
            false,
            SAME,
        ),
        ("a listed entry", vec![read()], false, SAME),
        ("an unlisted entry", vec![bash()], false, NEW),
        ("an absent key", vec![model()], false, NEW),
        ("another value", vec![status(2)], false, CONFLICT),
        (
            "new after conflict",
            vec![status(2), model()],
            false,
            CONFLICT,
        ),
        ("an equal item elsewhere", vec![model()], true, SAME),
    ];
    for (name, ops, same, want) in cases {
        let mut item = PlanItem::new("id", "kind", "source");
        item.ops = ops;
        item.same = same;
        item.resolve_state(&current);
        assert_eq!(item.item.state, want, "{name}");
        assert_eq!(item.item.current.is_empty(), want != CONFLICT, "{name}");
    }
}

#[tokio::test]
async fn a_secret_name_is_reused_only_for_an_equal_readable_value() {
    let rig = Rig::new(Vec::new());
    rig.write(
        ".claude/settings.json",
        r#"{"env":{"A_TOKEN":"one","B_TOKEN":"two","C_TOKEN":"three"}}"#,
    );
    lock(&rig.secrets.values).extend([
        ("env-a_token".to_owned(), "one".to_owned()),
        ("env-b_token".to_owned(), "other".to_owned()),
    ]);
    lock(&rig.secrets.unreadable).insert("env-c_token".to_owned());
    let found = preview(&rig, "claude").await;
    let slots: BTreeMap<&str, bool> = found
        .items
        .iter()
        .flat_map(|item| &item.secrets)
        .map(|slot| (slot.name.as_str(), slot.reuse))
        .collect();
    let want = [
        ("env-a_token", true),
        ("env-b_token-2", false),
        ("env-c_token-2", false),
    ];
    assert_eq!(slots, want.into_iter().collect());
}

type OnPut = Box<dyn Fn(&str) + Send + Sync>;

/// The rig's store, doing something else to the disk as a secret is saved.
struct Meddling {
    inner: Arc<Secrets>,
    on_put: OnPut,
}

impl SecretStore for Meddling {
    fn status(&self) -> Status {
        self.inner.status()
    }

    fn names(&self) -> Result<Vec<String>, SecretStoreError> {
        self.inner.names()
    }

    fn open(&self) -> Result<Opened, SecretStoreError> {
        self.inner.open()
    }

    fn put(&self, name: &str, value: &Secret) -> Result<(), SecretStoreError> {
        (self.on_put)(name);
        self.inner.put(name, value)
    }

    fn delete(&self, name: &str) -> Result<(), SecretStoreError> {
        self.inner.delete(name)
    }
}

/// Where a step of an apply fails.
#[derive(Clone, Copy, Debug)]
enum Fails {
    BadItem,
    SettingsChanged,
    SecondPut,
    NameTaken,
    NoStore,
    SettingsSave,
    ContextSave,
}

#[tokio::test]
async fn a_failed_apply_leaves_no_secret_behind_without_its_settings() {
    let cases = [
        Fails::BadItem,
        Fails::SettingsChanged,
        Fails::SecondPut,
        Fails::NameTaken,
        Fails::NoStore,
        Fails::SettingsSave,
        Fails::ContextSave,
    ];
    for fails in cases {
        let mut rig = Rig::new(Vec::new());
        rig.write(
            ".claude/settings.json",
            r#"{"env":{"A_TOKEN":"one","B_TOKEN":"two"}}"#,
        );
        rig.write(".claude/CLAUDE.md", "Use tabs.");
        let found = preview(&rig, "claude").await;
        let mut args = select(&found, "replace", &[]);
        let settings = PathBuf::from(rig.settings.view().expect("view").path);
        let folder = settings.parent().expect("folder").to_owned();
        fs::create_dir_all(&folder).expect("folder");
        let mut sealed = Vec::new();
        match fails {
            Fails::BadItem => args.items.push(ImportSelection {
                id: "env/NONE".to_owned(),
                mode: String::new(),
            }),
            Fails::SettingsChanged => save_settings(&rig, "env: {X: y}\n"),
            Fails::SecondPut => {
                *lock(&rig.secrets.refused) = Some("env-b_token".to_owned());
            }
            Fails::NameTaken => {
                lock(&rig.secrets.values).insert("env-b_token".into(), "theirs".into());
                sealed.push("env-b_token");
            }
            Fails::NoStore => rig.port.options.secrets = None,
            Fails::SettingsSave | Fails::ContextSave => {
                let (file, text) = match fails {
                    Fails::SettingsSave => (settings.clone(), "env: {X: y}\n"),
                    _ => (folder.join("context.md"), "Theirs.\n"),
                };
                rig.port.options.secrets = Some(Arc::new(Meddling {
                    inner: Arc::clone(&rig.secrets),
                    on_put: Box::new(move |_| fs::write(&file, text).expect("meddle")),
                }));
            }
        }
        if matches!(fails, Fails::ContextSave) {
            // The saved settings stay, and so do the secrets they name.
            sealed.extend(["env-a_token", "env-b_token"]);
        }
        let error = apply(&rig, &args).await.expect_err("refused");
        let kind_holds = match fails {
            Fails::BadItem | Fails::NoStore => matches!(error, PortError::BadRequest(_)),
            Fails::SecondPut => matches!(error, PortError::Failed(_)),
            _ => error == PortError::stale(),
        };
        assert!(kind_holds, "{fails:?}: {error:?}");
        let left: Vec<String> = lock(&rig.secrets.values).keys().cloned().collect();
        assert_eq!(left, sealed, "{fails:?}");
        let saved = settings_text(&rig).contains("${secret:env-a_token}");
        assert_eq!(saved, matches!(fails, Fails::ContextSave), "{fails:?}");
    }
}

#[tokio::test]
async fn a_null_in_a_list_reads_as_empty() {
    let rig = Rig::new(Vec::new());
    rig.write(
        ".claude.json",
        r#"{"mcpServers":{"n":{"command":"run","args":[null,"a"],"env":{"E":null}}}}"#,
    );
    rig.write(
        ".claude/settings.json",
        r#"{"permissions":{"allow":[null,"Read"]},"hooks":{"Stop":[null,{"hooks":[null]}]}}"#,
    );
    let shown = preview(&rig, "claude").await;
    for (id, want) in [
        ("mcp/n", NEW),
        ("allow/Read", NEW),
        ("allow/", SKIPPED),
        ("hook-skip/Stop/", SKIPPED),
    ] {
        assert_eq!(state(&shown.items, id), want, "{id}");
    }

    rig.write(".config/opencode/opencode.json", r#"{"plugin":[null]}"#);
    let shown = preview(&rig, "opencode").await;
    assert_eq!(state(&shown.items, "opencode/plugin/"), SKIPPED);
}
