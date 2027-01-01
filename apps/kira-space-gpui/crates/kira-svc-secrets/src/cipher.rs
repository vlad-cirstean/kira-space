//! AES-256-GCM under the one key, in a `kira:v3:` envelope of nonce, ciphertext and tag.

use std::fmt;

use aes_gcm::aead::{Aead as _, Payload};
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_messages::messages::catalog::backend::CORE_SECRETS_UNKNOWN_ENVELOPE_BODY;
use kira_messages::text::backend::{CoreSecretsDecryptFailedError, CoreSecretsNonceFailedError};
use kira_service::{ServiceError, codes};
use kira_wire::Secret;
use kira_wire::secrets::Status;
use zeroize::Zeroizing;

use crate::key::Key;
use crate::keyring::Loaded;
use crate::scope::Scope;

/// `kira:v1:` and `kira:v2:` values are refused; there is no second read path.
pub const ENVELOPE_PREFIX: &str = "kira:v3:";

const NONCE_BYTES: usize = 12;

/// An opened value, zeroed on drop and hidden from `Debug`.
pub struct Plain(Zeroizing<String>);

impl Plain {
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Plain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}

/// Its status never changes.
pub struct Cipher {
    status: Status,
    key: Option<Key>,
    aead: Option<Aes256Gcm>,
}

impl Cipher {
    pub fn new(loaded: Loaded) -> Self {
        let Loaded { status, key } = loaded;
        let backend = status.backend.as_str();
        if status.insecure_fallback {
            tracing::warn!(
                scope = "secrets",
                backend,
                available = status.available,
                note = " — Linux development fallback (KIRA_INSECURE_SECRETS=1): credentials are \
                        obfuscated with a hardcoded key, not a real keychain",
                "secret storage"
            );
        } else {
            tracing::info!(
                scope = "secrets",
                backend,
                available = status.available,
                "secret storage"
            );
        }
        let aead = key
            .as_ref()
            .and_then(|key| Aes256Gcm::new_from_slice(key.bytes()).ok());
        Self { status, key, aead }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub(crate) fn wire_key(&self) -> Secret {
        self.key.as_ref().map(Key::to_wire).unwrap_or_default()
    }

    fn aead(&self) -> Result<&Aes256Gcm, ServiceError> {
        self.aead.as_ref().ok_or_else(|| {
            let reason = self.status.reason.clone().unwrap_or_default();
            ServiceError::new(codes::SECRET_STORE, reason)
        })
    }

    pub fn encrypt(&self, scope: Scope, plain: &str) -> Result<String, ServiceError> {
        let aead = self.aead()?;
        let nonce = kira_base::random::bytes::<NONCE_BYTES>()
            .map_err(|error| nonce_failed(&error.to_string()))?;
        let payload = Payload {
            msg: plain.as_bytes(),
            aad: &scope.aad(),
        };
        let sealed = aead
            .encrypt(&Nonce::from(nonce), payload)
            .map_err(|error| nonce_failed(&error.to_string()))?;
        let mut raw = nonce.to_vec();
        raw.extend_from_slice(&sealed);
        Ok(format!("{ENVELOPE_PREFIX}{}", STANDARD.encode(raw)))
    }

    /// A value without the envelope is an error naming the problem, never returned as it is.
    pub fn decrypt(&self, scope: Scope, stored: &str) -> Result<Plain, ServiceError> {
        let body = stored.strip_prefix(ENVELOPE_PREFIX).ok_or_else(|| {
            ServiceError::text(
                codes::SECRET_STORE,
                CORE_SECRETS_UNKNOWN_ENVELOPE_BODY.text(),
            )
        })?;
        let aead = self.aead()?;
        // Go's decoder skips line ends.
        let body: String = body.chars().filter(|c| !matches!(c, '\r' | '\n')).collect();
        let raw = STANDARD
            .decode(body)
            .map_err(|error| decrypt_failed(&error.to_string()))?;
        let Some((nonce, sealed)) = raw.split_first_chunk::<NONCE_BYTES>() else {
            return Err(decrypt_failed("ciphertext too short"));
        };
        let payload = Payload {
            msg: sealed,
            aad: &scope.aad(),
        };
        let plain = aead
            .decrypt(&Nonce::from(*nonce), payload)
            .map(Zeroizing::new)
            .map_err(|_| decrypt_failed("cipher: message authentication failed"))?;
        let text = std::str::from_utf8(&plain)
            .map_err(|error| decrypt_failed(&error.to_string()))?
            .to_owned();
        Ok(Plain(Zeroizing::new(text)))
    }
}

fn nonce_failed(detail: &str) -> ServiceError {
    ServiceError::text(
        codes::SECRET_STORE,
        CoreSecretsNonceFailedError { detail: &detail },
    )
}

fn decrypt_failed(detail: &str) -> ServiceError {
    ServiceError::text(
        codes::SECRET_STORE,
        CoreSecretsDecryptFailedError { detail: &detail },
    )
}
