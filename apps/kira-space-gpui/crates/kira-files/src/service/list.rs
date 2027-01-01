//! Listing, walking and matching names.

use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use super::fsys::Fsys;
use super::path::{Target, quote};
use super::{Entry, FileKind, Flow, Service, WalkOptions};
use crate::error::{FileError, Kind};

impl Service {
    fn folder(&self, name: &Path, op: &'static str) -> Result<Target, FileError> {
        let target = self.target(name, true, true)?;
        if !self.follows() {
            let leaf = target.leaf.ok_or_else(|| target.missing(op))?;
            if leaf.kind() != FileKind::Dir {
                let detail = format!("{} is not a folder", target.disp.display());
                return Err(target.refuse(op, Kind::InvalidPath, detail));
            }
        }
        Ok(target)
    }

    /// A folder's entries sorted by name; an entry's info is its own, a link not followed.
    pub fn read_dir(&self, name: &Path) -> Result<Vec<Entry>, FileError> {
        let target = self.folder(name, "readdir")?;
        let failed = |e| target.fail("readdir", e);
        let mut entries = Vec::new();
        for leaf in target.fsys.read_dir(&target.name).map_err(failed)? {
            match target.fsys.lstat(&target.name.join(&leaf)) {
                Ok(meta) => entries.push(Entry {
                    name: leaf,
                    info: self.info_of(&meta),
                }),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(failed(e)),
            }
        }
        Ok(entries)
    }

    /// Calls `visit` for every entry under `name`, depth first in name order, never for `name`.
    pub fn walk<E: From<FileError>>(
        &self,
        name: &Path,
        options: &WalkOptions<'_>,
        mut visit: impl FnMut(Entry) -> Result<Flow, E>,
    ) -> Result<(), E> {
        let target = self.folder(name, "walk")?;
        let mut walker = Walker {
            service: self,
            target: &target,
            options,
            visit: &mut visit,
            files: 0,
        };
        walker.dir(&target.name, Path::new(""), 1)?;
        Ok(())
    }

    /// The names matching `pattern`: absolute host-wide, relative to the root when rooted.
    pub fn glob(&self, pattern: &str) -> Result<Vec<PathBuf>, FileError> {
        let shown = Path::new(pattern);
        let failed = |e: io::Error| FileError::io("glob", shown, e);
        let (fsys, start) = match &self.root {
            None => {
                if !shown.is_absolute() {
                    let detail = format!("{} is not absolute", quote(shown.as_os_str()));
                    return Err(FileError::policy(Kind::InvalidPath, detail).at("glob", shown));
                }
                (Fsys::Host, PathBuf::from("/"))
            }
            Some(root) => (Fsys::open_root(root).map_err(failed)?, PathBuf::new()),
        };
        let mut found = vec![start];
        for segment in pattern.split('/').filter(|segment| !segment.is_empty()) {
            let matcher = matcher(segment)
                .ok_or_else(|| FileError::other("glob", shown, "syntax error in pattern"))?;
            let mut next = Vec::new();
            for dir in found {
                let dir_name = if dir.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    &dir
                };
                match &matcher {
                    None => {
                        let path = dir.join(segment);
                        if fsys.lstat(&path).is_ok() {
                            next.push(path);
                        }
                    }
                    Some(matcher) => {
                        // A folder that cannot be listed matches nothing.
                        let Ok(names) = fsys.read_dir(dir_name) else {
                            continue;
                        };
                        next.extend(
                            names
                                .iter()
                                .filter(|name| matcher.matches(&lossy(name)))
                                .map(|name| dir.join(name)),
                        );
                    }
                }
            }
            found = next;
        }
        Ok(found)
    }
}

fn lossy(name: &OsString) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(name.as_bytes())
}

/// The matcher of one pattern segment: `None` inside for a plain name, `None` outside for a bad
/// pattern. Go escapes with `\` and negates a class with `^`.
fn matcher(segment: &str) -> Option<Option<glob::Pattern>> {
    if !segment.contains(['*', '?', '[', '\\']) {
        return Some(None);
    }
    let mut translated = String::new();
    let mut chars = segment.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let next = chars.next()?;
                if in_class {
                    translated.push(next);
                } else {
                    translated.push_str(&glob::Pattern::escape(&next.to_string()));
                }
            }
            '[' if !in_class => {
                in_class = true;
                translated.push('[');
                if chars.next_if_eq(&'^').is_some() {
                    translated.push('!');
                }
            }
            ']' => {
                in_class = false;
                translated.push(']');
            }
            // Two stars mean one here; the library reads them as any depth.
            '*' if !in_class && translated.ends_with('*') && !translated.ends_with("[*") => {}
            c => translated.push(c),
        }
    }
    glob::Pattern::new(&translated).ok().map(Some)
}

struct Walker<'a, 'o, E> {
    service: &'a Service,
    target: &'a Target,
    options: &'a WalkOptions<'o>,
    visit: &'a mut dyn FnMut(Entry) -> Result<Flow, E>,
    files: usize,
}

impl<E: From<FileError>> Walker<'_, '_, E> {
    /// One folder's names; a denied subfolder lists empty under `skip_unreadable`.
    fn entries(&self, dir: &Path, under: &Path) -> Result<Vec<OsString>, FileError> {
        match self.target.fsys.read_dir(dir) {
            Ok(names) => Ok(names),
            Err(e)
                if self.options.skip_unreadable
                    && !under.as_os_str().is_empty()
                    && e.kind() == io::ErrorKind::PermissionDenied =>
            {
                Ok(Vec::new())
            }
            Err(e) => Err(self.target.fail("walk", e)),
        }
    }

    /// `Ok(false)` ends the whole walk.
    fn dir(&mut self, dir: &Path, under: &Path, depth: usize) -> Result<bool, E> {
        for leaf in self.entries(dir, under)? {
            let path = dir.join(&leaf);
            let relative = under.join(&leaf);
            let meta = match self.target.fsys.lstat(&path) {
                Ok(meta) => meta,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(self.target.fail("walk", e).into()),
            };
            let is_dir = meta.kind() == FileKind::Dir;
            if is_dir && self.options.skip_dir.is_some_and(|skip| skip(&relative)) {
                continue;
            }
            if !is_dir {
                self.files += 1;
                let max = self.options.max_files;
                if max > 0 && self.files > max {
                    let detail = format!("more than {max} files");
                    return Err(self.target.refuse("walk", Kind::TooMany, detail).into());
                }
            }
            let flow = (self.visit)(Entry {
                name: relative.clone().into_os_string(),
                info: self.service.info_of(&meta),
            })?;
            match flow {
                Flow::SkipAll => return Ok(false),
                Flow::SkipDir if !is_dir => return Ok(true),
                Flow::SkipDir => continue,
                Flow::Continue => {}
            }
            let max = self.options.max_depth;
            if is_dir && (max == 0 || depth < max) && !self.dir(&path, &relative, depth + 1)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
