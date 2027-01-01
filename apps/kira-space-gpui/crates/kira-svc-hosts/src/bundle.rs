//! The archive a container unpacks at `/`: the runner program under its version, and the two links
//! to it (`kira-git` is the same program, told apart by its name). The same input gives the same
//! bytes.

use std::io;

use tar::{Builder, EntryType, Header};

use crate::container::{HOST_UID, OPT_DIR, programs_dir, runner_path};

const LINKS: [&str; 2] = ["kira-runner", "kira-git"];

fn header(kind: EntryType, mode: u32, size: u64) -> Header {
    let mut header = Header::new_gnu();
    header.set_entry_type(kind);
    header.set_mode(mode);
    header.set_size(size);
    header.set_uid(HOST_UID);
    header.set_gid(HOST_UID);
    header.set_mtime(0);
    header
}

/// Archive paths are relative to `/`.
fn relative(path: &str) -> &str {
    path.trim_start_matches('/')
}

pub fn archive(version: &str, program: &[u8]) -> io::Result<Vec<u8>> {
    let target = runner_path(version);
    let programs = programs_dir();
    let mut out = Builder::new(Vec::new());
    for dir in [
        OPT_DIR.to_owned(),
        format!("{OPT_DIR}/bin"),
        programs.clone(),
        format!("{programs}/{version}"),
    ] {
        let mut entry = header(EntryType::Directory, 0o755, 0);
        out.append_data(&mut entry, format!("{}/", relative(&dir)), io::empty())?;
    }
    let size = u64::try_from(program.len()).map_err(io::Error::other)?;
    let mut entry = header(EntryType::Regular, 0o755, size);
    out.append_data(&mut entry, relative(&target), program)?;
    for name in LINKS {
        let mut entry = header(EntryType::Symlink, 0o777, 0);
        out.append_link(
            &mut entry,
            format!("{}/bin/{name}", relative(OPT_DIR)),
            &target,
        )?;
    }
    out.into_inner()
}
