//! A file as the viewer gets it. Plain blocking code over a file service.

use std::path::Path;

use kira_base::digest::sha256_hex;
use kira_files::{FileError, FileKind, Kind, Service as Files};
use kira_wire::codeworkspace::{FileContent, FileStat};

use crate::edit::{git_pointer, in_git_dir};
use crate::language::language_for;

/// The viewer's cap.
pub const MAX_READ_BYTES: usize = 8 << 20;
const SNIFF_BYTES: usize = 8 << 10;

/// A NUL near the start means binary.
pub(crate) fn is_binary(data: &[u8]) -> bool {
    data[..data.len().min(SNIFF_BYTES)].contains(&0)
}

/// # Errors
///
/// When the file cannot be read; a name outside the root too.
pub fn read_file(files: &Files, name: &str) -> Result<FileContent, FileError> {
    read_file_if(files, name, None)
}

/// [`read_file`] that answers `unchanged`, with no content, when `known` still matches. It reads
/// and hashes all the same: the gate saves the payload only.
///
/// # Errors
///
/// As [`read_file`].
pub fn read_file_if(
    files: &Files,
    name: &str,
    known: Option<&FileStat>,
) -> Result<FileContent, FileError> {
    let path = Path::new(name);
    let mut out = FileContent {
        limit_bytes: MAX_READ_BYTES as i64,
        language: language_for(name).to_owned(),
        ..FileContent::default()
    };
    let missing = |mut out: FileContent| {
        out.kind = "missing".into();
        Ok(out)
    };
    let info = match files.stat(path) {
        Ok(info) => info,
        Err(error) if error.kind() == Kind::NotFound => return missing(out),
        Err(error) => return Err(error),
    };
    // A pipe would block an open for ever.
    if info.kind != FileKind::File {
        return missing(out);
    }
    let too_large = |mut out: FileContent| {
        out.kind = "tooLarge".into();
        out.bytes = info.size as i64;
        Ok(out)
    };
    if info.size > MAX_READ_BYTES as u64 {
        return too_large(out);
    }
    let data = match files.read(path, MAX_READ_BYTES as u64) {
        Ok((data, _)) => data,
        Err(error) if error.kind() == Kind::NotFound => return missing(out),
        Err(error) if error.kind() == Kind::TooLarge => return too_large(out),
        Err(error) => return Err(error),
    };
    if is_binary(&data) {
        out.kind = "binary".into();
        out.bytes = data.len() as i64;
        return Ok(out);
    }
    let stat = FileStat {
        size: data.len() as i64,
        hash: sha256_hex(&data),
    };
    let unchanged = known == Some(&stat);
    out.stat = Some(stat);
    if unchanged {
        out.kind = "unchanged".into();
        return Ok(out);
    }
    out.kind = "found".into();
    out.bytes = data.len() as i64;
    match String::from_utf8(data) {
        Ok(text) => out.text = text,
        Err(error) => {
            out.text = String::from_utf8_lossy(error.as_bytes()).into_owned();
            out.not_utf8 = true;
        }
    }
    out.read_only = in_git_dir(name) && git_pointer(files, name);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use nix::sys::stat::Mode;
    use nix::unistd::mkfifo;

    use super::*;
    use crate::sessions::worktree_files;

    #[test]
    fn a_pipe_reads_as_missing_without_hanging() {
        let dir = tempfile::tempdir().expect("folder");
        mkfifo(&dir.path().join("pipe"), Mode::S_IRUSR | Mode::S_IWUSR).expect("pipe");
        let files = worktree_files(dir.path()).expect("files");
        let (to, from) = mpsc::channel();
        std::thread::spawn(move || to.send(read_file(&files, "pipe").map(|read| read.kind)));
        let kind = from.recv_timeout(Duration::from_secs(2)).expect("no hang");
        assert_eq!(kind.expect("read"), "missing");
    }
}
