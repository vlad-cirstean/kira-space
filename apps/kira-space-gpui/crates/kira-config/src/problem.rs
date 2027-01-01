//! What is wrong with a config file, and why a call on a folder failed.

use std::fmt;

pub use kira_wire::configfs::Problem;

#[derive(Debug)]
pub enum ConfigError {
    /// A file over the size limit.
    TooLarge,
    /// A caller mistake: a bad file name or an oversized file.
    Invalid(String),
    /// The file changed since it was loaded.
    Conflict,
    /// An edit of a file that does not exist.
    NotFound(String),
    /// The file has a problem, so Kira does not edit it.
    Broken { file: String, line: i64 },
    /// Kira's own edit would make the file invalid, so nothing was written.
    EditBreaks(Problem),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("file is larger than 1 MiB"),
            Self::Invalid(why) => write!(f, "configfs: invalid: {why}"),
            Self::Conflict => {
                f.write_str("configfs: conflict: the file changed since it was loaded")
            }
            Self::NotFound(file) => write!(f, "configfs: not found: {file}"),
            Self::Broken { file, line } => {
                write!(f, "configfs: {file} is invalid at line {line}")
            }
            Self::EditBreaks(problem) => write!(
                f,
                "configfs: the edit makes the file invalid: {}",
                problem.message
            ),
        }
    }
}

impl std::error::Error for ConfigError {}
