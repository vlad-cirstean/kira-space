//! What a sync would change, over the shared tree, the local files and the base.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use kira_config::{MAX_FILE_BYTES, text_hash};
use kira_files::{Kind, Service};
use kira_messages::messages::catalog::backend as catalog;
use kira_wire::configsync::Row;
use regex::Regex;
use serde_json::Value;

use crate::entries::{
    EntrySet, agent_settings_entries, decode_base, encode_base, plan_entries, prompt_entries,
};
use crate::merge::{Verdict, decide, effective};
use crate::modules::{
    AGENT_SETTINGS, MODE_LOCAL, REPOS, SYNC_MODULES, is_entry_file, runs_commands, syncable_file,
};
use crate::repos::{RepoFiles, RepoSet, repo_entries};
use crate::rows::{
    ADD, BLOCKED, CONFLICT, DELETE, FilePlan, MODIFY, Plan, RowPlan, UNCHANGED, first_line,
    invalid, merged,
};
use crate::settings::{Settings, module_dir, sync_dir};
use crate::tree::SharedTree;
use crate::{gate, value};

mod repo_targets;

pub const BASE_DIR: &str = "base";
const ENTRIES_SUFFIX: &str = ".entries.json";

static SECRET_REF: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\$\{secret:([A-Za-z0-9._-]+)\}").ok());

/// What only the modules themselves can tell.
pub trait Checks: Send + Sync {
    /// A module's own check of a file's text; the message holds no value.
    fn validate(&self, module: &str, file: &str, text: &[u8]) -> Option<String>;
    /// Those of `names` that no saved secret of the module answers.
    fn unset_secrets(&self, module: &str, names: &[String]) -> Vec<String>;
}

/// What a plan and its apply read besides the shared tree.
pub struct Env<'a> {
    pub home: &'a Path,
    pub checks: &'a dyn Checks,
    /// `None` leaves module `repos` inert.
    pub repos: Option<&'a dyn RepoFiles>,
}

impl Env<'_> {
    pub(crate) fn local_path(&self, module: &str, file: &str) -> PathBuf {
        module_dir(self.home, module).join(file)
    }

    fn base_at(&self, relative: &str) -> PathBuf {
        sync_dir(self.home).join(BASE_DIR).join(relative)
    }
}

