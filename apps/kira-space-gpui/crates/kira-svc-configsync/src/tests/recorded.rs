//! Answers recorded from the Go configsync (`testdata/generator_test.go.txt`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use kira_wire::configsync::Row;
use serde_json::Value;

use crate::apply::{self, HostWrite};
use crate::entries::{agent_settings_entries, encode_base, prompt_entries};
use crate::journal;
use crate::plan::{Checks, Env, build_plan, shared_problem};
use crate::repos::{
    RepoFiles, RepoSet, RepoTarget, base_name, classify_origins, repo_entries, shared_origin_key,
};
use crate::rows::{Choices, preview};
use crate::settings;
use crate::state;
use crate::tree::{Blob, SharedTree};

const ORIGIN: &str = "https://example.com/acme/app.git\n";
pub(crate) const NOW: &str = "2026-05-04T03:02:01Z";

pub(crate) struct NoChecks;

impl Checks for NoChecks {
    fn validate(&self, _: &str, _: &str, _: &[u8]) -> Option<String> {
        None
    }

    fn unset_secrets(&self, _: &str, _: &[String]) -> Vec<String> {
        Vec::new()
    }
}

pub(crate) struct Repos;

impl RepoFiles for Repos {
    fn targets(&self) -> Vec<RepoTarget> {
        vec![RepoTarget {
            repo_id: "/work/app".to_owned(),
            file: "app.yaml".to_owned(),
            local_problem: false,
        }]
    }

    fn check_shared(&self, _: &[u8]) -> Option<String> {
        None
    }

    fn check_local(&self, _: &str, _: &[u8]) -> Option<String> {
        None
    }

    fn new_file(&self, _: &str, _: &BTreeSet<String>) -> Result<(String, Vec<u8>), String> {
        Ok(("app.yaml".to_owned(), b"path: /work/app\n".to_vec()))
    }

    fn shared_text(&self, _: &str, _: &str) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }

    fn reload(&self) {}
}

fn testdata() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

fn json_of<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let bytes = fs::read(testdata().join(format!("{name}.txt"))).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// A recorded folder: each file's text by relative path.
pub(crate) fn bundle(name: &str) -> BTreeMap<String, String> {
    json_of(name)
}

