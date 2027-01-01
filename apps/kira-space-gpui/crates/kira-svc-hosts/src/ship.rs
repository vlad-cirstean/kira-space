//! The files a launch command names, and the ones its `--settings` file names, copied into the
//! host so the agent there finds them. Only a file that resolves to a plain file under one of the
//! folders shipping may read is taken, so a link leading out of them takes nothing; Kira's
//! database, key, lock and backup files are never taken.

use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use kira_base::digest::sha256_hex;
use kira_process::shell::quote;
use regex::Regex;
use serde_json::Value;

const SETTINGS_NAME: &str = "settings.json";
const SQLITE_MAGIC: &[u8] = b"SQLite format 3\0";
/// Endings of database, key, lock and backup files.
const PRIVATE_ENDINGS: [&str; 10] = [
    ".db", ".sqlite", ".sqlite3", "-wal", "-shm", "-journal", ".key", ".pem", ".lock", ".bak",
];
const PRIVATE_FOLDERS: [&str; 2] = ["backups", "secrets"];

/// The whole of what shipping asks the disk.
pub trait Look {
    /// The path with every link followed; `None` when nothing is there.
    fn real(&self, path: &Path) -> Option<PathBuf>;
    /// Whether a real path is a plain file.
    fn is_plain_file(&self, real: &Path) -> bool;
    /// The bytes of a real path; a link there now is not to be followed.
    fn bytes(&self, real: &Path) -> io::Result<Vec<u8>>;
}

pub struct Folders<'a> {
    /// The folders a launch may name files in: the temp folder and Kira's home.
    pub roots: &'a [PathBuf],
    pub kira_home: &'a Path,
}

/// One file to write into the launch's folder on the host.
#[derive(PartialEq, Eq)]
pub struct Copy {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Settings hold tokens, so the bytes are never printed.
impl fmt::Debug for Copy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Copy({}, {} bytes)", self.name, self.bytes.len())
    }
}

pub struct Plan {
    pub copies: Vec<Copy>,
    /// The launch command naming the host's copies.
    pub command: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The command's settings file is not one shipping may read.
    SettingsRefused,
    SettingsNotJson,
    /// A file that passed could not be read.
    Read {
        file: String,
        kind: io::ErrorKind,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SettingsRefused => f.write_str("the hook settings file cannot be shipped"),
            Self::SettingsNotJson => f.write_str("decode hook settings"),
            Self::Read { file, kind } => write!(f, "read {file}: {kind}"),
        }
    }
}

impl std::error::Error for Error {}

fn pattern(text: &str) -> Option<Regex> {
    Regex::new(text).ok()
}

/// `--settings <path>`; the path is shell-quoted.
static SETTINGS_FLAG: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r#"--settings[\t\n\f\r ]+('[^']*'|"[^"]*"|[^\t\n\f\r ]+)"#));
/// A quoted or bare absolute path.
static COMMAND_PATH: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r#"'(/[^']+)'|(?:^|[\t\n\f\r ])(/[^\t\n\f\r '"]+)"#));

fn unquoted(text: &str) -> &str {
    text.trim_matches(['\'', '"'])
}

/// The path of a text that starts with a quoted word, and what follows that word.
fn leading_quoted(text: &str) -> Option<(&str, &str)> {
    let quote = text.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    text[1..].split_once(quote)
}

/// Whether a quoted word is followed by more words, so the text as a whole names no file.
fn has_words_after(text: &str) -> bool {
    leading_quoted(text)
        .is_some_and(|(_, words)| words.starts_with(|c: char| c.is_ascii_whitespace()))
}

fn private(real: &Path, home: &Path) -> bool {
    let Ok(inside) = real.strip_prefix(home) else {
        return false;
    };
    let folder = inside.components().any(|part| match part {
        Component::Normal(name) => PRIVATE_FOLDERS
            .iter()
            .any(|folder| name.eq_ignore_ascii_case(folder)),
        _ => false,
    });
    let name = inside
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // `.db.` covers the copies made beside a database.
    folder || name.contains(".db.") || PRIVATE_ENDINGS.iter().any(|ending| name.ends_with(ending))
}

/// The name a local file takes in the host: its base name behind a hash of the whole path, so two
/// files of one name in different folders never overwrite each other.
fn shipped_name(local: &Path) -> String {
    let mut hash = sha256_hex(local.as_os_str().as_encoded_bytes());
    hash.truncate(8);
    let base = local.file_name().unwrap_or_default().to_string_lossy();
    format!("{hash}-{base}")
}

struct Shipping<'a> {
    look: &'a dyn Look,
    roots: Vec<PathBuf>,
    home: PathBuf,
    /// The launch's folder on the host.
    dir: &'a str,
    copies: Vec<Copy>,
}