/// A file's bytes, `None` when it does not exist.
pub(crate) fn read_local(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match Service::host().read(path, MAX_FILE_BYTES as u64) {
        Ok((bytes, _)) => Ok(Some(bytes)),
        Err(error) if error.kind() == Kind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// The names under a folder, folders or files as asked.
fn names_in(path: &Path, folders: bool) -> Vec<String> {
    Service::host()
        .read_dir(path)
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.info.is_dir() == folders)
        .filter_map(|entry| entry.name.into_string().ok())
        .collect()
}

pub fn build_plan(
    env: &Env<'_>,
    tree: &SharedTree,
    settings: &Settings,
    repo_set: &RepoSet,
) -> Result<Plan, String> {
    let mut plan = Plan {
        commit: tree.commit.clone(),
        ..Plan::default()
    };
    for module in SYNC_MODULES {
        if !tree.modules.iter().any(|m| m == module) || settings.mode(module) == MODE_LOCAL {
            continue;
        }
        if module == REPOS {
            repo_targets::plan(env, &mut plan, tree, settings, repo_set)?;
            continue;
        }
        let mut names: BTreeSet<String> = tree
            .files
            .get(module)
            .map(|files| files.keys().cloned().collect())
            .unwrap_or_default();
        names.extend(
            names_in(&env.base_at(module), false)
                .into_iter()
                .map(|name| match name.strip_suffix(ENTRIES_SUFFIX) {
                    Some(stem) => stem.to_owned(),
                    None => name,
                })
                .filter(|name| syncable_file(module, name)),
        );
        for file in names {
            let shared = tree.file(module, &file).map(<[u8]>::to_vec);
            plan.files
                .push(plan_file(env, module, &file, settings, shared)?);
        }
    }
    Ok(plan)
}

fn plan_file(
    env: &Env<'_>,
    module: &str,
    file: &str,
    settings: &Settings,
    shared: Option<Vec<u8>>,
) -> Result<FilePlan, String> {
    let deactivated = settings.deactivated(module);
    let entry = is_entry_file(module, file, settings.mode(module));
    let base_name = if entry {
        format!("{file}{ENTRIES_SUFFIX}")
    } else {
        file.to_owned()
    };
    let ours = read_local(&env.local_path(module, file))?;
    let mut plan = FilePlan {
        module: module.to_owned(),
        file: file.to_owned(),
        shared: file.to_owned(),
        base_rel: format!("{module}/{base_name}"),
        entry,
        ours_ok: ours.is_some(),
        ours: ours.unwrap_or_default(),
        theirs: shared,
        ..FilePlan::default()
    };
    plan.ours_hash = text_hash(&plan.ours);
    if entry {
        plan_entry_file(env, &mut plan, &deactivated, &mut BTreeSet::new())?;
    } else {
        plan_file_unit(env, &mut plan, deactivated.contains(file))?;
    }
    Ok(plan)
}

fn plan_file_unit(env: &Env<'_>, file: &mut FilePlan, deactivated: bool) -> Result<(), String> {
    let base = read_local(&env.base_at(&file.base_rel))?;
    let shared = file.theirs.clone();
    let theirs = effective(shared.as_deref(), deactivated);
    let ours = file.ours_ok.then_some(file.ours.as_slice());
    let verdict = decide(ours, base.as_deref(), theirs);
    let theirs_ok = theirs.is_some();
    let mut row = RowPlan::new(Row {
        id: format!("{}/{}", file.module, file.file),
        module: file.module.clone(),
        file: file.file.clone(),
        kind: UNCHANGED.to_owned(),
        deactivated: deactivated && shared.is_some(),
        runs_commands: runs_commands(&file.module),
        ..Row::default()
    });
    row.verdict = verdict;
    row.theirs_ok = theirs_ok;
    file.new_base = theirs.map(<[u8]>::to_vec);
    if file.module == "agent"
        && file.file == AGENT_SETTINGS
        && let Some(shared) = &shared
    {
        row.row.runs_commands = settings_run_commands(shared);
    }
    if verdict == Verdict::None {
        if shared.is_some() || base.is_some() {
            file.rows = vec![row];
        }
        return Ok(());
    }
    if let Some(data) = theirs {
        if let Some(problem) = shared_problem(env, &file.module, &file.file, data) {
            row.block(problem);
            file.new_base = base;
            file.rows = vec![row];
            return Ok(());
        }
        row.row.unset_secrets = unset_secrets(env, &file.module, &String::from_utf8_lossy(data));
    }
    row.row.kind = if verdict == Verdict::Conflict {
        CONFLICT
    } else if !file.ours_ok {
        ADD
    } else if !theirs_ok {
        DELETE
    } else {
        MODIFY
    }
    .to_owned();
    file.rows = vec![row];
    Ok(())
}

/// The gate every shared file passes before it can be applied. The first problem wins.
pub(crate) fn shared_problem(
    env: &Env<'_>,
    module: &str,
    file: &str,
    data: &[u8],
) -> Option<String> {
    let markdown = file.ends_with(".md");
    if !markdown && let Err(error) = value::probe(data) {
        return Some(invalid(&error));
    }
    // Environments left the api folder in v0.3.33; a shared one there never applies.
    if module == "api" && file.ends_with(".environment.yaml") {
        return Some(
            catalog::SPACE_CONFIG_SYNC_GATE_ENVIRONMENT_MOVED_BODY
                .text()
                .to_owned(),
        );
    }
    if module == REPOS
        && let Some(problem) = env.repos.and_then(|repos| repos.check_shared(data))
    {
        return Some(invalid(&problem));
    }
    if let Some(problem) = env.checks.validate(module, file, data) {
        return Some(invalid(&problem));
    }
    let text = String::from_utf8_lossy(data);
    gate::credential_problem(&text, markdown).or_else(|| {
        (module == REPOS)
            .then(|| gate::script_credential_problem(&text))
            .flatten()
    })
}

fn unset_secrets(env: &Env<'_>, module: &str, text: &str) -> Vec<String> {
    let Some(pattern) = SECRET_REF.as_ref() else {
        return Vec::new();
    };
    let names: BTreeSet<String> = pattern
        .captures_iter(text)
        .filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    env.checks
        .unset_secrets(module, &names.into_iter().collect::<Vec<_>>())
}

fn settings_run_commands(data: &[u8]) -> bool {
    agent_settings_entries(data).is_ok_and(|set| {
        set.raw
            .iter()
            .any(|(id, value)| entry_runs_commands("agent", id, Some(value)))
    })
}

fn entry_runs_commands(module: &str, id: &str, value: Option<&Value>) -> bool {
    match module {
        REPOS => id == "worktree/prepare" || id.starts_with("environments/"),
        "agent" => {
            id.starts_with("hooks/")
                || id.starts_with("mcp_servers/")
                    && value.is_some_and(|v| v.get("command").is_some())
        }
        _ => false,
    }
}

/// The names new repo files of one plan hold, and the row identity they complete.
struct Namer<'a, 'e> {
    env: &'a Env<'e>,
    taken: &'a mut BTreeSet<String>,
}

impl Namer<'_, '_> {
    /// Names the local file of a repository without one, on first use.
    fn target(&mut self, file: &mut FilePlan) -> Result<(), String> {
        if !file.file.is_empty() || file.repo_id.is_empty() {
            return Ok(());
        }
        let Some(repos) = self.env.repos else {
            return Ok(());
        };
        let (name, seed) = repos.new_file(&file.repo_id, self.taken)?;
        self.taken.insert(name.clone());
        file.file = name;
        file.seed = seed;
        Ok(())
    }

    /// A row of `file`; `entry` is empty for a file row.
    fn row(&mut self, file: &mut FilePlan, entry: &str) -> Result<RowPlan, String> {
        let mut row = Row {
            module: file.module.clone(),
            file: file.shared.clone(),
            entry: entry.to_owned(),
            id: format!("{}/{}", file.module, file.shared),
            kind: UNCHANGED.to_owned(),
            ..Row::default()
        };
        if !entry.is_empty() {
            row.id = format!("{}#{entry}", row.id);
        }
        if !file.repo_id.is_empty() {
            self.target(file)?;
            row.target = file.file.clone();
            row.repo = file.repo_id.clone();
            row.origin = file.origin.clone();
            let target = if row.target.is_empty() {
                &row.repo
            } else {
                &row.target
            };
            row.id = format!("{}@{target}", row.id);
        }
        Ok(RowPlan::new(row))
    }
}

/// Replaces entries that hold a literal credential with their base value, and gives the problem of
/// each by id.
fn gate_entries(
    theirs: &EntrySet,
    base: &BTreeMap<String, String>,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let (mut adjusted, mut blocked) = (BTreeMap::new(), BTreeMap::new());
    for (id, canon) in &theirs.canon {
        let value = theirs.raw.get(id);
        if let Some(problem) = value.and_then(|v| gate::entry_credential_problem(id, v)) {
            blocked.insert(id.clone(), problem);
            if let Some(before) = base.get(id) {
                adjusted.insert(id.clone(), before.clone());
            }
            continue;
        }
        adjusted.insert(id.clone(), canon.clone());
    }
    (adjusted, blocked)
}

fn plan_entry_file(
    env: &Env<'_>,
    file: &mut FilePlan,
    deactivated: &BTreeSet<&str>,
    taken: &mut BTreeSet<String>,
) -> Result<(), String> {
    let parse = match file.module.as_str() {
        "prompts" => prompt_entries,
        REPOS => repo_entries,
        _ => agent_settings_entries,
    };
    let mut namer = Namer { env, taken };
    let local = catalog::SPACE_CONFIG_SYNC_GATE_LOCAL_INVALID_BODY;
    let sets = parse(&file.ours)
        .map_err(|_| local.text().to_owned())
        .and_then(|ours| {
            let shared = file.theirs.as_deref().unwrap_or_default();
            let theirs = parse(shared).map_err(|error| invalid(&error))?;
            Ok((ours, theirs))
        });
    let (ours_set, theirs_set) = match sets {
        Ok(sets) => sets,
        Err(problem) => {
            // A unit that cannot be planned keeps its stored base.
            file.keep_base = true;
            let mut row = namer.row(file, "")?;
            row.block(problem);
            file.rows = vec![row];
            return Ok(());
        }
    };
    let base_data = read_local(&env.base_at(&file.base_rel))?;
    let base = decode_base(base_data.as_deref().unwrap_or_default())?;
    let (adjusted, blocked) = gate_entries(&theirs_set, &base);
    let off: BTreeSet<String> = theirs_set
        .canon
        .keys()
        .chain(base.keys())
        .filter(|id| deactivated.contains(format!("{}#{id}", file.shared).as_str()))
        .cloned()
        .collect();
    file.ours_set = ours_set.clone();
    file.theirs_set = theirs_set;

    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    let mut make = |namer: &mut Namer<'_, '_>, file: &mut FilePlan, id: &str| {
        let mut row = namer.row(file, id)?;
        row.row.deactivated = off.contains(id);
        row.row.runs_commands = entry_runs_commands(&file.module, id, file.theirs_set.raw.get(id));
        row.theirs_ok = adjusted.contains_key(id) && !off.contains(id);
        seen.insert(id.to_owned());
        Ok::<_, String>(row)
    };
    for decision in plan_entries(&ours_set.canon, &base, &adjusted, &off) {
        let mut row = make(&mut namer, file, decision.id)?;
        row.verdict = decision.verdict;
        row.row.kind = if decision.verdict == Verdict::Conflict {
            CONFLICT
        } else if decision.ours.is_none() {
            ADD
        } else if decision.theirs.is_none() {
            DELETE
        } else {
            MODIFY
        }
        .to_owned();
        if let Some(theirs) = decision.theirs {
            row.row.unset_secrets = unset_secrets(env, &file.module, theirs);
        }
        rows.push(row);
    }
    for (id, problem) in &blocked {
        let mut row = make(&mut namer, file, id)?;
        row.row.kind = BLOCKED.to_owned();
        row.row.problem.clone_from(problem);
        rows.push(row);
    }
    let unseen: Vec<&String> = off
        .iter()
        .filter(|id| file.theirs_set.canon.contains_key(*id))
        .collect();
    let unseen: Vec<&String> = unseen
        .into_iter()
        .filter(|id| !rows.iter().any(|r| &r.row.entry == *id))
        .collect();
    for id in unseen {
        rows.push(make(&mut namer, file, id)?);
    }
    rows.sort_by(|a, b| a.row.id.cmp(&b.row.id));
    file.rows = rows;

    // The merge base after a pull: shared entries as they stand, deactivated out, blocked as
    // before.
    let next: BTreeMap<String, String> = adjusted
        .into_iter()
        .filter(|(id, _)| !off.contains(id))
        .collect();
    // A repos base for a target with no shared entry left is dropped.
    let keeps = !next.is_empty() || file.module != REPOS && !base.is_empty();
    file.new_base = if keeps {
        Some(encode_base(&next)?.into_bytes())
    } else {
        None
    };
    if file.rows.is_empty() {
        return Ok(());
    }
    // Any instant will do: only whether the merge holds is asked.
    if let Err(error) = merged(env, file, &Default::default(), 0) {
        let problem = invalid(first_line(&error));
        for row in &mut file.rows {
            if row.verdict == Verdict::Take {
                row.block(problem.clone());
            }
        }
        file.new_base = base_data;
    }
    Ok(())
}
