//! Trial: the app's keychain item and Touch ID from Rust.

#[cfg(target_os = "macos")]
pub mod keychain;
#[cfg(target_os = "macos")]
pub mod touchid;
pub mod vault;

/// The item the Go program made. Only ever read.
pub const APP_SERVICE: &str = "Kira Space Secrets";
pub const APP_ACCOUNT: &str = "Kira Space";
/// The item the Go peer makes for the trial.
pub const TRIAL_SERVICE: &str = "Kira Space Trial";
pub const TRIAL_ACCOUNT: &str = "Kira Space Trial";

pub const KEY_LEN: usize = 32;

/// The key. No `Debug` and no `Display`: it is never written anywhere.
/// Without `db` nothing decrypts, so the bytes are not kept.
pub struct Key(#[cfg(feature = "db")] [u8; KEY_LEN]);

impl Key {
    pub fn new(bytes: &[u8]) -> Result<Self, ReadError> {
        let _key: [u8; KEY_LEN] = bytes
            .try_into()
            .map_err(|_| ReadError::WrongLength(bytes.len()))?;
        Ok(Self(
            #[cfg(feature = "db")]
            _key,
        ))
    }

    #[cfg(feature = "db")]
    pub(crate) fn bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

/// Why there is no key. None of these may lead to a new key while sealed values exist.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    Missing,
    /// The person refused, or the item's access list did. A read with prompts off also gets this,
    /// so it does not prove that anyone was asked.
    Refused(i32),
    /// A prompt was needed and could not be shown: locked keychain, or prompts switched off.
    Locked(i32),
    WrongLength(usize),
    Other(i32),
}

impl ReadError {
    /// From a Security framework result code.
    pub fn from_status(status: i32) -> Self {
        match status {
            -25300 => Self::Missing,
            -128 | -25293 => Self::Refused(status),
            -25308 | -25315 => Self::Locked(status),
            _ => Self::Other(status),
        }
    }
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("no such item"),
            Self::Refused(code) => write!(f, "refused (code {code})"),
            Self::Locked(code) => write!(f, "locked or no prompt allowed (code {code})"),
            Self::WrongLength(len) => write!(f, "item has {len} bytes, not {KEY_LEN}"),
            Self::Other(code) => write!(f, "keychain error (code {code})"),
        }
    }
}

impl std::error::Error for ReadError {}
