//! What is wrong with a config file, and why a call on a folder failed.

use std::fmt;

use kira_files::FileError;
use kira_messages::messages::catalog::backend::{
    CORE_CONFIG_ALIAS_BODY, CORE_CONFIG_KEYS_BODY, CORE_CONFIG_ROOT_LABEL,
    CORE_CONFIG_TEXT_ENCODING_BODY,
};
use kira_messages::text::backend::{
    CoreConfigAdditionalBody, CoreConfigEnumBody, CoreConfigInvalidBody, CoreConfigMaxBody,
    CoreConfigMaxItemsBody, CoreConfigMaxLengthBody, CoreConfigMinBody, CoreConfigMinItemsBody,
    CoreConfigMinLengthBody, CoreConfigPatternBody, CoreConfigRefInvalidBody,
    CoreConfigRefSecretLiteralBody, CoreConfigRequiredBody, CoreConfigSyntaxBody,
    CoreConfigTextTooLargeBody, CoreConfigTypeBody, CoreConfigUnreadableBody,
};
pub use kira_wire::configfs::Problem;

use crate::EditError;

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
    Broken {
        file: String,
        line: i64,
    },
    /// Kira's own edit would make the file invalid, so nothing was written.
    EditBreaks(Problem),
    /// The edit itself could not be made.
    Edit(EditError),
    File(FileError),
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
            Self::Edit(error) => error.fmt(f),
            Self::File(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ConfigError {}

/// A config problem's text. The one place that words them.
pub(crate) enum Message<'a> {
    Additional { field: &'a str },
    Alias,
    Enum { field: &'a str, allowed: &'a str },
    Invalid { field: &'a str },
    Keys,
    Max { field: &'a str, limit: &'a str },
    MaxItems { field: &'a str, limit: usize },
    MaxLength { field: &'a str, limit: usize },
    Min { field: &'a str, limit: &'a str },
    MinItems { field: &'a str, limit: usize },
    MinLength { field: &'a str, limit: usize },
    Pattern { field: &'a str },
    RefInvalid { column: usize, syntax: &'a str },
    RefSecretLiteral { field: &'a str, syntax: &'a str },
    Required { field: &'a str },
    Root,
    Syntax { detail: &'a str },
    TextEncoding,
    TextTooLarge { limit: usize },
    Type { field: &'a str, want: &'a str },
    Unreadable { detail: &'a str },
}

impl Message<'_> {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Additional { field } => CoreConfigAdditionalBody { field }.to_string(),
            Self::Alias => CORE_CONFIG_ALIAS_BODY.text().to_owned(),
            Self::Enum { field, allowed } => CoreConfigEnumBody { field, allowed }.to_string(),
            Self::Invalid { field } => CoreConfigInvalidBody { field }.to_string(),
            Self::Keys => CORE_CONFIG_KEYS_BODY.text().to_owned(),
            Self::Max { field, limit } => CoreConfigMaxBody { field, limit }.to_string(),
            Self::MaxItems { field, limit } => CoreConfigMaxItemsBody { field, limit }.to_string(),
            Self::MaxLength { field, limit } => {
                CoreConfigMaxLengthBody { field, limit }.to_string()
            }
            Self::Min { field, limit } => CoreConfigMinBody { field, limit }.to_string(),
            Self::MinItems { field, limit } => CoreConfigMinItemsBody { field, limit }.to_string(),
            Self::MinLength { field, limit } => {
                CoreConfigMinLengthBody { field, limit }.to_string()
            }
            Self::Pattern { field } => CoreConfigPatternBody { field }.to_string(),
            Self::RefInvalid { column, syntax } => {
                CoreConfigRefInvalidBody { column, syntax }.to_string()
            }
            Self::RefSecretLiteral { field, syntax } => {
                CoreConfigRefSecretLiteralBody { field, syntax }.to_string()
            }
            Self::Required { field } => CoreConfigRequiredBody { field }.to_string(),
            Self::Root => CORE_CONFIG_ROOT_LABEL.text().to_owned(),
            Self::Syntax { detail } => CoreConfigSyntaxBody { detail }.to_string(),
            Self::TextEncoding => CORE_CONFIG_TEXT_ENCODING_BODY.text().to_owned(),
            Self::TextTooLarge { limit } => CoreConfigTextTooLargeBody { limit }.to_string(),
            Self::Type { field, want } => CoreConfigTypeBody { field, want }.to_string(),
            Self::Unreadable { detail } => CoreConfigUnreadableBody { detail }.to_string(),
        }
    }

    /// A problem with no place in the file yet.
    pub(crate) fn problem(&self) -> Problem {
        Problem {
            message: self.text(),
            ..Problem::default()
        }
    }
}