impl Shipping<'_> {
    /// The bytes of a file shipping may take; `None` leaves the name as it is.
    fn read(&self, local: &Path) -> Result<Option<Vec<u8>>, Error> {
        if !local.is_absolute() {
            return Ok(None);
        }
        let Some(real) = self.look.real(local) else {
            return Ok(None);
        };
        let allowed = self.roots.iter().any(|root| real.starts_with(root))
            && !private(&real, &self.home)
            && self.look.is_plain_file(&real);
        if !allowed {
            return Ok(None);
        }
        let bytes = self.look.bytes(&real).map_err(|error| Error::Read {
            file: local
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            kind: error.kind(),
        })?;
        // A database under any name, in any of the folders.
        Ok((!bytes.starts_with(SQLITE_MAGIC)).then_some(bytes))
    }

    fn add(&mut self, name: &str, bytes: Vec<u8>) -> String {
        if !self.copies.iter().any(|copy| copy.name == name) {
            self.copies.push(Copy {
                name: name.to_owned(),
                bytes,
            });
        }
        format!("{}/{name}", self.dir)
    }

    /// The host path of a local file, when it is one to copy.
    fn take(&mut self, local: &str) -> Result<Option<String>, Error> {
        let local = Path::new(local);
        Ok(self
            .read(local)?
            .map(|bytes| self.add(&shipped_name(local), bytes)))
    }

    /// A hook or status line command: a quoted path that may have words after it, which stay.
    fn command(&mut self, text: &mut String) -> Result<(), Error> {
        let Some((path, words)) = leading_quoted(text) else {
            return Ok(());
        };
        if let Some(host) = self.take(path)? {
            *text = format!("sh {}{words}", quote(&host));
        }
        Ok(())
    }

    /// Rewrites every string of the settings that is a file's path. Scripts run through `sh`, as
    /// the runner's file writes keep no mode.
    fn settings(&mut self, value: &mut Value) -> Result<(), Error> {
        match value {
            Value::String(text) => {
                if let Some(host) = self.take(unquoted(text))? {
                    *text = format!("sh {}", quote(&host));
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.settings(item)?;
                }
            }
            Value::Object(fields) => {
                for (key, item) in fields.iter_mut() {
                    match item {
                        Value::String(text) if key == "command" && has_words_after(text) => {
                            self.command(text)?;
                        }
                        item => self.settings(item)?,
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// `text` with each path of a file replaced by its host copy. Other paths, such as the agent
    /// program's, are left to the host's own.
    fn paths(&mut self, text: &str, at_start: bool) -> Result<String, Error> {
        let Some(pattern) = COMMAND_PATH.as_ref() else {
            return Ok(text.to_owned());
        };
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for found in pattern.captures_iter(text) {
            let Some(path) = found.get(1).or_else(|| found.get(2)) else {
                continue;
            };
            let quoted = found.get(1).is_some();
            // A bare path at the very start of a cut piece is the rest of the word before it.
            if !quoted && path.start() == 0 && !at_start {
                continue;
            }
            let Some(host) = self.take(path.as_str().trim())? else {
                continue;
            };
            let (start, end) = if quoted {
                (path.start() - 1, path.end() + 1)
            } else {
                (path.start(), path.end())
            };
            out.push_str(&text[done..start]);
            out.push_str(&quote(&host));
            done = end;
        }
        out.push_str(&text[done..]);
        Ok(out)
    }
}

/// What to copy into `dir`, the launch's folder on the host, and the command to run there.
pub fn plan(
    command: &str,
    dir: &str,
    folders: &Folders<'_>,
    look: &dyn Look,
) -> Result<Plan, Error> {
    // A folder that does not exist holds nothing.
    let mut shipping = Shipping {
        look,
        roots: folders
            .roots
            .iter()
            .filter_map(|root| look.real(root))
            .collect(),
        home: look
            .real(folders.kira_home)
            .unwrap_or_else(|| folders.kira_home.to_owned()),
        dir,
        copies: Vec::new(),
    };
    let flag = SETTINGS_FLAG
        .as_ref()
        .and_then(|pattern| pattern.captures(command))
        .and_then(|found| found.get(1));
    let command = match flag {
        None => shipping.paths(command, true)?,
        Some(flag) => {
            let local = Path::new(unquoted(flag.as_str()));
            let raw = shipping.read(local)?.ok_or(Error::SettingsRefused)?;
            let mut settings: Value =
                serde_json::from_slice(&raw).map_err(|_| Error::SettingsNotJson)?;
            shipping.settings(&mut settings)?;
            let host = shipping.add(SETTINGS_NAME, settings.to_string().into_bytes());
            let before = shipping.paths(&command[..flag.start()], true)?;
            let after = shipping.paths(&command[flag.end()..], false)?;
            format!("{before}{}{after}", quote(&host))
        }
    };
    Ok(Plan {
        copies: shipping.copies,
        command,
    })
}
