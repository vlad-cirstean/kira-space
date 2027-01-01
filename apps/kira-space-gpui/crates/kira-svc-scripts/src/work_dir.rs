//! The folder a script runs in.

use std::path::{Path, PathBuf};

use kira_files::{FileKind, Kind, Service};
use kira_messages::text::backend::CoreScriptDirMissingBody;
use kira_wire::scripts::Dir;

use crate::model::{DIR_MODE_FIXED, DIR_MODE_KIRA};

const AUTOMATIONS: &str = "automations";

/// Where the script runs; nothing is created. `home` is the app's data folder.
pub fn resolve(dir_mode: &str, working_dir: &str, id: &str, home: &Path) -> Dir {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    if dir_mode == DIR_MODE_FIXED {
        let found = Service::host().stat(Path::new(working_dir));
        let blocker = if found.is_ok_and(|info| info.kind == FileKind::Dir) {
            String::new()
        } else {
            CoreScriptDirMissingBody { path: &working_dir }.to_string()
        };
        return Dir {
            path: working_dir.to_owned(),
            mode: DIR_MODE_FIXED.to_owned(),
            blocker,
            ..Dir::default()
        };
    }
    Dir {
        path: text(&home.join(AUTOMATIONS).join(id)),
        mode: DIR_MODE_KIRA.to_owned(),
        base: text(home),
        ..Dir::default()
    }
}

/// Creates a folder of the app's own, mode 0700, refusing a symbolic link or anything else at
/// either level. The other modes only report their blocker. The error is the text to show.
pub fn prepare(dir: &Dir) -> Result<(), String> {
    if !dir.blocker.is_empty() {
        return Err(dir.blocker.clone());
    }
    if dir.mode != DIR_MODE_KIRA {
        return Ok(());
    }
    let path = PathBuf::from(&dir.path);
    for level in path.parent().into_iter().chain([path.as_path()]) {
        real_folder(level)?;
    }
    Ok(())
}

fn real_folder(path: &Path) -> Result<(), String> {
    let shown = path.display();
    match Service::host().lstat(path) {
        Ok(info) if info.kind == FileKind::Dir => Ok(()),
        Ok(_) => Err(format!("{shown} is not a real folder: remove it")),
        Err(error) if error.kind() == Kind::NotFound => Service::host_private()
            .mkdir(path)
            .map_err(|error| format!("{shown} could not be created: {error}")),
        Err(error) => Err(format!("{shown} could not be read: {error}")),
    }
}

/// Deletes a script's own folder, best effort, only when it is a real folder of that very name.
pub fn remove(home: &Path, id: &str) {
    if Path::new(id).file_name().and_then(|n| n.to_str()) != Some(id) {
        return;
    }
    let path = home.join(AUTOMATIONS).join(id);
    let files = Service::host();
    if !files
        .lstat(&path)
        .is_ok_and(|info| info.kind == FileKind::Dir)
    {
        return;
    }
    if let Err(error) = files.remove_all(&path) {
        tracing::warn!(scope = "config", %error, "runs: remove folder");
    }
}
