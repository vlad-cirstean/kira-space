use kira_core::ids::new_uuid;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use sha2::{Digest as _, Sha256};

use super::CellFormat;
use super::timestamp::iso_utc;
use crate::mask::CROCKFORD;

/// The values a developer types by hand. Only `Now` depends on the format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generator {
    Uuid,
    Ulid,
    Token,
    Now,
}

/// Uniform random bytes: a UUID has fixed version bits, so two are hashed.
fn random<const N: usize>() -> [u8; N] {
    let digest = Sha256::digest(format!("{}{}", new_uuid(), new_uuid()));
    std::array::from_fn(|i| digest[i])
}

/// `len` Crockford characters of the low `len * 5` bits of `value`.
fn crockford(value: u128, len: u32) -> impl Iterator<Item = char> {
    (0..len)
        .rev()
        .map(move |i| char::from(CROCKFORD[(value >> (i * 5) & 31) as usize]))
}

/// A 48-bit millisecond time in 10 characters, then 80 random bits in 16.
fn ulid(now_ms: i64) -> String {
    let mut bytes = [0u8; 16];
    bytes[6..].copy_from_slice(&random::<10>());
    crockford(now_ms.max(0) as u128, 10)
        .chain(crockford(u128::from_be_bytes(bytes), 16))
        .collect()
}

impl Generator {
    pub const ALL: [Self; 4] = [Self::Uuid, Self::Ulid, Self::Token, Self::Now];

    pub fn id(self) -> &'static str {
        match self {
            Self::Uuid => "uuid",
            Self::Ulid => "ulid",
            Self::Token => "token",
            Self::Now => "now",
        }
    }

    pub fn label(self) -> Message {
        match self {
            Self::Uuid => studio::CELL_EDITOR_GENERATE_UUID_LABEL,
            Self::Ulid => studio::CELL_EDITOR_GENERATE_ULID_LABEL,
            Self::Token => studio::CELL_EDITOR_GENERATE_TOKEN_LABEL,
            Self::Now => common::NOW_STATUS,
        }
    }

    pub fn hint(self) -> Message {
        match self {
            Self::Uuid => studio::CELL_EDITOR_GENERATE_UUID_DESCRIPTION,
            Self::Ulid => studio::CELL_EDITOR_GENERATE_ULID_DESCRIPTION,
            Self::Token => studio::CELL_EDITOR_GENERATE_TOKEN_DESCRIPTION,
            Self::Now => studio::CELL_EDITOR_GENERATE_NOW_DESCRIPTION,
        }
    }

    pub fn run(self, format: CellFormat, now_ms: i64) -> String {
        match self {
            Self::Uuid => new_uuid(),
            Self::Ulid => ulid(now_ms),
            Self::Token => random::<16>().iter().map(|b| format!("{b:02x}")).collect(),
            Self::Now => match format {
                CellFormat::EpochSeconds => now_ms.div_euclid(1000).to_string(),
                CellFormat::EpochMillis => now_ms.to_string(),
                _ => iso_utc(now_ms),
            },
        }
    }
}
