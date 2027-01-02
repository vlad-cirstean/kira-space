//! The key, the cipher, the scopes and their status.

#![forbid(unsafe_code)]

mod cipher;
mod key;
mod keyring;
mod program;
pub mod rows;
mod scope;
mod sql;

use std::sync::Arc;

use kira_service::{Ctx, ServiceError, codes};
use kira_wire::Secret;
use kira_wire::secrets::Status;
use tokio::sync::{OnceCell, oneshot};

pub use cipher::{Cipher, ENVELOPE_PREFIX, Plain};
pub use key::{KEY_BYTES, Key};
pub use keyring::{KeyAnswer, KeySource, Keyring, Loaded, unread_status};
pub use program::ProgramKeys;
pub use scope::Scope;

/// The key of one backend, read on first use and once for all callers: a prompt must not hold the
/// start.
pub struct Secrets(Arc<Held>);

struct Held {
    keyring: Keyring,
    cipher: OnceCell<Cipher>,
}

impl Held {
    async fn read(&self, ctx: Ctx) -> Result<(), ServiceError> {
        self.cipher
            .get_or_try_init(|| async { Ok(Cipher::new(self.keyring.load(&ctx).await?)) })
            .await
            .map(|_| ())
    }
}

impl Secrets {
    pub fn new(keyring: Keyring) -> Self {
        Self(Arc::new(Held {
            keyring,
            cipher: OnceCell::new(),
        }))
    }

    /// The cipher if the key was already asked for, for a caller that may not wait.
    pub fn loaded(&self) -> Option<&Cipher> {
        self.0.cipher.get()
    }

    /// The status for a caller that may not wait: unavailable, with why, until the key was read.
    pub fn loaded_status(&self) -> Status {
        match self.loaded() {
            Some(cipher) => cipher.status().clone(),
            None => Status {
                reason: Some("the storage key has not been read".to_owned()),
                ..Status::default()
            },
        }
    }

    /// The cipher. It fails only while the key cannot be asked for; a refused key is an answer,
    /// kept for the life of the process.
    ///
    /// The read belongs to no caller: one that stops waiting does not cancel a prompt that a
    /// person may be answering.
    pub async fn cipher(&self, ctx: &Ctx) -> Result<&Cipher, ServiceError> {
        if let Some(cipher) = self.0.cipher.get() {
            return Ok(cipher);
        }
        let (done, read) = oneshot::channel();
        let (held, own) = (self.0.clone(), ctx.detached());
        ctx.spawn("storage key", async move {
            // The caller may have stopped waiting.
            done.send(held.read(own).await).ok();
            Ok(())
        });
        let lost = || ServiceError::new(codes::INTERNAL, "storage key: the read was lost");
        tokio::select! {
            answer = read => answer.map_err(|_| lost())??,
            () = ctx.cancelled() => {
                return Err(ServiceError::new(codes::CANCELLED, "storage key: cancelled"));
            }
        }
        self.0.cipher.get().ok_or_else(lost)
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
mod program_tests;
#[cfg(test)]
mod tests;
