//! Repo settings as entries, matched to local repositories by origin.

use std::collections::{BTreeMap, BTreeSet};

use kira_base::digest::sha256_hex;
use kira_config::{Doc, Kind, edit_yaml};
use kira_git_porcelain::remote;
use serde_json::Value;

use crate::entries::{EntrySet, mapping, utf8};
use crate::value::{Ordered, Val, plain_dates};

const PREPARE: [&str; 2] = ["prepare_script", "prepare_run"];
const BASE_NAME_DIGITS: usize = 16;

/// A registered code repository a shared repos file can apply to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoTarget {
    pub repo_id: String,
    /// The repository's local settings file; empty when it has none.
    pub file: String,
    /// The local file does not load, so nothing merges into it.
    pub local_problem: bool,
}

/// The repo settings' side of module `repos`.
pub trait RepoFiles: Send + Sync {
    fn targets(&self) -> Vec<RepoTarget>;
    /// The first problem of a shared repos file.
    fn check_shared(&self, data: &[u8]) -> Option<String>;
    /// The first problem of a merged local repo file.
    fn check_local(&self, file: &str, data: &[u8]) -> Option<String>;
    /// Names the file of a repository without one and gives its starting text; `taken` lists names
    /// earlier new files of the plan hold.
    fn new_file(
        &self,
        repo_id: &str,
        taken: &BTreeSet<String>,
    ) -> Result<(String, Vec<u8>), String>;
    /// The shared file of `repo_id` under `origin`.
    fn shared_text(&self, repo_id: &str, origin: &str) -> Result<Vec<u8>, String>;
    fn reload(&self);
}

/// The sync entries of a repos file: the prepare keys as one exclusive unit, timeout, integration
/// branches, services, environments, review base candidates.
pub fn repo_entries(text: &[u8]) -> Result<EntrySet, String> {
    let mut set = EntrySet::default();
    let Some(top) = mapping(text)? else {
        return Ok(set);
    };
    if let Some(worktree) = top.get("worktree").and_then(Val::as_map) {
        let prepare: BTreeMap<String, Val> = PREPARE
            .iter()
            .filter_map(|key| Some(((*key).to_owned(), worktree.get(*key)?.clone())))
            .collect();
        if !prepare.is_empty() {
            set.put("worktree/prepare".to_owned(), &Val::Map(prepare))?;
        }
        if let Some(timeout) = worktree.get("prepare_timeout") {
            set.put("worktree/prepare_timeout".to_owned(), timeout)?;
        }
    }
    for key in ["integration_branches", "services"] {
        if let Some(value) = top.get(key) {
            set.put(key.to_owned(), value)?;
        }
    }
    let candidates = top
        .get("review")
        .and_then(Val::as_map)
        .and_then(|review| review.get("base_candidates"));
    if let Some(candidates) = candidates {
        set.put("review/base_candidates".to_owned(), candidates)?;
    }
    if let Some(Val::Seq(environments)) = top.get("environments") {
        for environment in environments {
            let Some(name) = environment_name(environment) else {
                continue;
            };
            set.put(format!("environments/{name}"), environment)?;
            set.order.push(name.to_owned());
        }
    }
    Ok(set)
}

fn environment_name(environment: &Val) -> Option<&str> {
    let name = environment.as_map()?.get("name")?.as_str()?;
    (!name.is_empty()).then_some(name)
}

