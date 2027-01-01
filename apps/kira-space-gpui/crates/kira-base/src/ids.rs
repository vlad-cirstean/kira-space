//! The one place ids are minted: UUIDv7 for keys, prefixed random handles for what a user
//! touches. Mirrors Go's `internal/ids`.

use uuid::Uuid;

use crate::random;

/// Crockford base32 lowercase: no i, l, o, u look-alikes. 32 letters, so a random byte maps to one
/// with a mask and no bias.
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

pub const MAX_CLIENT_ID_BYTES: usize = 64;

/// A UUIDv7 for a key or machine identifier: it sorts by creation time.
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// A random (v4) UUID, for what the user sees as an opaque id.
pub fn new_user_uuid() -> String {
    Uuid::new_v4().to_string()
}

/// A hyphenated UUID of any version, so that stored v4 ids pass.
pub fn is_uuid(text: &str) -> bool {
    text.len() == 36 && Uuid::try_parse(text).is_ok()
}

/// `n` random alphabet letters, for a short reference in text; never a key.
pub fn token(n: usize) -> Result<String, random::Error> {
    let mut raw = vec![0; n];
    getrandom::fill(&mut raw)?;
    Ok(raw
        .iter()
        .map(|&byte| char::from(ALPHABET[usize::from(byte & 31)]))
        .collect())
}

/// A safe client-minted opaque id: 1 to 64 bytes of `[A-Za-z0-9_:-]`.
pub fn is_client_id(text: &str) -> bool {
    (1..=MAX_CLIENT_ID_BYTES).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-'))
}

/// Finds a prefixed handle inside text.
pub const PATTERN: &str = r"\b(?:wt|shot|tui|sbx|tmp|dtc|frn|exm)_[0-9a-hjkmnp-tv-z]{10,21}\b";

/// The registered handle prefixes, the same table as `packages/shared/ids.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    /// An ADE worktree folder name.
    Worktree,
    /// A proof shot folder handle.
    Shot,
    /// A TUI launch file stem.
    Tui,
    /// A sandbox scratch folder name.
    Sandbox,
    /// A partial download file suffix.
    Temp,
    /// A Docker temporary container name suffix.
    DockerTemp,
    /// A flow test run tag used in Docker names.
    FlowRun,
    /// A database MCP limit exemption id.
    Exemption,
}

impl Prefix {
    /// The text before the underscore and the length of what follows it.
    const fn spec(self) -> (&'static str, usize) {
        match self {
            Self::Worktree => ("wt", 10),
            Self::Shot => ("shot", 12),
            Self::Tui => ("tui", 12),
            Self::Sandbox => ("sbx", 12),
            Self::Temp => ("tmp", 12),
            Self::DockerTemp => ("dtc", 12),
            Self::FlowRun => ("frn", 12),
            Self::Exemption => ("exm", 12),
        }
    }

    /// A new `<prefix>_<body>` handle.
    pub fn mint(self) -> Result<String, random::Error> {
        let (name, size) = self.spec();
        Ok(format!("{name}_{}", token(size)?))
    }

    /// Whether `text` is exactly one handle of this prefix.
    pub fn owns(self, text: &str) -> bool {
        let (name, size) = self.spec();
        text.strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|body| body.len() == size && body.bytes().all(|b| ALPHABET.contains(&b)))
    }
}
