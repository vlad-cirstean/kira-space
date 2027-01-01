//! The words a run file uses and why a call on scripts fails.

use std::error::Error;
use std::fmt;

use kira_config::ConfigError;
use kira_files::FileError;
use kira_messages::message::Message;

/// A script's fields as a dialog sends them and a file gives them.
pub use kira_wire::scripts::CustomScriptFields as Fields;

pub const KIND_SCRIPT: &str = "script";
pub const KIND_SMART: &str = "smart";

/// The app's own automations folder, or a picked one.
pub const DIR_MODE_KIRA: &str = "kira";
pub const DIR_MODE_FIXED: &str = "fixed";
/// A run started from an ADE task only; no file holds it.
pub const DIR_MODE_WORKTREE: &str = "worktree";

pub const NO_COLOR: &str = "none";

pub const MAX_COLLECTION_RUNES: usize = 64;

/// A rule a caller's input broke: the field as a JSON pointer, the catalog key and its text. No
/// text repeats a value that could be a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    pub path: String,
    pub key: &'static str,
    pub message: String,
}

impl ScriptError {
    pub(crate) fn new(path: impl Into<String>, message: Message) -> Self {
        Self::filled(path, message, message.text().to_owned())
    }

    /// `text` is `message` with its placeholders filled.
    pub(crate) fn filled(path: impl Into<String>, message: Message, text: String) -> Self {
        Self {
            path: path.into(),
            key: message.key(),
            message: text,
        }
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for ScriptError {}

pub type StoreError = Box<dyn Error + Send + Sync>;

/// Why a call on the scripts failed.
#[derive(Debug)]
pub enum ScriptsError {
    Invalid(ScriptError),
    NotFound(String),
    /// A caller mistake told in the text.
    BadRequest(String),
    /// A call that breaks the contract.
    Contract(String),
    Required(&'static str),
    /// The file changed since it was loaded.
    Conflict,
    /// No secret storage, so a value can't be saved; the name is the first one given.
    SecretStoreOff(String),
    Config(ConfigError),
    Files(FileError),
    Store(StoreError),
}

impl fmt::Display for ScriptsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use kira_messages::messages::catalog::backend::CORE_RUNS_FILE_CHANGED_BODY;
        use kira_messages::text::backend::CoreScriptsSecretStoreOffBody;
        match self {
            Self::Invalid(error) => error.fmt(f),
            Self::NotFound(text) | Self::BadRequest(text) | Self::Contract(text) => {
                f.write_str(text)
            }
            Self::Required(field) => write!(f, "{field} is required"),
            Self::Conflict => f.write_str(CORE_RUNS_FILE_CHANGED_BODY.text()),
            Self::SecretStoreOff(name) => CoreScriptsSecretStoreOffBody { name }.fmt(f),
            Self::Config(error) => error.fmt(f),
            Self::Files(error) => error.fmt(f),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl Error for ScriptsError {}

impl From<ScriptError> for ScriptsError {
    fn from(error: ScriptError) -> Self {
        Self::Invalid(error)
    }
}

impl From<ConfigError> for ScriptsError {
    fn from(error: ConfigError) -> Self {
        match error {
            ConfigError::Conflict => Self::Conflict,
            ConfigError::NotFound(file) => Self::NotFound(format!("scripts: file {file}")),
            ConfigError::Invalid(_) => Self::BadRequest(error.to_string()),
            error => Self::Config(error),
        }
    }
}
