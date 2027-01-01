//! A file as an editor opens it.

use std::path::PathBuf;

use kira_wire::configfs::ViewProblem;

use crate::Problem;

/// `editable` is false, `text` empty and `hash` that of the loaded bytes when the file is
/// unreadable, has a bad name or is not UTF-8: a save would write replacement characters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileView {
    pub file: String,
    pub path: PathBuf,
    pub text: String,
    pub hash: String,
    pub problem: Option<ViewProblem>,
    /// The values in use are those of an earlier text.
    pub last_good: bool,
    pub editable: bool,
}

/// `problem` for an editor.
pub fn problem_view(problem: &Problem) -> ViewProblem {
    ViewProblem {
        line: problem.line,
        message: problem.message.clone(),
    }
}
