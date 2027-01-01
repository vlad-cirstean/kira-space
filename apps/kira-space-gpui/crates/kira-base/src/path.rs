//! Text rules for slash paths, and where the Kira home is. No file access.

use std::path::PathBuf;

/// The Kira home: `KIRA_SPACE_HOME` when set, else `.kira-space` in the user's home. `None`
/// without either.
pub fn space_home() -> Option<PathBuf> {
    std::env::var_os("KIRA_SPACE_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".kira-space")))
}

/// The shortest spelling of a slash path by its text alone, as Go's `path.Clean`.
pub fn clean(path: &[u8]) -> Vec<u8> {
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
