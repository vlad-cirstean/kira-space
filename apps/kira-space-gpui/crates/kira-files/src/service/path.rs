//! Rule 1 to 3: what a name is, and the file it resolves to.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

use super::fsys::{Fsys, Meta};
use super::{FileKind, Service, Symlinks};
use crate::error::{FileError, Kind};

/// A checked name, ready for a call.
pub(super) struct Target {
    pub(super) fsys: Fsys,
    /// The name on `fsys`: rooted, a relative path inside the root; host-wide, absolute.
    pub(super) name: PathBuf,
    /// The name in errors.
    pub(super) disp: PathBuf,
    /// The absolute path.
    pub(super) abs: PathBuf,
    /// `Refuse` only: the leaf itself, `None` when missing.
    pub(super) leaf: Option<Meta>,
}

impl Target {
    pub(super) fn fail(&self, op: &'static str, source: io::Error) -> FileError {
        FileError::io(op, &self.disp, source)
    }

    pub(super) fn refuse(
        &self,
        op: &'static str,
        kind: Kind,
        detail: impl Into<String>,
    ) -> FileError {
        FileError::policy(kind, detail).at(op, &self.disp)
    }

    pub(super) fn missing(&self, op: &'static str) -> FileError {
        super::not_found(op, &self.disp)
    }
}

/// Go's `%q` for the names that reach a message.
pub(super) fn quote(name: &OsStr) -> String {
    let mut out = String::from('"');
    for c in name.to_string_lossy().chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The shortest spelling of a slash path by its text alone, as Go's `path.Clean`.
pub(crate) fn clean(path: &[u8]) -> Vec<u8> {
    let rooted = path.first() == Some(&b'/');
    let mut parts: Vec<&[u8]> = Vec::new();
    for part in path.split(|&b| b == b'/') {
        match part {
            b"" | b"." => {}
            b".." => match parts.last() {
                Some(&last) if last != b".." => {
                    parts.pop();
                }
                _ if rooted => {}
                _ => parts.push(part),
            },
            _ => parts.push(part),
        }
    }
    let mut out = parts.join(&b'/');
    if rooted {
        out.insert(0, b'/');
    } else if out.is_empty() {
        out.push(b'.');
    }
    out
}

fn path_of(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes))
}

/// The strict rooted rule, for callers keeping a check of their own ahead of a [`Service`].
pub fn valid_name(name: &Path) -> Result<(), FileError> {
    let bytes = name.as_os_str().as_bytes();
    let bad = bytes.is_empty()
        || bytes.contains(&0)
        || bytes.starts_with(b"/")
        || clean(bytes) != bytes
        || bytes
            .split(|&b| b == b'/')
            .any(|part| part == b"." || part == b"..");
    if bad {
        return Err(FileError::policy(
            Kind::InvalidPath,
            quote(name.as_os_str()),
        ));
    }
    Ok(())
}

impl Service {
    /// Applies rule 1 and gives the name to resolve; `root` allows `.`.
    fn clean_name(&self, name: &Path, root: bool) -> Result<PathBuf, FileError> {
        let bytes = name.as_os_str().as_bytes();
        let invalid = |detail: String| Err(FileError::policy(Kind::InvalidPath, detail));
        let shown = quote(name.as_os_str());
        if bytes.is_empty() || bytes.contains(&0) {
            return invalid(shown);
        }
        if self.root.is_none() {
            if !name.is_absolute() {
                return invalid(format!("{shown} is not absolute"));
            }
            return Ok(path_of(clean(bytes)));
        }
        let contain = self.policy.symlinks == Symlinks::Contain;
        let bad = if contain {
            Kind::Escapes
        } else {
            Kind::InvalidPath
        };
        if bytes.starts_with(b"/") {
            return Err(FileError::policy(bad, format!("absolute path {shown}")));
        }
        let bytes = if contain {
            clean(bytes)
        } else if bytes != b"." && clean(bytes) != bytes {
            return invalid(shown);
        } else {
            bytes.to_vec()
        };
        let shown = quote(OsStr::from_bytes(&bytes));
        for part in bytes.split(|&b| b == b'/') {
            match part {
                b".." => return Err(FileError::policy(bad, shown)),
                b"" | b"." if bytes != b"." => return invalid(shown),
                _ => {}
            }
        }
        if bytes == b"." && !root {
            return invalid(format!("{shown} names the root"));
        }
        Ok(path_of(bytes))
    }

