//! Text rules for slash paths. No file access.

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
