//! One error of a file call. Texts are the ones the Go backend prints.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use rustix::io::Errno;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A name that breaks the rules, or a file where a folder is needed.
    InvalidPath,
    Escapes,
    Unsafe,
    TooLarge,
    TooMany,
    Conflict,
    NotFound,
    Exists,
    Other,
}

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Self::InvalidPath => "fileservice: invalid path",
            Self::Escapes => "fileservice: path escapes root",
            Self::Unsafe => "fileservice: unsafe file",
            Self::TooLarge => "fileservice: file too large",
            Self::TooMany => "fileservice: too many files",
            Self::Conflict => "fileservice: version conflict",
            Self::NotFound => "file does not exist",
            Self::Exists => "file already exists",
            Self::Other => "",
        }
    }
}

#[derive(Debug)]
enum Cause {
    /// A rule of this crate refused the call.
    Policy(String),
    Io(io::Error),
    Text(String),
}

#[derive(Debug)]
pub struct FileError {
    op: &'static str,
    path: Option<PathBuf>,
    kind: Kind,
    cause: Cause,
}

impl FileError {
    pub fn op(&self) -> &str {
        self.op
    }

    /// The name as the caller wrote it.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn raw_os_error(&self) -> Option<i32> {
        match &self.cause {
            Cause::Io(e) => e.raw_os_error(),
            _ => None,
        }
    }

    pub(crate) fn policy(kind: Kind, detail: impl Into<String>) -> Self {
        Self {
            op: "",
            path: None,
            kind,
            cause: Cause::Policy(detail.into()),
        }
    }

    pub(crate) fn io(op: &'static str, path: &Path, source: io::Error) -> Self {
        // cap-std reports an escape as a text only, as Go's os.Root does.
        if source.to_string().contains("led outside of the filesystem") {
            let shown = path.display().to_string();
            return Self::policy(Kind::Escapes, shown).at(op, path);
        }
        Self {
            op,
            path: Some(path.to_path_buf()),
            kind: kind_of(&source),
            cause: Cause::Io(source),
        }
    }

    pub(crate) fn other(op: &'static str, path: &Path, text: impl Into<String>) -> Self {
        Self {
            op,
            path: Some(path.to_path_buf()),
            kind: Kind::Other,
            cause: Cause::Text(text.into()),
        }
    }

    /// Names the operation and the file of a refusal.
    pub(crate) fn at(mut self, op: &'static str, path: &Path) -> Self {
        self.op = op;
        self.path = Some(path.to_path_buf());
        self
    }

    /// The same kind of failure under a text of its own, with no operation and path in front.
    pub(crate) fn retold(mut self, text: String) -> Self {
        self.path = None;
        self.cause = Cause::Text(text);
        self
    }

    /// Only the kind's own words, as for a missing file.
    pub(crate) fn plain(mut self) -> Self {
        self.cause = Cause::Text(self.kind.prefix().to_owned());
        self
    }

    /// The text without operation and path.
    pub(crate) fn reason(&self) -> String {
        match &self.cause {
            Cause::Policy(detail) => format!("{}: {detail}", self.kind.prefix()),
            Cause::Io(e) => os_text(e),
            Cause::Text(text) => text.clone(),
        }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(path) = &self.path {
            write!(f, "{} {}: ", self.op, path.display())?;
        }
        f.write_str(&self.reason())
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.cause {
            Cause::Io(e) => Some(e),
            _ => None,
        }
    }
}

fn kind_of(e: &io::Error) -> Kind {
    match e.raw_os_error() {
        Some(code) if code == Errno::NOENT.raw_os_error() => Kind::NotFound,
        Some(code)
            if code == Errno::EXIST.raw_os_error() || code == Errno::NOTEMPTY.raw_os_error() =>
        {
            Kind::Exists
        }
        Some(_) => Kind::Other,
        None if e.kind() == io::ErrorKind::NotFound => Kind::NotFound,
        None if e.kind() == io::ErrorKind::AlreadyExists => Kind::Exists,
        None => Kind::Other,
    }
}

/// The wording Go's `syscall.Errno` has for the codes that can reach a user.
fn os_text(e: &io::Error) -> String {
    let mac = cfg!(target_os = "macos");
    let table: [(Errno, &str); 26] = [
        (Errno::PERM, "operation not permitted"),
        (Errno::NOENT, "no such file or directory"),
        (Errno::IO, "input/output error"),
        (
            Errno::NXIO,
            if mac {
                "device not configured"
            } else {
                "no such device or address"
            },
        ),
        (Errno::BADF, "bad file descriptor"),
        (Errno::NOMEM, "cannot allocate memory"),
        (Errno::ACCESS, "permission denied"),
        (
            Errno::BUSY,
            if mac {
                "resource busy"
            } else {
                "device or resource busy"
            },
        ),
        (Errno::EXIST, "file exists"),
        (
            Errno::XDEV,
            if mac {
                "cross-device link"
            } else {
                "invalid cross-device link"
            },
        ),
        (Errno::NODEV, "no such device"),
        (Errno::NOTDIR, "not a directory"),
        (Errno::ISDIR, "is a directory"),
        (Errno::INVAL, "invalid argument"),
        (Errno::NFILE, "too many open files in system"),
        (Errno::MFILE, "too many open files"),
        (Errno::TXTBSY, "text file busy"),
        (Errno::FBIG, "file too large"),
        (Errno::NOSPC, "no space left on device"),
        (Errno::ROFS, "read-only file system"),
        (Errno::MLINK, "too many links"),
        (Errno::NAMETOOLONG, "file name too long"),
        (Errno::NOTEMPTY, "directory not empty"),
        (Errno::LOOP, "too many levels of symbolic links"),
        (
            Errno::DQUOT,
            if mac {
                "disc quota exceeded"
            } else {
                "disk quota exceeded"
            },
        ),
        (Errno::NOTSUP, "operation not supported"),
    ];
    let Some(code) = e.raw_os_error() else {
        return e.to_string();
    };
    if let Some((_, text)) = table.iter().find(|(errno, _)| errno.raw_os_error() == code) {
        return (*text).to_owned();
    }
    let shown = e.to_string();
    match shown.rfind(" (os error ") {
        Some(end) => shown[..end].to_owned(),
        None => shown,
    }
}