    /// Checks `name` and prepares the call. Without `follow_leaf` a leaf link stays as it is
    /// (remove, rename, lstat).
    pub(super) fn target(
        &self,
        name: &Path,
        root: bool,
        follow_leaf: bool,
    ) -> Result<Target, FileError> {
        let at = |e: FileError| e.at("resolve", name);
        let clean = self.clean_name(name, root).map_err(at)?;
        let Some(base) = &self.root else {
            return Ok(Target {
                fsys: Fsys::Host,
                name: clean.clone(),
                disp: name.to_path_buf(),
                abs: clean,
                leaf: None,
            });
        };
        let fsys = Fsys::open_root(base).map_err(|e| FileError::io("resolve", name, e))?;
        let abs = if clean == Path::new(".") {
            base.clone()
        } else {
            base.join(&clean)
        };
        let mut target = Target {
            fsys,
            name: clean.clone(),
            disp: name.to_path_buf(),
            abs,
            leaf: None,
        };
        match self.policy.symlinks {
            Symlinks::Refuse => walk_refusing(&mut target, &clean).map_err(at)?,
            Symlinks::Contain => {
                let inside = self.contain(base, &clean, follow_leaf).map_err(at)?;
                target.abs = if inside == Path::new(".") {
                    base.clone()
                } else {
                    base.join(&inside)
                };
                target.name = inside;
            }
        }
        Ok(target)
    }

    fn contain(&self, base: &Path, clean: &Path, follow_leaf: bool) -> Result<PathBuf, FileError> {
        if clean == Path::new(".") {
            return Ok(PathBuf::from("."));
        }
        let joined = base.join(clean);
        if !follow_leaf && let (Some(dir), Some(leaf)) = (joined.parent(), joined.file_name()) {
            let resolved = resolve_existing(base, dir, clean)?;
            return under(base, &resolved.join(leaf));
        }
        under(base, &resolve_existing(base, &joined, clean)?)
    }

    /// The checked absolute path of `name`, for an argument list, an editor or git. A snapshot:
    /// do the file access itself through the service.
    pub fn path(&self, name: &Path) -> Result<PathBuf, FileError> {
        Ok(self.target(name, true, true)?.abs)
    }

    /// [`Service::path`] with every link resolved; the name must exist. For comparing places.
    pub fn resolve(&self, name: &Path) -> Result<PathBuf, FileError> {
        let path = self.path(name)?;
        std::fs::canonicalize(path).map_err(|e| FileError::io("resolve", name, e))
    }

    /// The ways a host path can be named: as given and, when it resolves elsewhere, with links
    /// resolved. Permission rules match text, so they list both (`/var` is `/private/var`).
    pub fn spellings(name: &Path) -> Vec<PathBuf> {
        match Self::host().resolve(name) {
            Ok(real) if real != name => vec![name.to_path_buf(), real],
            _ => vec![name.to_path_buf()],
        }
    }
}

fn walk_refusing(target: &mut Target, clean: &Path) -> Result<(), FileError> {
    let failed = |e: io::Error| FileError::io("resolve", clean, e);
    if clean == Path::new(".") {
        target.leaf = Some(target.fsys.lstat(clean).map_err(failed)?);
        return Ok(());
    }
    let parts: Vec<&[u8]> = clean.as_os_str().as_bytes().split(|&b| b == b'/').collect();
    let mut current = PathBuf::new();
    for (i, part) in parts.iter().enumerate() {
        current.push(OsStr::from_bytes(part));
        let meta = match target.fsys.lstat(&current) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(failed(e)),
        };
        if meta.kind() == FileKind::Symlink {
            return Err(FileError::policy(
                Kind::Unsafe,
                format!("{} is a symlink", clean.display()),
            ));
        }
        if i + 1 < parts.len() && meta.kind() != FileKind::Dir {
            return Err(super::not_found("resolve", clean));
        }
        if i + 1 == parts.len() {
            target.leaf = Some(meta);
        }
    }
    Ok(())
}

/// Resolves the links of `path` through its deepest existing parent; the rest stays as typed.
fn resolve_existing(base: &Path, path: &Path, clean_name: &Path) -> Result<PathBuf, FileError> {
    let failed = |e: io::Error| FileError::io("lstat", clean_name, e);
    let mut tail = PathBuf::new();
    let mut current = path_of(clean(path.as_os_str().as_bytes()));
    loop {
        let e = match std::fs::canonicalize(&current) {
            Ok(resolved) if tail.as_os_str().is_empty() => return Ok(resolved),
            Ok(resolved) => return Ok(resolved.join(tail)),
            Err(e) => e,
        };
        if e.kind() != io::ErrorKind::NotFound {
            return Err(failed(e));
        }
        if std::fs::symlink_metadata(&current).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(FileError::policy(
                Kind::Escapes,
                format!("dangling symlink {}", quote(clean_name.as_os_str())),
            ));
        }
        let (Some(parent), Some(leaf)) = (current.parent(), current.file_name()) else {
            return Err(failed(e));
        };
        if current == base {
            return Err(failed(e));
        }
        tail = if tail.as_os_str().is_empty() {
            PathBuf::from(leaf)
        } else {
            Path::new(leaf).join(tail)
        };
        current = parent.to_path_buf();
    }
}

fn under(base: &Path, resolved: &Path) -> Result<PathBuf, FileError> {
    match resolved.strip_prefix(base) {
        Ok(inside) if inside.as_os_str().is_empty() => Ok(PathBuf::from(".")),
        Ok(inside) => Ok(inside.to_path_buf()),
        Err(_) => Err(FileError::policy(
            Kind::Escapes,
            quote(resolved.as_os_str()),
        )),
    }
}
