//! Writing a plan: backup, journal, staged base, roll back and recovery.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use kira_config::text_hash;
use kira_files::{Kind, RenameOptions, Service, WriteOptions};
use kira_messages::messages::catalog::backend as catalog;
use kira_wire::configsync::ApplyResult;

use crate::error::{ErrorKind, SyncError};
use crate::journal::{self, APPLYING, BACKUP_PREFIX, COMMITTED, Journal, JournalEntry};
use crate::merge::Verdict;
use crate::modules::REPOS;
use crate::plan::{BASE_DIR, Env, read_local};
use crate::repos::RepoSet;
use crate::rows::{BLOCKED, CHOICE_SHARED, Choices, FilePlan, FileResult, Plan, result_for};
use crate::settings::{module_dir, sync_dir};
use crate::state;

const BASE_NEXT: &str = "base.next";
const BASE_PREVIOUS: &str = "base.prev";
const KEEP_BACKUPS: usize = 10;
const ORIGIN_FILE: &str = "origin";

/// One write of a config file; a test holds or fails it.
pub trait Write: Send + Sync {
    fn write(&self, path: &Path, data: &[u8]) -> Result<(), String>;
}

pub struct HostWrite;

impl Write for HostWrite {
    fn write(&self, path: &Path, data: &[u8]) -> Result<(), String> {
        put(path, data, &WriteOptions::default())
    }
}

fn host() -> Service {
    Service::host()
}

fn put(path: &Path, data: &[u8], options: &WriteOptions) -> Result<(), String> {
    host()
        .write(path, data, options)
        .map(drop)
        .map_err(|error| error.to_string())
}

fn remove(path: &Path) -> Result<(), String> {
    host().remove(path).map_err(|error| error.to_string())
}

fn remove_all(path: &Path) -> Result<(), String> {
    host().remove_all(path).map_err(|error| error.to_string())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    host()
        .copy(from, &host(), to)
        .map_err(|error| error.to_string())
}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    host()
        .rename(from, to, RenameOptions::default())
        .map_err(|error| error.to_string())
}

/// A dangling link counts.
fn exists(path: &Path) -> bool {
    host().exists(path).unwrap_or(false)
}

/// Whether a journal of an apply that did not end is still there.
pub fn interrupted(home: &Path) -> bool {
    exists(&journal::path(home))
}

fn changed() -> SyncError {
    SyncError::new(ErrorKind::Conflict, catalog::SPACE_CONFIG_SYNC_CHANGED_BODY)
}

/// Refuses a plan whose commit, repositories or local files moved since the review.
pub fn verify(
    env: &Env<'_>,
    plan: &Plan,
    fetched: &str,
    repo_set: &RepoSet,
) -> Result<(), SyncError> {
    if plan.commit != fetched {
        return Err(changed());
    }
    if !plan.repo_fingerprint.is_empty() && plan.repo_fingerprint != repo_set.fingerprint {
        return Err(changed());
    }
    for file in plan.files.iter().filter(|file| !file.file.is_empty()) {
        let now =
            read_local(&env.local_path(&file.module, &file.file)).map_err(SyncError::internal)?;
        if text_hash(&now.unwrap_or_default()) != file.ours_hash {
            return Err(changed());
        }
    }
    Ok(())
}

struct Pending<'a> {
    file: &'a FilePlan,
    result: FileResult,
}

struct Collected<'a> {
    work: Vec<Pending<'a>>,
    /// Files whose merged text failed its check keep their base.
    skip_base: Vec<*const FilePlan>,
    kept: i64,
    blocked: i64,
}

fn collect<'a>(env: &Env<'_>, plan: &'a Plan, choices: &Choices, now: Timestamp) -> Collected<'a> {
    let mut out = Collected {
        work: Vec::new(),
        skip_base: Vec::new(),
        kept: 0,
        blocked: 0,
    };
    for file in &plan.files {
        let result = result_for(env, file, choices, now.as_millisecond());
        if result.blocked.is_some() {
            out.blocked += 1;
            out.skip_base.push(std::ptr::from_ref(file));
            continue;
        }
        for row in &file.rows {
            if row.row.kind == BLOCKED {
                out.blocked += 1;
            } else if row.verdict == Verdict::Conflict
                && choices.get(&row.row.id).is_none_or(|c| c != CHOICE_SHARED)
            {
                out.kept += 1;
            }
        }
        if result.changed {
            out.work.push(Pending { file, result });
        }
    }
    out
}