/// The local environment list with the taken names replaced or dropped and new shared names
/// appended in shared order.
fn merge_environments(src: &[u8], theirs: &EntrySet, take: &BTreeSet<&str>) -> Vec<Value> {
    let local = match mapping(src) {
        Ok(Some(mut top)) => match top.remove("environments") {
            Some(Val::Seq(items)) => items,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let shared = |name: &str| theirs.raw.get(&format!("environments/{name}"));
    let mut out = Vec::new();
    let mut have = BTreeSet::new();
    for environment in &local {
        let name = environment_name(environment).unwrap_or_default();
        have.insert(name);
        if !take.contains(name) {
            out.push(environment.source());
        } else if let Some(value) = shared(name) {
            out.push(value.clone());
        }
    }
    for name in &theirs.order {
        if take.contains(name.as_str()) && !have.contains(name.as_str()) {
            out.extend(shared(name).cloned());
        }
    }
    out
}

/// The repo file with the taken ids set to their shared value or removed; other local keys,
/// comments and order stay.
pub fn apply_repo_entries(
    src: &[u8],
    theirs: &EntrySet,
    take: &[String],
) -> Result<Vec<u8>, String> {
    let path = |parts: &[&str]| -> Vec<String> { parts.iter().map(|&p| p.to_owned()).collect() };
    let mut sets: Vec<(Vec<String>, Option<Value>)> = Vec::new();
    let mut environments = BTreeSet::new();
    for id in take {
        let value = theirs.raw.get(id);
        match id.as_str() {
            "worktree/prepare" => {
                let prepare = value.and_then(Value::as_object);
                for key in PREPARE {
                    let value = prepare.and_then(|map| map.get(key)).cloned();
                    sets.push((path(&["worktree", key]), value));
                }
            }
            "worktree/prepare_timeout" => {
                sets.push((path(&["worktree", "prepare_timeout"]), value.cloned()));
            }
            "integration_branches" | "services" => sets.push((path(&[id]), value.cloned())),
            "review/base_candidates" => {
                sets.push((path(&["review", "base_candidates"]), value.cloned()));
            }
            other => {
                if let Some(name) = other.strip_prefix("environments/") {
                    environments.insert(name);
                }
            }
        }
    }
    if !environments.is_empty() {
        let list = merge_environments(src, theirs, &environments);
        let value = (!list.is_empty()).then_some(Value::Array(list));
        sets.push((path(&["environments"]), value));
    }
    // Starts an empty file and refuses one that is no mapping.
    let start = edit_yaml(utf8(src)?, &[]).map_err(|error| error.to_string())?;
    let mut doc = Doc::parse(&start).map_err(|error| error.to_string())?;
    for (path, value) in sets {
        let edited = match &value {
            Some(value) => doc.set_in_order(
                &path,
                &Ordered {
                    value,
                    name_first: true,
                },
            ),
            None => doc.unset(&path),
        };
        edited.map_err(|error| error.to_string())?;
    }
    Ok(plain_dates(&doc.into_text()).into_bytes())
}

/// What a repository's origin remote says: its distinct normalized keys, and whether it is one
/// usable origin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origins {
    pub keys: Vec<String>,
    pub single: bool,
}

/// Reads the output of `git remote get-url --all origin`.
pub fn classify_origins(output: &str) -> Origins {
    let mut keys = BTreeSet::new();
    let (mut lines, mut bad) = (0, false);
    for line in output.split('\n').filter(|line| !line.trim().is_empty()) {
        lines += 1;
        match remote::key(line) {
            Some(key) => {
                keys.insert(key);
            }
            None => bad = true,
        }
    }
    let single = lines > 0 && !bad && keys.len() == 1;
    Origins {
        keys: keys.into_iter().collect(),
        single,
    }
}

/// The repositories a plan is built for, by origin key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoSet {
    pub single: BTreeMap<String, Vec<RepoTarget>>,
    pub several: BTreeMap<String, Vec<RepoTarget>>,
    /// Identifies each repository, its file and origin.
    pub fingerprint: String,
}

fn flag(set: bool) -> char {
    if set { '1' } else { '0' }
}

impl RepoSet {
    /// `origins` is asked once per target, by repository id.
    pub fn new(mut targets: Vec<RepoTarget>, origins: &dyn Fn(&str) -> Origins) -> Self {
        targets.sort_by(|a, b| a.repo_id.cmp(&b.repo_id));
        let mut set = Self::default();
        let mut parts = Vec::new();
        for target in targets {
            let found = origins(&target.repo_id);
            parts.push(format!(
                "{}\0{}\0{}\0{}{}",
                target.repo_id,
                target.file,
                found.keys.join(","),
                flag(found.single),
                flag(target.local_problem)
            ));
            let map = if found.single {
                &mut set.single
            } else {
                &mut set.several
            };
            for key in found.keys {
                map.entry(key).or_default().push(target.clone());
            }
        }
        parts.sort();
        set.fingerprint = sha256_hex(parts.join("\n").as_bytes());
        set
    }
}

/// The merge base file of a target repository under a shared file's base folder; hashing the path
/// survives a file rename.
pub fn base_name(repo_id: &str) -> String {
    let mut digest = sha256_hex(repo_id.as_bytes());
    digest.truncate(BASE_NAME_DIGITS);
    format!("{digest}.entries.json")
}

