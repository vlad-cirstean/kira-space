//! The folder dialog's answer.

use kira_wire::bridge::FilesChooseFolderResult;

/// The picked folder; `None` for a dismissed dialog.
pub fn picked(chosen: FilesChooseFolderResult) -> Option<String> {
    chosen.path.filter(|p| !chosen.canceled && !p.is_empty())
}
