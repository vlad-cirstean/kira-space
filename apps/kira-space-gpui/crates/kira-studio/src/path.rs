//! A tree node's path: `kind:name` segments joined by `/`, names percent-encoded as
//! `encodeURIComponent` writes them.

/// The kind and decoded name of the last segment.
pub fn tail(path: &str) -> Option<(&str, String)> {
    let last = path.rsplit('/').next()?;
    let (kind, name) = last.split_once(':')?;
    Some((kind, decode(name)))
}

/// The decoded names of every segment above the last.
pub fn parents(path: &str) -> Vec<String> {
    let mut names: Vec<String> = path
        .split('/')
        .filter_map(|segment| segment.split_once(':'))
        .map(|(_, name)| decode(name))
        .collect();
    names.pop();
    names
}

/// The kinds that make up an object's SQL or Mongo name; databases and groups do not.
const NAMED: [&str; 7] = [
    "schema",
    "table",
    "view",
    "matview",
    "sequence",
    "function",
    "collection",
];

/// `schema.table` of a path, built here, never asked of the engine.
pub fn qualified_name(path: &str) -> String {
    path.split('/')
        .filter_map(tail)
        .filter(|(kind, _)| NAMED.contains(kind))
        .map(|(_, name)| name)
        .collect::<Vec<_>>()
        .join(".")
}

/// `decodeURIComponent` of a segment's name.
pub fn decode(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| name.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
