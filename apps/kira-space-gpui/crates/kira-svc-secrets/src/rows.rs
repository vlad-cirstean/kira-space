//! `secret_values`: sealed values by scope, owner and name, and their one reader and writer. The
//! calls take a connection, so a caller seals inside its own transaction.

use std::collections::{BTreeMap, HashMap};

use kira_service::ServiceError;
use kira_svc_store::Connection;

use crate::cipher::{Cipher, Plain};
use crate::scope::Scope;
use crate::sql;

/// One owner's values, opened at once.
#[derive(Debug, Default)]
pub struct Opened {
    pub values: BTreeMap<String, Plain>,
    /// The names whose value did not open, with why.
    pub unreadable: BTreeMap<String, String>,
}

/// Seals `plain` and stores it, replacing a value of the same name.
pub fn put(
    conn: &Connection,
    cipher: &Cipher,
    scope: Scope,
    owner: &str,
    name: &str,
    plain: &str,
    now_ms: i64,
) -> Result<(), ServiceError> {
    let sealed = cipher.encrypt(scope, plain)?;
    conn.execute(
        sql::SECRET_PUT,
        (scope.as_str(), owner, name, sealed, now_ms),
    )?;
    Ok(())
}

/// An absent name is no error.
pub fn delete(
    conn: &Connection,
    scope: Scope,
    owner: &str,
    name: &str,
) -> Result<(), ServiceError> {
    conn.execute(sql::SECRET_DELETE, (scope.as_str(), owner, name))?;
    Ok(())
}

/// The saved names, sorted, never their values.
pub fn names(conn: &Connection, scope: Scope, owner: &str) -> Result<Vec<String>, ServiceError> {
    let mut statement = conn.prepare(sql::SECRET_NAMES)?;
    let names = statement
        .query_map((scope.as_str(), owner), |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(names)
}

/// Owner to the names with a saved value.
pub fn owners(
    conn: &Connection,
    scope: Scope,
) -> Result<HashMap<String, Vec<String>>, ServiceError> {
    let mut statement = conn.prepare(sql::SECRET_OWNERS)?;
    let rows = statement.query_map([scope.as_str()], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut owners: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (owner, name) = row?;
        owners.entry(owner).or_default().push(name);
    }
    Ok(owners)
}

/// A value that does not open is named, and the others are answered.
pub fn open(
    conn: &Connection,
    cipher: &Cipher,
    scope: Scope,
    owner: &str,
) -> Result<Opened, ServiceError> {
    let mut statement = conn.prepare(sql::SECRET_VALUES)?;
    let rows = statement.query_map((scope.as_str(), owner), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut opened = Opened::default();
    for row in rows {
        let (name, sealed) = row?;
        match cipher.decrypt(scope, &sealed) {
            Ok(plain) => {
                opened.values.insert(name, plain);
            }
            Err(error) => {
                opened.unreadable.insert(name, error.message);
            }
        }
    }
    Ok(opened)
}

#[cfg(test)]
mod tests {
    use kira_svc_store::testkit;

    use super::*;

    #[test]
    fn the_statements_of_this_crate_prepare() {
        testkit::check(sql::ALL).unwrap();
    }
}
