//! Backups and atomic writes beside a provider's files, the list of those backups and a restore.

use std::path::{Path, PathBuf};

use kira_base::time::{parse_iso, stamp};
use kira_files::{FileKind, Kind, Perm, Service, WriteOptions};
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_RESTORE_CLAUDE_JSON_BODY, CORE_AGENT_PORT_RESTORE_UNKNOWN_BODY,
};
use kira_messages::text::backend::CoreAgentPortRestoreSameBody;
use kira_wire::agentport::{Backup, BackupsArgs, PortResult, RestoreArgs};
use regex::Regex;
use tokio_util::sync::CancellationToken;

use crate::error::PortError;
use crate::port::Port;
use crate::read::{MAX_CONTEXT, MAX_SETTINGS, read_if_exists};
use crate::targets::{ROLE_CONTEXT, ROLE_MCP, Target};

/// The `-N` suffixes tried for one second.
const MAX_BACKUP_NAMES: u32 = 1000;

/// The mode of a new settings file.
pub(crate) const SETTINGS_MODE: u32 = 0o600;
/// The mode of a new context file.
pub(crate) const CONTEXT_MODE: u32 = 0o644;

/// The file a write goes to: a link, such as a dotfile manager's, is followed and stays.
pub(crate) fn resolve_target(path: &Path) -> Result<PathBuf, PortError> {
    match Service::host().resolve(path) {
        Ok(real) => Ok(real),
        Err(error) if error.kind() == Kind::NotFound => Ok(path.to_owned()),
        Err(error) => Err(PortError::failed(error)),
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

impl Port {
    /// Copies `data`, the file at `path` with `mode`, beside it under a stamped name.
    pub(crate) fn backup(&self, path: &Path, data: &[u8], mode: u32) -> Result<PathBuf, PortError> {
        let mut stem = path.as_os_str().to_owned();
        stem.push(".kira-backup-");
        stem.push(stamp(self.options.clock.now().timestamp()));
        let options = WriteOptions {
            mode: Some(mode | 0o600),
            perm: Perm::Static,
            exclusive: true,
            ..WriteOptions::default()
        };
        let failed = |why: &str| {
            let file = file_name(path);
            PortError::Failed(format!("agentport: back up {file}: {why}"))
        };
        for at in 0..MAX_BACKUP_NAMES {
            let mut name = stem.clone();
            if at > 0 {
                name.push(format!("-{at}"));
            }
            let name = PathBuf::from(name);
            match Service::host().write(&name, data, &options) {
                Ok(_) => return Ok(name),
                Err(error) if error.kind() == Kind::Exists => {}
                Err(error) => return Err(failed(&error.to_string())),
            }
        }
        Err(failed("too many backups in one second"))
    }
}

/// Writes `data` atomically, new folders private; an existing file keeps its mode.
pub(crate) fn write_file(path: &Path, data: &[u8], new_mode: u32) -> Result<(), PortError> {
    let (mode, perm) = match Service::host().stat(path) {
        Ok(info) => (info.mode, Perm::Static),
        Err(_) => (new_mode, Perm::Default),
    };
    let failed = |error| {
        let file = file_name(path);
        PortError::Failed(format!("agentport: write {file}: {error}"))
    };
    if let Some(parent) = path.parent() {
        Service::host_private().mkdir_all(parent).map_err(failed)?;
    }
    let options = WriteOptions {
        mode: Some(mode),
        perm,
        ..WriteOptions::default()
    };
    Service::host()
        .write(path, data, &options)
        .map_err(failed)?;
    Ok(())
}

/// One backup with its `-N`, for the order within a second.
struct Entry {
    backup: Backup,
    number: u32,
}

/// The names of one file's backups: the stamp, then the optional `-N`.
fn backup_names(file: &str) -> Result<Regex, PortError> {
    let file = regex::escape(file);
    let pattern = format!(r"^{file}\.kira-backup-([0-9]{{8}}T[0-9]{{6}}Z)(?:-([0-9]+))?$");
    Regex::new(&pattern).map_err(PortError::failed)
}

/// `20060102T150405Z` as RFC 3339; `None` for no such instant.
fn taken(stamp: &str) -> Option<String> {
    let part = |range| stamp.get(range);
    let text = format!(
        "{}-{}-{}T{}:{}:{}Z",
        part(0..4)?,
        part(4..6)?,
        part(6..8)?,
        part(9..11)?,
        part(11..13)?,
        part(13..15)?,
    );
    parse_iso(&text).is_ok().then_some(text)
}

impl Port {
    fn list_target(&self, target: &Target) -> Result<Vec<Entry>, PortError> {
        let real = resolve_target(&target.path)?;
        let Some(parent) = real.parent() else {
            return Ok(Vec::new());
        };
        let names = match Service::host().read_dir(parent) {
            Ok(names) => names,
            Err(error) if error.kind() == Kind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(PortError::failed(error)),
        };
        let pattern = backup_names(&file_name(&real))?;
        let restorable = target.role != ROLE_MCP;
        let mut out = Vec::new();
        for entry in names {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            let Some(found) = pattern.captures(name) else {
                continue;
            };
            if entry.info.kind != FileKind::File {
                continue;
            }
            let Some(taken) = taken(&found[1]) else {
                continue;
            };
            let Ok(number) = found.get(2).map_or(Ok(0), |n| n.as_str().parse()) else {
                continue;
            };
            let reason = if restorable {
                String::new()
            } else {
                CORE_AGENT_PORT_RESTORE_CLAUDE_JSON_BODY.text().to_owned()
            };
            let backup = Backup {
                role: target.role.to_owned(),
                target: self.display(&target.path),
                file: name.to_owned(),
                taken,
                size: i64::try_from(entry.info.size).unwrap_or(i64::MAX),
                restorable,
                reason,
            };
            out.push(Entry { backup, number });
        }
        out.sort_by(|a, b| (&b.backup.taken, b.number).cmp(&(&a.backup.taken, a.number)));
        Ok(out)
    }

    /// The export backups of the provider's files, newest first per file. Reads no content.
    pub async fn backups(
        &self,
        cancel: &CancellationToken,
        args: &BackupsArgs,
    ) -> Result<Vec<Backup>, PortError> {
        let (targets, _) = self.known(cancel, &args.provider).await?;
        let mut out = Vec::new();
        for target in &targets.files {
            let list = self.list_target(target)?;
            out.extend(list.into_iter().map(|entry| entry.backup));
        }
        Ok(out)
    }

    /// Writes a backup's bytes over its file after backing the current one up, so a restore can
    /// be undone. Claude's main file is never written.
    pub async fn restore(
        &self,
        cancel: &CancellationToken,
        args: &RestoreArgs,
    ) -> Result<PortResult, PortError> {
        let (targets, _) = self.known(cancel, &args.provider).await?;
        let unknown =
            || PortError::BadRequest(CORE_AGENT_PORT_RESTORE_UNKNOWN_BODY.text().to_owned());
        let mut chosen = None;
        for target in &targets.files {
            let real = resolve_target(&target.path)?;
            // A match is a bare name: it holds no separator.
            if backup_names(&file_name(&real))?.is_match(&args.file) {
                chosen = Some((target.role, real));
                break;
            }
        }
        let (role, real) = chosen.ok_or_else(unknown)?;
        if role == ROLE_MCP {
            let why = CORE_AGENT_PORT_RESTORE_CLAUDE_JSON_BODY.text();
            return Err(PortError::BadRequest(why.to_owned()));
        }
        let source = real.with_file_name(&args.file);
        let regular = Service::host()
            .lstat(&source)
            .is_ok_and(|info| info.kind == FileKind::File);
        if !regular {
            return Err(unknown());
        }
        let (max, new_mode) = if role == ROLE_CONTEXT {
            (MAX_CONTEXT, CONTEXT_MODE)
        } else {
            (MAX_SETTINGS, SETTINGS_MODE)
        };
        let read = |path: &Path| {
            read_if_exists(path, max)
                .map_err(|error| PortError::BadRequest(error.problem(path, max)))
        };
        let data = read(&source)?.ok_or_else(unknown)?.data;
        let current = read(&real)?;
        let mut result = PortResult::default();
        if current.as_ref().is_some_and(|found| found.data == data) {
            let file = file_name(&real);
            let note = CoreAgentPortRestoreSameBody { file: &file };
            result.notes.push(note.to_string());
            return Ok(result);
        }
        if let Some(found) = current {
            let backup = self.backup(&real, &found.data, found.mode)?;
            result.backups.push(backup.display().to_string());
        }
        write_file(&real, &data, new_mode)?;
        result.written.push(real.display().to_string());
        Ok(result)
    }
}
