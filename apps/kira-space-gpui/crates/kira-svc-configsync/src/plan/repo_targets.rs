//! Every shared repos file against every registered repository whose origin gives the file's key,
//! entry by entry.

use std::collections::{BTreeMap, BTreeSet};

use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend::SpaceConfigSyncGateDuplicateOriginBody;
use kira_wire::configsync::Row;

use super::{Env, Namer, names_in, plan_entry_file, read_local, shared_problem};
use crate::modules::{REPOS, syncable_file};
use crate::repos::{RepoSet, RepoTarget, base_name, shared_origin_key};
use crate::rows::{BLOCKED, FilePlan, Plan, RowPlan, UNMATCHED};
use crate::settings::Settings;
use crate::tree::SharedTree;

const ORIGIN_FILE: &str = "origin";

#[derive(Default)]
struct Shared {
    data: Option<Vec<u8>>,
    key: String,
    problem: Option<String>,
    /// Names the earlier file that already holds this origin.
    duplicate: Option<String>,
}

pub(super) fn plan(
    env: &Env<'_>,
    plan: &mut Plan,
    tree: &SharedTree,
    settings: &Settings,
    repo_set: &RepoSet,
) -> Result<(), String> {
    if env.repos.is_none() {
        return Ok(());
    }
    plan.repo_fingerprint.clone_from(&repo_set.fingerprint);
    let names = shared_names(env, tree);
    let (files, claimed) = collect(env, tree, &names);
    let deactivated = settings.deactivated(REPOS);
    let mut taken = BTreeSet::new();
    for (name, shared) in files {
        if let Some(row) = blocked(&name, &shared) {
            plan.files.push(row);
            continue;
        }
        plan.repo_owned.insert(name.clone());
        if shared.data.is_some() {
            plan.repo_origin.insert(name.clone(), shared.key.clone());
            plan.files
                .extend(origin_conflicts(&name, &shared.key, repo_set));
        } else {
            plan.repo_gone.insert(name.clone());
            if claimed.contains_key(&shared.key) || shared.key.is_empty() {
                continue;
            }
        }
        let matched = repo_set.single.get(&shared.key);
        if shared.data.is_some() && matched.is_none() && !repo_set.several.contains_key(&shared.key)
        {
            let row = Row {
                kind: UNMATCHED.to_owned(),
                origin: shared.key.clone(),
                ..Row::default()
            };
            plan.files.push(row_file(&name, row));
        }
        for target in matched.into_iter().flatten() {
            let file = plan_target(env, &name, &shared, target, &deactivated, &mut taken)?;
            plan.files.push(file);
        }
    }
    Ok(())
}

/// The shared repos files of the tree and of the repo base folders.
fn shared_names(env: &Env<'_>, tree: &SharedTree) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = tree
        .files
        .get(REPOS)
        .map(|files| files.keys().cloned().collect())
        .unwrap_or_default();
    names.extend(
        names_in(&env.base_at(REPOS), true)
            .into_iter()
            .filter(|name| syncable_file(REPOS, name)),
    );
    names
}

fn stored_origin(env: &Env<'_>, shared: &str) -> String {
    read_local(&env.base_at(&format!("{REPOS}/{shared}/{ORIGIN_FILE}")))
        .ok()
        .flatten()
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
        .unwrap_or_default()
}

/// Reads each shared file; the second map gives the first file holding an origin key.
fn collect(
    env: &Env<'_>,
    tree: &SharedTree,
    names: &BTreeSet<String>,
) -> (BTreeMap<String, Shared>, BTreeMap<String, String>) {
    let mut claimed = BTreeMap::new();
    let mut files = BTreeMap::new();
    for name in names {
        let data = tree.file(REPOS, name).map(<[u8]>::to_vec);
        let mut shared = Shared::default();
        match &data {
            None => shared.key = stored_origin(env, name),
            Some(data) => {
                shared.problem = shared_problem(env, REPOS, name, data);
                if shared.problem.is_none() {
                    shared.key = shared_origin_key(data);
                    match claimed.get(&shared.key) {
                        Some(first) => shared.duplicate = Some(String::clone(first)),
                        None => {
                            claimed.insert(shared.key.clone(), name.clone());
                        }
                    }
                }
            }
        }
        shared.data = data;
        files.insert(name.clone(), shared);
    }
    (files, claimed)
}

/// A plan that only shows a row about a shared file and keeps its base.
fn row_file(shared: &str, mut row: Row) -> FilePlan {
    row.module = REPOS.to_owned();
    row.file = shared.to_owned();
    row.id = format!("{REPOS}/{shared}");
    if !row.repo.is_empty() {
        let target = if row.target.is_empty() {
            &row.repo
        } else {
            &row.target
        };
        row.id = format!("{}@{target}", row.id);
    }
    FilePlan {
        module: REPOS.to_owned(),
        shared: shared.to_owned(),
        entry: true,
        keep_base: true,
        rows: vec![RowPlan::new(row)],
        ..FilePlan::default()
    }
}

/// The blocked row of a shared file with a problem or a duplicate origin.
fn blocked(name: &str, shared: &Shared) -> Option<FilePlan> {
    let (problem, origin) = match (&shared.problem, &shared.duplicate) {
        (Some(problem), _) => (problem.clone(), String::new()),
        (None, Some(first)) => {
            let message = SpaceConfigSyncGateDuplicateOriginBody { file: first };
            (message.to_string(), shared.key.clone())
        }
        (None, None) => return None,
    };
    let row = Row {
        kind: BLOCKED.to_owned(),
        problem,
        origin,
        ..Row::default()
    };
    Some(row_file(name, row))
}

/// Blocks a live shared file once per repository that holds its origin next to another.
fn origin_conflicts(name: &str, key: &str, repo_set: &RepoSet) -> Vec<FilePlan> {
    repo_set
        .several
        .get(key)
        .into_iter()
        .flatten()
        .map(|target| {
            let row = Row {
                kind: BLOCKED.to_owned(),
                problem: catalog::SPACE_CONFIG_SYNC_GATE_REPO_ORIGINS_BODY
                    .text()
                    .to_owned(),
                origin: key.to_owned(),
                target: target.file.clone(),
                repo: target.repo_id.clone(),
                ..Row::default()
            };
            row_file(name, row)
        })
        .collect()
}

fn plan_target(
    env: &Env<'_>,
    name: &str,
    shared: &Shared,
    target: &RepoTarget,
    deactivated: &BTreeSet<&str>,
    taken: &mut BTreeSet<String>,
) -> Result<FilePlan, String> {
    let mut file = FilePlan {
        module: REPOS.to_owned(),
        shared: name.to_owned(),
        file: target.file.clone(),
        repo_id: target.repo_id.clone(),
        origin: shared.key.clone(),
        base_rel: format!("{REPOS}/{name}/{}", base_name(&target.repo_id)),
        entry: true,
        theirs: shared.data.clone(),
        ..FilePlan::default()
    };
    if !target.file.is_empty()
        && let Some(ours) = read_local(&env.local_path(REPOS, &target.file))?
    {
        file.ours = ours;
        file.ours_ok = true;
    }
    file.ours_hash = kira_config::text_hash(&file.ours);
    if target.local_problem {
        file.keep_base = true;
        let mut row = Namer { env, taken }.row(&mut file, "")?;
        row.block(
            catalog::SPACE_CONFIG_SYNC_GATE_LOCAL_INVALID_BODY
                .text()
                .to_owned(),
        );
        file.rows = vec![row];
        return Ok(file);
    }
    plan_entry_file(env, &mut file, deactivated, taken)?;
    Ok(file)
}
