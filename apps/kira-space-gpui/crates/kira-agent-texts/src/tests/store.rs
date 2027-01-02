//! The overrides file: saving, falling back and reading what another process wrote.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::time::{Duration, SystemTime};

use crate::{
    FILE, SaveError, Snapshot, Source as _, Store, decode_overrides, entry, hash,
    validate_overrides,
};
use kira_wire::llmprompts::{Change, Problem};
use serde_json::Value as Json;

const LINE: &str = "ade.step.sentBack";

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::with_clock(dir.path().join(FILE), || 1_700_000_000_000);
    (dir, store)
}

fn change(id: &str, text: &str, base: &str) -> Change {
    Change {
        id: id.into(),
        text: text.into(),
        base_hash: hash(base),
    }
}

fn save(store: &Store, id: &str, text: &str) -> Snapshot {
    let base = store.snapshot().states[id].text.clone();
    store.save(&[change(id, text, &base)]).unwrap()
}

fn file(store: &Store) -> Json {
    serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap()
}

fn default_of(id: &str) -> &'static str {
    entry(id).unwrap().default
}

#[test]
fn an_override_is_saved_and_reset() {
    let (_dir, store) = store();
    let text = "{{.Step}} {{.Reason}} <&>!";
    let snapshot = save(&store, LINE, text);
    assert_eq!(snapshot.revision, 1);
    assert!(snapshot.states[LINE].overridden);
    assert_eq!(store.resolve(LINE).text, text);
    assert_eq!(
        file(&store),
        serde_json::from_str::<Json>(include_str!("../../testdata/go/store_saved.json")).unwrap()
    );
    let mode = fs::metadata(store.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let snapshot = save(&store, LINE, default_of(LINE));
    assert!(!snapshot.states[LINE].overridden);
    assert!(!store.resolve(LINE).overridden);
}

#[test]
fn an_outside_rewrite_is_read() {
    let (_dir, store) = store();
    save(&store, LINE, "{{.Step}} {{.Reason}}!");
    let text = fs::read_to_string(store.path())
        .unwrap()
        .replacen("}}!", "}}?", 1);
    fs::write(store.path(), text).unwrap();
    // Far ahead of any write, whatever the clock says.
    let later = SystemTime::UNIX_EPOCH + Duration::from_secs(4_000_000_000);
    let handle = fs::File::options().write(true).open(store.path()).unwrap();
    handle.set_modified(later).unwrap();
    assert_eq!(store.resolve(LINE).text, "{{.Step}} {{.Reason}}?");
}

#[test]
fn a_corrupt_file_gives_the_defaults() {
    for bad in ["{nope", r#"{"version":2}"#, "[]"] {
        let (_dir, store) = store();
        fs::write(store.path(), bad).unwrap();
        assert!(!store.resolve(LINE).overridden, "{bad}");
        assert_eq!(store.resolve(LINE).text, default_of(LINE));
        assert!(!store.snapshot().error.is_empty(), "{bad}");
        assert_eq!(store.revision(), 0);
    }
}

#[derive(serde::Deserialize)]
struct Pruned {
    input: Json,
    file: Json,
    revision: u64,
    valid: BTreeMap<String, String>,
    states: BTreeMap<String, GoState>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GoState {
    text: String,
    overridden: bool,
    invalid: String,
    default_changed: bool,
    updated_at: i64,
}

#[test]
fn a_file_is_pruned_and_judged_as_go_does() {
    let want: Pruned =
        serde_json::from_str(include_str!("../../testdata/go/store_pruned.json")).unwrap();
    let (_dir, store) = store();
    fs::write(store.path(), want.input.to_string()).unwrap();
    let snapshot = store.snapshot();
    assert_eq!(file(&store), want.file);
    assert_eq!(snapshot.revision, want.revision);
    assert_eq!(store.overrides(), (want.revision, want.valid));
    assert_eq!(snapshot.states.len(), want.states.len());
    for (id, want) in want.states {
        let got = &snapshot.states[id.as_str()];
        assert_eq!(
            (
                &got.text,
                got.overridden,
                &got.invalid,
                got.default_changed,
                got.updated_at
            ),
            (
                &want.text,
                want.overridden,
                &want.invalid,
                want.default_changed,
                want.updated_at
            ),
            "{id}"
        );
    }
}

/// Config sync takes the overrides together, so what the store keeps has to pass its validator:
/// after unknown ids are dropped, and with git fragments left out of texts that offer them.
#[test]
fn what_the_store_keeps_passes_sync_validation() {
    let (_dir, store) = store();
    let doc = serde_json::json!({"version": 1, "revision": 4, "overrides": {
        "dbmcp.tool.kube_read": {"text": "x"},
        "dbmcp.tool.api_request": {"text": "x"},
        LINE: {"text": "{{.Step}} {{.Reason}}!"},
    }});
    fs::write(store.path(), doc.to_string()).unwrap();
    store.snapshot();
    for (id, text) in [
        ("headless.space.suffix", "Use git and gh as you see fit."),
        (
            "headless.space.instructions",
            r#"{{template "space.rule.finish"}}"#,
        ),
        (
            "space.compact.reminder",
            concat!(
                r#"{{template "space.rule.folder" .}}"#,
                "\n",
                r#"{{template "space.rule.links"}}"#,
                "\n",
                r#"{{template "space.rule.finish"}}"#,
                "\n",
                r#"{{template "space.rule.playbooks" .}}"#,
            ),
        ),
    ] {
        save(&store, id, text);
    }
    let texts = decode_overrides(&fs::read(store.path()).unwrap()).unwrap();
    assert_eq!(texts.len(), 4, "{texts:?}");
    assert_eq!(validate_overrides(&texts), None);
}

#[test]
fn a_stale_or_invalid_save_changes_nothing() {
    let (_dir, store) = store();
    let stale = store.save(&[change(LINE, "{{.Step}} {{.Reason}}", "stale")]);
    assert!(matches!(stale, Err(SaveError::Conflict)));

    let invalid = store.save(&[change(LINE, "{{.Nope}}", default_of(LINE))]);
    assert!(matches!(invalid, Err(SaveError::Problems(ref p)) if !p.is_empty()));

    let twice = store.save(&[
        change("gone", "x", ""),
        change("ade.repoLine", "{{.Base}}", default_of("ade.repoLine")),
        change("ade.repoLine", "y", ""),
    ]);
    let want: Json =
        serde_json::from_str(include_str!("../../testdata/go/store_errors.json")).unwrap();
    let want: Vec<Problem> = serde_json::from_value(want["problems"].clone()).unwrap();
    assert!(matches!(twice, Err(SaveError::Problems(ref p)) if *p == want));
    assert_eq!(store.revision(), 0);
    assert!(!store.path().exists());
}
