//! The storage key: 32 bytes, zeroed on drop and hidden from `Debug`.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_wire::Secret;
use zeroize::Zeroizing;

pub const KEY_BYTES: usize = 32;

pub struct Key(Zeroizing<[u8; KEY_BYTES]>);

impl Key {
    /// `None` when `bytes` is not exactly [`KEY_BYTES`] long. A key of another length is refused,
    /// never replaced: stored values depend on the old one.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut key = Zeroizing::new([0; KEY_BYTES]);
        (bytes.len() == KEY_BYTES).then(|| {
            key.copy_from_slice(bytes);
            Self(key)
        })
    }

    /// The key as it crosses the pipe between the two programs: standard base64.
    pub fn from_wire(secret: &Secret) -> Option<Self> {
        let bytes = Zeroizing::new(STANDARD.decode(&secret.0).ok()?);
        Self::from_bytes(&bytes)
    }

    pub fn to_wire(&self) -> Secret {
        Secret(STANDARD.encode(*self.0))
    }

    pub(crate) fn bytes(&self) -> &[u8; KEY_BYTES] {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}
