//! The key, the cipher, the scopes and their status.

#![forbid(unsafe_code)]

mod cipher;
mod key;
mod keyring;
mod scope;

use kira_service::{Ctx, ServiceError};
use kira_wire::Secret;
use kira_wire::secrets::Status;
use tokio::sync::OnceCell;

pub use cipher::{Cipher, ENVELOPE_PREFIX, Plain};
pub use key::{KEY_BYTES, Key};
pub use keyring::{KeyError, KeySource, Keyring, Loaded};
pub use scope::Scope;

/// The key of one backend, read on first use and once for all callers: a prompt must not hold the
/// start.
pub struct Secrets {
    keyring: Keyring,
    cipher: OnceCell<Cipher>,
}

impl Secrets {
    pub fn new(keyring: Keyring) -> Self {
        Self {
            keyring,
            cipher: OnceCell::new(),
        }
    }

    /// The cipher. It fails only while the key cannot be asked for; a refused key is an answer, kept
    /// for the life of the process.
    pub async fn cipher(&self, ctx: &Ctx) -> Result<&Cipher, ServiceError> {
        self.cipher
            .get_or_try_init(|| async { Ok(Cipher::new(self.keyring.load(ctx).await?)) })
            .await
    }

    pub async fn status(&self, ctx: &Ctx) -> Result<Status, ServiceError> {
        Ok(self.cipher(ctx).await?.status().clone())
    }

    /// The key as the Go program takes it: base64, empty when there is none.
    pub async fn wire_key(&self, ctx: &Ctx) -> Result<Secret, ServiceError> {
        Ok(self.cipher(ctx).await?.wire_key())
    }
}

#[cfg(test)]
mod tests;