/// The normalized origin of a shared repos file that passed the gate; empty when it names none.
pub fn shared_origin_key(data: &[u8]) -> String {
    let origin = || {
        let doc = Doc::parse(std::str::from_utf8(data).ok()?).ok()?;
        let (_, value) = doc.root()?.entries().find(|(k, _)| k.value() == "origin")?;
        let scalar = value.kind() == Kind::Scalar && value.tag() != "!!null";
        remote::key(scalar.then_some(value.value())?)
    };
    origin().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARED: &str = "origin: https://example.com/acme/app.git
worktree:
  prepare_script: bun install
  prepare_timeout: 15m
integration_branches: [develop]
services:
  - script: Dev DB
environments:
  - name: staging
    deployed_sha_script: curl -fsS https://staging.example.com/version
  - name: prod
    deployed_sha_run:
      script: deployed
review:
  base_candidates: [main, develop]
";

    const ALL: [&str; 7] = [
        "worktree/prepare",
        "worktree/prepare_timeout",
        "integration_branches",
        "services",
        "environments/staging",
        "environments/prod",
        "review/base_candidates",
    ];

    fn owned(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.to_owned()).collect()
    }

    fn applied(src: &str, theirs: &EntrySet, take: &[&str]) -> String {
        let out = apply_repo_entries(src.as_bytes(), theirs, &owned(take)).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn local_keys_are_no_entries() {
        let local = "path: /work/app\nnickname: App\ngraph:\n  page_size: 50\nworktree:\n  \
                     base_path: /work/trees\n  prepare_run:\n    script: prep\n";
        let set = repo_entries(local.as_bytes()).unwrap();
        assert_eq!(set.canon.keys().collect::<Vec<_>>(), ["worktree/prepare"]);
        let shared = repo_entries(SHARED.as_bytes()).unwrap();
        assert_eq!(shared.order, ["staging", "prod"]);
        assert!(ALL.iter().all(|id| shared.canon.contains_key(*id)));
    }

    #[test]
    fn apply_keeps_what_is_local() {
        let local = "# my notes
path: /work/app
nickname: App
worktree:
  base_path: /work/trees
  prepare_run:
    script: prep
environments:
  - name: dev
    deployed_sha_script: echo dev
  - name: staging
    deployed_sha_script: echo old
graph:
  page_size: 50 # keep
";
        let theirs = repo_entries(SHARED.as_bytes()).unwrap();
        let text = applied(local, &theirs, &ALL);
        for want in [
            "# my notes",
            "path: /work/app",
            "nickname: App",
            "base_path: /work/trees",
            "page_size: 50 # keep",
            "prepare_script: bun install",
            "prepare_timeout: 15m",
            "script: Dev DB",
            "- name: dev\n",
            "- name: staging\n",
            "curl -fsS",
        ] {
            assert!(text.contains(want), "result lost {want:?}:\n{text}");
        }
        assert!(
            !text.contains("prepare_run") && !text.contains("echo old"),
            "{text}"
        );
        let at = |name: &str| text.find(name).unwrap();
        assert!(at("name: dev") < at("name: staging") && at("name: staging") < at("name: prod"));

        let gone = repo_entries(b"origin: https://example.com/acme/app\n").unwrap();
        let text = applied(local, &gone, &["worktree/prepare", "environments/staging"]);
        assert!(
            !text.contains("prepare_run") && !text.contains("staging"),
            "{text}"
        );
        assert!(text.contains("base_path: /work/trees") && text.contains("name: dev"));

        let fresh = applied("path: /work/new\n", &theirs, &ALL);
        assert!(fresh.starts_with("path: /work/new"), "{fresh}");
    }

    #[test]
    fn origin_classes() {
        let cases: &[(&str, &[&str], bool)] = &[
            ("", &[], false),
            (
                "git@Example.com:acme/app.git\n",
                &["example.com/acme/app"],
                true,
            ),
            (
                "git@example.com:acme/app.git\nhttps://example.com/acme/app\n",
                &["example.com/acme/app"],
                true,
            ),
            (
                "git@example.com:acme/app.git\nhttps://other.example/acme/app\n",
                &["example.com/acme/app", "other.example/acme/app"],
                false,
            ),
            ("/srv/git/app.git\n", &[], false),
            (
                "https://example.com/acme/app\n/srv/git/app.git\n",
                &["example.com/acme/app"],
                false,
            ),
        ];
        for (output, keys, single) in cases {
            let got = classify_origins(output);
            assert_eq!((got.keys, got.single), (owned(keys), *single), "{output:?}");
        }
    }
}
