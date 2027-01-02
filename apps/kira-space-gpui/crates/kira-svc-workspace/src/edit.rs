//! The edit session's read and the save that does not lose a newer file.

use std::fmt;
use std::path::Path;
use std::sync::Mutex;

use kira_base::digest::sha256_hex;
use kira_base::sync::unpoisoned;
use kira_files::{FileError, FileKind, Kind, Perm, Service as Files, WriteOptions};
use kira_wire::codeworkspace::EditContent;

use crate::read::{MAX_READ_BYTES, is_binary, read_file};

/// One save at a time in the process, so that a repository tab and a files window writing one file
/// cannot mix the hash check and the replace.
static SAVE: Mutex<()> = Mutex::new(());

/// Why a save was refused.
#[derive(Debug)]
pub enum EditError {
    /// The file on disk is not the one the caller read.
    Conflict,
    /// The viewer could not open the saved file again.
    TooLarge,
    NotRegular,
    /// The file would read as binary.
    Binary,
    /// A `.git` that is a file, or a path under one.
    GitFile,
    File(FileError),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict => f.write_str("codeworkspace: file changed on disk"),
            Self::TooLarge => f.write_str("codeworkspace: text exceeds the size limit"),
            Self::NotRegular => f.write_str("codeworkspace: target is not a regular file"),
            Self::Binary => f.write_str("codeworkspace: text holds a NUL byte"),
            Self::GitFile => f.write_str("codeworkspace: .git is a pointer file, read only"),
            Self::File(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EditError {}

impl From<FileError> for EditError {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

fn segments(name: &str) -> impl Iterator<Item = &str> {
    name.split('/').filter(|segment| !segment.is_empty())
}

/// Whether any segment of `name` is `.git`, in any case.
pub(crate) fn in_git_dir(name: &str) -> bool {
    segments(name).any(|segment| segment.eq_ignore_ascii_case(".git"))
}

/// Whether `name` is, or lies under, a `.git` that is a file: a linked worktree's pointer to its
/// git data elsewhere.
pub fn git_pointer(files: &Files, name: &str) -> bool {
    let mut prefix = String::new();
    for segment in segments(name) {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(segment);
        if segment.eq_ignore_ascii_case(".git") {
            return files
                .stat(Path::new(&prefix))
                .is_ok_and(|info| !info.is_dir());
        }
    }
    false
}

/// [`read_file`] with the hash a save has to present. Text that is not UTF-8 is refused: JSON
/// would replace bytes and a save would damage the file.
///
/// # Errors
///
/// As [`read_file`].
pub fn read_for_edit(files: &Files, name: &str) -> Result<EditContent, FileError> {
    let read = read_file(files, name)?;
    let mut out = EditContent {
        kind: read.kind,
        language: read.language,
        ..EditContent::default()
    };
    if out.kind != "found" {
        return Ok(out);
    }
    if read.read_only {
        out.kind = "readOnly".into();
    } else if read.not_utf8 {
        out.kind = "notUtf8".into();
    } else {
        out.hash = sha256_hex(read.text.as_bytes());
        out.text = read.text;
    }
    Ok(out)
}

/// The hash of the bytes on disk, empty when there is no file.
fn current_hash(files: &Files, name: &Path) -> Result<String, EditError> {
    match files.read(name, MAX_READ_BYTES as u64 + 1) {
        Ok((data, _)) => Ok(sha256_hex(&data)),
        Err(error) if error.kind() == Kind::NotFound => Ok(String::new()),
        Err(error) if error.kind() == Kind::TooLarge => Err(EditError::Conflict),
        Err(error) => Err(error.into()),
    }
}

/// Replaces `name` with `text` when the file's hash is `base_hash`, empty for no file, and answers
/// the new hash. A writer outside this process still wins between the check and the rename.
///
/// # Errors
///
/// [`EditError`]; the file is not touched.
pub fn write_file(
    files: &Files,
    name: &str,
    text: &str,
    base_hash: &str,
) -> Result<String, EditError> {
    let _save = unpoisoned(SAVE.lock());
    if text.len() > MAX_READ_BYTES {
        return Err(EditError::TooLarge);
    }
    if is_binary(text.as_bytes()) {
        return Err(EditError::Binary);
    }
    if git_pointer(files, name) {
        return Err(EditError::GitFile);
    }
    let path = Path::new(name);
    match files.stat(path) {
        Ok(info) if info.kind != FileKind::File => return Err(EditError::NotRegular),
        Ok(_) => {}
        Err(error) if error.kind() == Kind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    if current_hash(files, path)? != base_hash {
        return Err(EditError::Conflict);
    }
    let keep = WriteOptions {
        perm: Perm::Keep,
        ..WriteOptions::default()
    };
    files.write(path, text.as_bytes(), &keep)?;
    Ok(sha256_hex(text.as_bytes()))
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use super::*;
    use crate::sessions::worktree_files;

    #[test]
    fn of_two_saves_on_one_base_one_wins() {
        let dir = tempfile::tempdir().expect("folder");
        std::fs::write(dir.path().join("a.txt"), "base").expect("seed");
        let files = worktree_files(dir.path()).expect("files");
        let base = sha256_hex(b"base");
        for _ in 0..50 {
            std::fs::write(dir.path().join("a.txt"), "base").expect("seed");
            let together = Barrier::new(2);
            let save = |text: &str| {
                together.wait();
                write_file(&files, "a.txt", text, &base)
            };
            let (one, two) = std::thread::scope(|scope| {
                let one = scope.spawn(|| save("one"));
                let two = scope.spawn(|| save("two"));
                (one.join().expect("one"), two.join().expect("two"))
            });
            assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
            let refused = one.and(two);
            assert!(matches!(refused, Err(EditError::Conflict)));
        }
    }
}