/// A backup folder that does not exist yet, so two applies in one second never overwrite one; the
/// suffix keeps the prune order.
fn fresh_backup(home: &Path, now: Timestamp) -> PathBuf {
    let base = format!("{BACKUP_PREFIX}{}", now.strftime("%Y%m%dT%H%M%SZ"));
    let backups = home.join("backups");
    let mut folder = backups.join(&base);
    let mut n = 2;
    while exists(&folder) {
        folder = backups.join(format!("{base}-{n}"));
        n += 1;
    }
    folder
}

/// Writes the plan; `choices` gives the side of each conflicted row. The caller has verified it.
pub fn apply(
    env: &Env<'_>,
    write: &dyn Write,
    plan: &Plan,
    choices: &Choices,
    now: Timestamp,
) -> Result<ApplyResult, SyncError> {
    let collected = collect(env, plan, choices, now);
    let mut record = Journal {
        state: APPLYING.to_owned(),
        commit: plan.commit.clone(),
        applied_at: now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
        ..Journal::default()
    };
    for pending in &collected.work {
        record.files.push(JournalEntry {
            module: pending.file.module.clone(),
            file: pending.file.file.clone(),
            existed: pending.file.ours_ok,
        });
        if pending.file.ours_ok && record.backup.is_empty() {
            record.backup = fresh_backup(env.home, now)
                .into_os_string()
                .into_string()
                .map_err(|_| SyncError::internal("configsync: the home path is not UTF-8"))?;
        }
    }
    commit(env, write, plan, &mut record, &collected).map_err(SyncError::internal)?;
    prune_backups(env.home);
    if collected.work.iter().any(|w| w.file.module == REPOS)
        && let Some(repos) = env.repos
    {
        // The board and Git clients see the files without waiting for a watcher.
        repos.reload();
    }
    Ok(ApplyResult {
        applied: i64::try_from(collected.work.len()).unwrap_or(i64::MAX),
        kept: collected.kept,
        blocked: collected.blocked,
        backup: record.backup,
    })
}

/// The journaled write; a failure before the committed journal rolls back.
fn commit(
    env: &Env<'_>,
    write: &dyn Write,
    plan: &Plan,
    record: &mut Journal,
    collected: &Collected<'_>,
) -> Result<(), String> {
    backup(env, record, &collected.work)?;
    if let Err(error) = journal::write(env.home, record) {
        if !record.backup.is_empty() {
            remove_all(Path::new(&record.backup)).ok();
        }
        return Err(error);
    }
    let staged = stage_base(env.home, plan, &collected.skip_base).and_then(|()| {
        collected
            .work
            .iter()
            .try_for_each(|pending| write_one(env, write, pending))
    });
    let staged = staged.and_then(|()| {
        record.state = COMMITTED.to_owned();
        journal::write(env.home, record)
    });
    if let Err(error) = staged {
        if let Err(undo) = roll_back(env.home, record) {
            tracing::error!(scope = "configsync", error = %undo, "rollback failed");
        }
        return Err(error);
    }
    finish(env.home, record)
}

fn write_one(env: &Env<'_>, write: &dyn Write, pending: &Pending<'_>) -> Result<(), String> {
    let path = env.local_path(&pending.file.module, &pending.file.file);
    if pending.result.remove {
        remove(&path)
    } else {
        write.write(&path, &pending.result.data)
    }
}

fn backup(env: &Env<'_>, record: &Journal, work: &[Pending<'_>]) -> Result<(), String> {
    for pending in work.iter().filter(|w| w.file.ours_ok) {
        let file = pending.file;
        let to = Path::new(&record.backup)
            .join(&file.module)
            .join(&file.file);
        copy(&env.local_path(&file.module, &file.file), &to)?;
    }
    Ok(())
}

fn stage_base(home: &Path, plan: &Plan, skip: &[*const FilePlan]) -> Result<(), String> {
    let root = sync_dir(home);
    let next = root.join(BASE_NEXT);
    remove_all(&next)?;
    if exists(&root.join(BASE_DIR)) {
        copy(&root.join(BASE_DIR), &next)?;
    } else {
        host().mkdir_all(&next).map_err(|error| error.to_string())?;
    }
    for file in &plan.files {
        if skip.contains(&std::ptr::from_ref(file)) || file.keep_base || file.base_rel.is_empty() {
            continue;
        }
        let path = next.join(&file.base_rel);
        match &file.new_base {
            Some(bytes) => put(&path, bytes, &WriteOptions::default())?,
            None => remove(&path)?,
        }
    }
    stage_repo_base(plan, &next)
}