fn recorded() -> Value {
    json_of("recorded")
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().unwrap()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// Every file under `root` by relative path; empty folders do not count.
pub(crate) fn tree_of(root: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(dir).into_iter().flatten().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_str().unwrap();
                out.insert(relative.to_owned(), fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// A recorded home in a temporary folder, its own path put back.
pub(crate) fn home(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path().to_str().unwrap();
    for (relative, content) in bundle(name) {
        let path = dir.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content.replace("{HOME}", here)).unwrap();
    }
    dir
}

fn portable(home: &Path) -> BTreeMap<String, String> {
    let here = home.to_str().unwrap();
    tree_of(home)
        .into_iter()
        .map(|(path, content)| (path, content.replace(here, "{HOME}")))
        .collect()
}

pub(crate) fn shared(commit: &str) -> SharedTree {
    let files = bundle("shared");
    let blobs: Vec<Blob> = files
        .keys()
        .map(|path| Blob {
            path: path.clone(),
            object: path.clone(),
        })
        .collect();
    SharedTree::read(commit, blobs.len(), &blobs, |object| {
        Ok(files[object].clone().into_bytes())
    })
    .unwrap()
}

pub(crate) fn repo_set() -> RepoSet {
    RepoSet::new(Repos.targets(), &|_| classify_origins(ORIGIN))
}

/// Same bytes, but the two YAML files an edit lays out its own way are compared by value.
fn assert_homes(ours: &BTreeMap<String, String>, theirs: &BTreeMap<String, String>) {
    assert_eq!(
        ours.keys().collect::<Vec<_>>(),
        theirs.keys().collect::<Vec<_>>()
    );
    for (path, content) in ours {
        let edited = path.ends_with("agent/settings.yaml") || path.ends_with("repos/app.yaml");
        if edited && path.starts_with("config/") && !path.contains(".sync") {
            // What a merge compares: a date stays a date, whatever its spelling.
            let parse = if path.ends_with("repos/app.yaml") {
                repo_entries
            } else {
                agent_settings_entries
            };
            let canon = |t: &str| parse(t.as_bytes()).unwrap().canon;
            assert_eq!(canon(content), canon(&theirs[path]), "{path}");
        } else {
            assert_eq!(content, &theirs[path], "{path}");
        }
    }
}

#[test]
fn entries_and_bases_are_go_bytes() {
    let recorded = recorded();
    for case in list(&recorded, "entries") {
        let (module, source) = (text(case, "module"), text(case, "source"));
        let parse = match module {
            "prompts" => prompt_entries,
            "repos" => repo_entries,
            _ => agent_settings_entries,
        };
        let parsed = parse(source.as_bytes());
        let failed = case["failed"].as_bool().unwrap_or(false);
        assert_eq!(parsed.is_err(), failed, "{module} {source:?} {parsed:?}");
        let Ok(set) = parsed else { continue };
        let canon: BTreeMap<String, String> = case
            .get("canon")
            .map(|c| serde_json::from_value(c.clone()).unwrap())
            .unwrap_or_default();
        assert_eq!(set.canon, canon, "{module} {source:?}");
        let order: Vec<String> = case
            .get("order")
            .and_then(|o| serde_json::from_value(o.clone()).ok())
            .unwrap_or_default();
        assert_eq!(set.order, order, "{module} {source:?}");
    }
    for case in list(&recorded, "base") {
        let canon: BTreeMap<String, String> =
            serde_json::from_value(case["input"].clone()).unwrap();
        assert_eq!(encode_base(&canon).unwrap(), text(case, "text"));
    }
}

/// Go decodes these; `kira-config` refuses them, so the unit is blocked and keeps its base.
#[test]
fn what_config_files_may_not_hold_blocks_a_unit() {
    for source in [
        "x: {1: one}\n",
        "x: [{2024-01-01: x}]\n",
        "a: &b {k: 1}\nc: *b\n",
        "a: &b {k: 1}\nc: {<<: *b}\n",
    ] {
        assert!(
            agent_settings_entries(source.as_bytes()).is_err(),
            "{source:?}"
        );
    }
}

#[test]
fn state_journal_and_settings_are_go_bytes() {
    let recorded = recorded();
    for case in list(&recorded, "state") {
        let expected = text(case, "text");
        let decoded = state::decode(expected.as_bytes());
        assert_eq!(state::encode(&decoded).unwrap(), expected);
    }
    for case in list(&recorded, "journal") {
        let input = &case["input"];
        let files = input["files"].as_array().into_iter().flatten();
        let written = journal::Journal {
            state: text(input, "state").to_owned(),
            backup: text(input, "backup").to_owned(),
            commit: text(input, "commit").to_owned(),
            applied_at: text(input, "appliedAt").to_owned(),
            files: files
                .map(|file| journal::JournalEntry {
                    module: text(file, "module").to_owned(),
                    file: text(file, "file").to_owned(),
                    existed: file["existed"].as_bool().unwrap(),
                })
                .collect(),
        };
        assert_eq!(journal::encode(&written).unwrap(), text(case, "text"));
    }
    for case in list(&recorded, "settings") {
        let expected = text(case, "text");
        let decoded = settings::decode(expected.as_bytes()).unwrap();
        assert_eq!(settings::encode(&decoded).unwrap(), expected);
    }
}

#[test]
fn gate_and_ids_answer_as_go() {
    let recorded = recorded();
    let dir = tempfile::tempdir().unwrap();
    let env = Env {
        home: dir.path(),
        checks: &NoChecks,
        repos: Some(&Repos),
    };
    for case in list(&recorded, "gate") {
        let (module, file) = (text(case, "module"), text(case, "file"));
        let source = text(case, "source");
        let problem = shared_problem(&env, module, file, source.as_bytes());
        assert_eq!(
            problem.unwrap_or_default(),
            text(case, "problem"),
            "{source:?}"
        );
    }
    for (id, name) in recorded["repoBase"].as_object().unwrap() {
        assert_eq!(Some(base_name(id).as_str()), name.as_str());
    }
    for (source, key) in recorded["originKey"].as_object().unwrap() {
        assert_eq!(
            Some(shared_origin_key(source.as_bytes()).as_str()),
            key.as_str()
        );
    }
    let targets = vec![
        Repos.targets().remove(0),
        RepoTarget {
            repo_id: "/b".to_owned(),
            file: String::new(),
            local_problem: false,
        },
    ];
    let set = RepoSet::new(targets, &|id| {
        classify_origins(if id == "/b" { "" } else { ORIGIN })
    });
    assert_eq!(set.fingerprint, text(&recorded, "fingerprint"));
}

#[test]
fn first_pull_writes_what_go_wrote() {
    let go: Value = json_of("first-preview");
    let dir = home("journal_applying_before");
    let env = Env {
        home: dir.path(),
        checks: &NoChecks,
        repos: Some(&Repos),
    };
    let settings = settings::load(dir.path()).unwrap();
    let tree = shared(text(&go, "commit"));
    let plan = build_plan(&env, &tree, &settings, &repo_set()).unwrap();
    let now: Timestamp = NOW.parse().unwrap();
    let ours = preview(&env, &plan, "token".to_owned(), now.as_millisecond());
    let rows: Vec<Row> = serde_json::from_value(go["rows"].clone()).unwrap();
    assert_eq!(ours.rows, rows);
    apply::verify(&env, &plan, &tree.commit, &repo_set()).unwrap();
    apply::apply(&env, &HostWrite, &plan, &Choices::new(), now).unwrap();
    assert_homes(&portable(dir.path()), &bundle("home"));
    let again = build_plan(&env, &tree, &settings, &repo_set()).unwrap();
    assert_eq!(again.changes(), 0, "{:?}", again.rows());
}

#[test]
fn a_home_of_go_shows_no_change_and_keeps_its_bytes() {
    let dir = home("home");
    let env = Env {
        home: dir.path(),
        checks: &NoChecks,
        repos: Some(&Repos),
    };
    let before = tree_of(dir.path());
    let loaded = settings::load(dir.path()).unwrap();
    let applied = state::load(dir.path()).applied;
    let tree = shared(&applied);
    let plan = build_plan(&env, &tree, &loaded, &repo_set()).unwrap();
    assert_eq!(plan.changes(), 0, "{:?}", plan.rows());
    apply::apply(
        &env,
        &HostWrite,
        &plan,
        &Choices::new(),
        NOW.parse().unwrap(),
    )
    .unwrap();
    settings::save(dir.path(), &loaded).unwrap();
    assert_eq!(tree_of(dir.path()), before);
}

#[test]
fn journals_of_go_are_settled() {
    // Cut before the committed journal: everything goes back.
    let cut = home("journal_applying_cut");
    apply::recover(cut.path()).unwrap();
    let mut back = portable(cut.path());
    back.retain(|path, _| !path.starts_with("backups/"));
    assert_eq!(back, bundle("journal_applying_before"));

    // Cut after it: the apply ends.
    let cut = home("journal_committed_cut");
    apply::recover(cut.path()).unwrap();
    assert_homes(&portable(cut.path()), &bundle("home"));
    apply::recover(cut.path()).unwrap();
}
