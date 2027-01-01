//! Bearer tokens, as Go's `internal/tokenauth`: random base64url on the wire, salted SHA-256 at
//! rest, compared in constant time. Nothing here stores anything.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;

use crate::random;

const TOKEN_BYTES: usize = 32;
const SALT_BYTES: usize = 16;

/// The server a persisted grant belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Agent,
    Db,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Db => "db",
        }
    }
}

/// A token as it goes to its holder. Its text is in no `Debug` output.
pub struct Secret(String);

impl Secret {
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// What is kept of a token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub salt: Vec<u8>,
    pub hash: Vec<u8>,
}

fn hash(token: &[u8], salt: &[u8]) -> Vec<u8> {
    Sha256::new()
        .chain_update(salt)
        .chain_update(token)
        .finalize()
        .to_vec()
}

/// A new token and what to keep of it.
pub fn mint() -> Result<(Secret, Stored), random::Error> {
    let token = random::bytes::<TOKEN_BYTES>()?;
    let salt = random::bytes::<SALT_BYTES>()?.to_vec();
    let stored = Stored {
        hash: hash(&token, &salt),
        salt,
    };
    Ok((Secret(URL_SAFE_NO_PAD.encode(token)), stored))
}

impl Stored {
    /// Text that does not decode is still hashed and compared, so it takes as long.
    pub fn verify(&self, presented: &str) -> bool {
        let token = URL_SAFE_NO_PAD.decode(presented).unwrap_or_default();
        hash(&token, &self.salt).ct_eq(&self.hash).into()
    }
}
