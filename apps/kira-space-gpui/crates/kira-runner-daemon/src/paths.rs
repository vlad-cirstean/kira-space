//! Where the daemon's sockets live: in the state folder, or in a short folder of its own when
//! that path is too long for a unix socket.

use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use tokio::net::UnixListener;

/// The longest unix socket path that binds everywhere: macOS caps it at 104 bytes with the NUL.
const MAX_SOCK_PATH: usize = 103;
const FALLBACK_PREFIX: &str = "kira-run-";

fn fits(path: &Path) -> bool {
    path.as_os_str().as_bytes().len() <= MAX_SOCK_PATH
}

pub(crate) fn private(path: &Path) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

/// The 0700 folder for sockets of `state`, keyed by it, so one daemon always lands in the same
/// place. A folder that is already there is used only when it is a real one of this user.
fn short_dir(state: &Path) -> io::Result<PathBuf> {
    let hash = kira_base::digest::sha256_hex(state.as_os_str().as_bytes());
    let name = format!("{FALLBACK_PREFIX}{}", &hash[..8]);
    let dir = std::env::temp_dir().join(name);
    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let found = std::fs::symlink_metadata(&dir)?;
    if !found.is_dir() || found.uid() != rustix::process::getuid().as_raw() {
        let why = format!("runner: socket dir {} is not ours", dir.display());
        return Err(io::Error::other(why));
    }
    private(&dir)?;
    Ok(dir)
}

/// Binds a 0600 unix socket for `state`: `name` inside it, else `short` inside the fallback
/// folder. The caller holds the daemon's lock, so a socket file already there is stale.
pub(crate) fn listen(state: &Path, name: &str, short: &str) -> io::Result<(UnixListener, PathBuf)> {
    let mut path = state.join(name);
    if !fits(&path) {
        path = short_dir(state)?.join(short);
        if !fits(&path) {
            let why = format!("runner: socket path {} too long", path.display());
            return Err(io::Error::other(why));
        }
    }
    remove(&path)?;
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    Ok((listener, path))
}

/// Removes a file; one that is not there is no error.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
