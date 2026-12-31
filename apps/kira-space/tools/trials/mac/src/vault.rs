//! The sealed values of a `kira.db` copy: opened, counted and dropped.

use std::path::Path;

use crate::Key;

/// How many sealed values the file holds and how many the key opens.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub opened: usize,
    pub total: usize,
}

impl std::fmt::Display for Count {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "decrypts: {} of {}", self.opened, self.total)
    }
}

#[cfg(feature = "db")]
mod open {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    use rusqlite::{Connection, OpenFlags};

    use super::{Count, Key, Path};

    /// Table, the SQL giving (scope, sealed value) of its sealed column.
    const SEALED: [(&str, &str); 4] = [
        ("secret_values", "SELECT scope, value FROM secret_values"),
        (
            "connections",
            "SELECT 'mask-key', mask_correlation_key FROM connections WHERE mask_correlation_key <> ''",
        ),
        (
            "api_variable_history",
            "SELECT 'variable-history', secret_value FROM api_variable_history WHERE secret_value IS NOT NULL",
        ),
        (
            "environment_variable_history",
            "SELECT 'variable-history', secret_value FROM environment_variable_history WHERE secret_value IS NOT NULL",
        ),
    ];

    fn opens(key: &LessSafeKey, scope: &str, stored: &str) -> bool {
        const PREFIX: &str = "kira:v3:";
        let Some(mut raw) = stored
            .strip_prefix(PREFIX)
            .and_then(|b64| STANDARD.decode(b64).ok())
        else {
            return false;
        };
        let Some((nonce, sealed)) = raw.split_at_mut_checked(12) else {
            return false;
        };
        let Ok(nonce) = Nonce::try_assume_unique_for_key(nonce) else {
            return false;
        };
        let aad = Aad::from(format!("{PREFIX}{scope}"));
        let Ok(plain) = key.open_in_place(nonce, aad, sealed) else {
            return false;
        };
        plain.fill(0);
        true
    }

    pub fn count(path: &Path, key: &Key) -> Result<Count, rusqlite::Error> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let unbound = UnboundKey::new(&AES_256_GCM, key.bytes()).expect("32 bytes");
        let key = LessSafeKey::new(unbound);
        let mut count = Count::default();
        for (table, select) in SEALED {
            if !db.table_exists(None, table)? {
                continue;
            }
            let mut statement = db.prepare(select)?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let (scope, stored): (String, String) = (row.get(0)?, row.get(1)?);
                count.total += 1;
                count.opened += usize::from(opens(&key, &scope, &stored));
            }
        }
        Ok(count)
    }
}

#[cfg(feature = "db")]
pub use open::count;

#[cfg(not(feature = "db"))]
pub fn count(_: &Path, _: &Key) -> Result<Count, std::io::Error> {
    Err(std::io::Error::other("built without SQLite"))
}
