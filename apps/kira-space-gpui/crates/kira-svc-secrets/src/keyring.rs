//! Where the key comes from. On macOS the Go program reads the Keychain and hands the key over the
//! private pipe between the two; this program never reads or creates the item.

use std::fmt;
use std::sync::Arc;

use kira_messages::messages::catalog::backend::{
    CORE_SECRETS_DARWIN_UNAVAILABLE_BODY, CORE_SECRETS_OTHER_PLATFORM_UNAVAILABLE_BODY,
};
use kira_messages::text::backend::CoreSecretsLinuxUnavailableBody;
use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_wire::secrets::Status;
use sha2::{Digest as _, Sha256};

use crate::key::Key;

const BACKEND_KEYCHAIN: &str = "keychain";
const BACKEND_BASIC_TEXT: &str = "basic_text";
const BACKEND_UNAVAILABLE: &str = "unavailable";

const INSECURE_VARIABLE: &str = "KIRA_INSECURE_SECRETS";

/// Hardcoded on purpose: obfuscation under a key anyone can read, not encryption, as Chromium's
/// `basic_text`. A file-backed keyring would look more secure than it is and would need a
/// passphrase prompt in a headless container.
const INSECURE_KEY_MATERIAL: &[u8] = b"kira-studio:v2:insecure-development-key";

/// Why the program that holds the key gave none.
#[derive(Debug)]
pub enum KeyError {
    /// The item is missing, locked, refused or of another length. It is not asked for again.
    Refused,
    /// The program could not be asked; the next use asks again.
    Unreachable(ServiceError),
}

/// The program that reads the Keychain item.
pub trait KeySource: Send + Sync + 'static {
    fn read(&self, ctx: Ctx) -> BoxFuture<'static, Result<Key, KeyError>>;
}

/// What the key's place answered.
pub struct Loaded {
    pub status: Status,
    pub key: Option<Key>,
}

impl fmt::Debug for Loaded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Loaded")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

fn available(backend: &str, insecure_fallback: bool, key: Key) -> Loaded {
    Loaded {
        status: Status {
            available: true,
            backend: backend.to_owned(),
            insecure_fallback,
            reason: None,
        },
        key: Some(key),
    }
}

fn unavailable(reason: String) -> Loaded {
    Loaded {
        status: Status {
            available: false,
            backend: BACKEND_UNAVAILABLE.to_owned(),
            insecure_fallback: false,
            reason: Some(reason),
        },
        key: None,
    }
}

enum Place {
    Program(Arc<dyn KeySource>),
    Insecure,
    NoKeychain,
    NoLinuxKeyring,
    OtherPlatform,
}

pub struct Keyring(Place);

impl Keyring {
    /// The key's place on `os` (a `std::env::consts::OS` value). `insecure` is the value of
    /// `KIRA_INSECURE_SECRETS`, read on Linux only; empty, `0` and `false` are off. `program`
    /// serves macOS.
    pub fn probe(os: &str, insecure: &str, program: Option<Arc<dyn KeySource>>) -> Self {
        Self(match os {
            "macos" => program.map_or(Place::NoKeychain, Place::Program),
            "linux" if !matches!(insecure, "" | "0" | "false") => Place::Insecure,
            "linux" => Place::NoLinuxKeyring,
            _ => Place::OtherPlatform,
        })
    }

    /// [`Keyring::probe`] of this process.
    pub fn system(program: Option<Arc<dyn KeySource>>) -> Self {
        let insecure = std::env::var_os(INSECURE_VARIABLE).unwrap_or_default();
        Self::probe(std::env::consts::OS, &insecure.to_string_lossy(), program)
    }

    /// The development key, or none at all. For test programs: no system store is read.
    pub fn insecure(available: bool) -> Self {
        Self::probe("linux", if available { "1" } else { "" }, None)
    }

    pub(crate) async fn load(&self, ctx: &Ctx) -> Result<Loaded, ServiceError> {
        let darwin = || unavailable(CORE_SECRETS_DARWIN_UNAVAILABLE_BODY.text().to_owned());
        Ok(match &self.0 {
            Place::Program(program) => match program.read(ctx.clone()).await {
                Ok(key) => available(BACKEND_KEYCHAIN, false, key),
                Err(KeyError::Refused) => darwin(),
                Err(KeyError::Unreachable(error)) => return Err(error),
            },
            Place::NoKeychain => darwin(),
            Place::Insecure => {
                let sum = Sha256::digest(INSECURE_KEY_MATERIAL);
                match Key::from_bytes(&sum) {
                    Some(key) => available(BACKEND_BASIC_TEXT, true, key),
                    None => unavailable(linux_unavailable()),
                }
            }
            Place::NoLinuxKeyring => unavailable(linux_unavailable()),
            Place::OtherPlatform => unavailable(
                CORE_SECRETS_OTHER_PLATFORM_UNAVAILABLE_BODY
                    .text()
                    .to_owned(),
            ),
        })
    }
}

fn linux_unavailable() -> String {
    CoreSecretsLinuxUnavailableBody {
        variable: &INSECURE_VARIABLE,
    }
    .to_string()
}