/// Bases of targets no plan names go, and the folder of a file deleted upstream goes once empty.
fn stage_repo_base(plan: &Plan, next: &Path) -> Result<(), String> {
    let keep: Vec<&str> = plan
        .files
        .iter()
        .filter(|file| file.module == REPOS && !file.base_rel.is_empty())
        .map(|file| file.base_rel.as_str())
        .collect();
    for name in &plan.repo_owned {
        let folder = next.join(REPOS).join(name);
        let left = prune_repo_base(&folder, name, &keep)?;
        if plan.repo_gone.contains(name) && left == 0 {
            remove_all(&folder)?;
            continue;
        }
        if let Some(key) = plan.repo_origin.get(name).filter(|key| !key.is_empty()) {
            let text = format!("{key}\n");
            put(
                &folder.join(ORIGIN_FILE),
                text.as_bytes(),
                &WriteOptions::default(),
            )?;
        }
    }
    Ok(())
}

fn prune_repo_base(folder: &Path, name: &str, keep: &[&str]) -> Result<usize, String> {
    let entries = match host().read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == Kind::NotFound => return Ok(0),
        Err(error) => return Err(error.to_string()),
    };
    let mut left = 0;
    for entry in entries {
        if entry.info.is_dir() || entry.name == ORIGIN_FILE {
            continue;
        }
        let relative = format!("{REPOS}/{name}/{}", entry.name.to_string_lossy());
        if keep.contains(&relative.as_str()) {
            left += 1;
        } else {
            remove(&folder.join(&entry.name))?;
        }
    }
    Ok(left)
}

/// Swaps the staged base in, records the applied commit and drops the journal; safe to repeat.
fn finish(home: &Path, record: &Journal) -> Result<(), String> {
    let root = sync_dir(home);
    let (next, current, previous) = (
        root.join(BASE_NEXT),
        root.join(BASE_DIR),
        root.join(BASE_PREVIOUS),
    );
    if exists(&next) {
        remove_all(&previous)?;
        if exists(&current) {
            rename(&current, &previous)?;
        }
        rename(&next, &current)?;
        remove_all(&previous).ok();
    }
    finish_state(home, record)
}

fn finish_state(home: &Path, record: &Journal) -> Result<(), String> {
    let mut now = state::load(home);
    now.applied.clone_from(&record.commit);
    now.applied_at.clone_from(&record.applied_at);
    state::save(home, &now)?;
    remove(&journal::path(home))
}

/// The file's mode, else the backup's, else the usual one.
fn mode_of(path: &Path, fallback: &Path) -> u32 {
    [path, fallback]
        .into_iter()
        .find_map(|p| host().stat(p).ok())
        .map_or(0o644, |info| info.mode & 0o777)
}

fn restore(home: &Path, record: &Journal, entry: &JournalEntry) -> Result<(), String> {
    let path = module_dir(home, &entry.module).join(&entry.file);
    if !entry.existed {
        return remove(&path);
    }
    let saved = Path::new(&record.backup)
        .join(&entry.module)
        .join(&entry.file);
    let (data, _) = host().read(&saved, 0).map_err(|error| error.to_string())?;
    let options = WriteOptions {
        mode: Some(mode_of(&path, &saved)),
        ..WriteOptions::default()
    };
    put(&path, &data, &options)
}

/// Every file is tried; the journal stays when one fails.
fn roll_back(home: &Path, record: &Journal) -> Result<(), String> {
    let mut first = Ok(());
    for entry in &record.files {
        let restored = restore(home, record, entry);
        first = first.and(restored);
    }
    first?;
    remove_all(&sync_dir(home).join(BASE_NEXT))?;
    remove(&journal::path(home))
}

/// Settles an apply a crash cut short: an applying journal rolls back, a committed one finishes.
/// Safe to repeat. A journal that cannot be read or trusted stays, and the error says why.
pub fn recover(home: &Path) -> Result<(), String> {
    let Some(record) = journal::read(home)? else {
        return Ok(());
    };
    if record.state == APPLYING {
        return roll_back(home, &record);
    }
    let root = sync_dir(home);
    let (next, current) = (root.join(BASE_NEXT), root.join(BASE_DIR));
    if exists(&next) {
        remove_all(&current)?;
        rename(&next, &current)?;
    }
    finish_state(home, &record)
}

fn prune_backups(home: &Path) {
    let folder = home.join("backups");
    let Ok(entries) = host().read_dir(&folder) else {
        return;
    };
    let mut names: Vec<String> = entries
        .into_iter()
        .filter(|entry| entry.info.is_dir())
        .filter_map(|entry| entry.name.into_string().ok())
        .filter(|name| name.starts_with(BACKUP_PREFIX))
        .collect();
    names.sort();
    let extra = names.len().saturating_sub(KEEP_BACKUPS);
    for name in &names[..extra] {
        if let Err(error) = remove_all(&folder.join(name)) {
            tracing::warn!(scope = "configsync", %error, "prune backup");
        }
    }
}
