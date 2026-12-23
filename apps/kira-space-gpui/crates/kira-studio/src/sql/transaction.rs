//! What a console's runs leave open on their session.
//!
//! A transaction lives on the connection's session, shared by every console tab on one connection
//! and database, so it ends when the last of those tabs closes.

use std::collections::HashMap;

use serde_json::Value;

const ER_PARSE_ERROR: u64 = 1064;

/// MySQL and MariaDB commit an open transaction before these, whether or not they succeed.
const IMPLICIT_COMMIT: &[&str] = &[
    "create",
    "alter",
    "drop",
    "truncate",
    "rename",
    "grant",
    "revoke",
    "analyze",
    "optimize",
    "repair",
    "check table",
    "checksum",
    "flush",
    "reset",
    "lock",
    "unlock",
    "install",
    "uninstall",
    "cache index",
    "load index",
    "set password",
    "start replica",
    "start slave",
    "start group_replication",
    "stop replica",
    "stop slave",
    "stop group_replication",
    "change master",
    "change replication",
    "purge binary",
    "purge master",
];

/// With autocommit off these open a transaction; a procedure can leave one open too.
const TOUCHES_TABLES: &[&str] = &[
    "insert",
    "update",
    "delete",
    "replace",
    "table",
    "values",
    "load data",
    "call",
    "handler",
    "do",
];

fn is_sql(kind: &str) -> bool {
    matches!(kind, "postgres" | "mysql" | "mariadb" | "sqlite")
}

fn is_mysql(kind: &str) -> bool {
    matches!(kind, "mysql" | "mariadb")
}

/// Drops the comments and blanks before a statement.
pub fn strip_leading_comments<'a>(sql: &'a str, kind: &str) -> &'a str {
    let mut rest = sql.trim_start();
    loop {
        if rest.starts_with("--") || (is_mysql(kind) && rest.starts_with('#')) {
            rest = rest.find('\n').map_or("", |at| rest[at + 1..].trim_start());
        } else if rest.starts_with("/*") {
            rest = block_comment_end(rest, kind == "postgres")
                .map_or("", |end| rest[end..].trim_start());
        } else {
            return rest;
        }
    }
}

/// The offset after the comment at the start; only Postgres comments nest.
fn block_comment_end(sql: &str, nested: bool) -> Option<usize> {
    let bytes = sql.as_bytes();
    let (mut depth, mut i) = (0usize, 0);
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"/*" if nested || depth == 0 => {
                depth += 1;
                i += 2;
            }
            b"*/" => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// What follows the words of `phrase` at the start of `text`, matched as whole words.
fn after<'a>(text: &'a str, phrase: &str) -> Option<&'a str> {
    let mut rest = text;
    for (i, word) in phrase.split(' ').enumerate() {
        if i > 0 {
            let trimmed = rest.trim_start();
            if trimmed.len() == rest.len() {
                return None;
            }
            rest = trimmed;
        }
        rest = rest.strip_prefix(word)?;
        if rest.starts_with(is_word) {
            return None;
        }
    }
    Some(rest)
}

fn starts(text: &str, phrase: &str) -> bool {
    after(text, phrase).is_some()
}

fn has_phrase(text: &str, phrase: &str) -> bool {
    text.char_indices()
        .any(|(at, _)| !text[..at].ends_with(is_word) && starts(&text[at..], phrase))
}

fn commits_implicitly(statement: &str) -> bool {
    let temporary = starts(statement, "create temporary") || starts(statement, "drop temporary");
    !temporary
        && IMPLICIT_COMMIT
            .iter()
            .any(|phrase| starts(statement, phrase))
}

/// The value `SET autocommit` gives, when `statement` is one.
fn autocommit(statement: &str) -> Option<bool> {
    let rest = after(statement, "set")?.trim_start();
    let rest = rest
        .strip_prefix("@@session.")
        .or_else(|| rest.strip_prefix("@@"))
        .or_else(|| after(rest, "session").map(str::trim_start))
        .unwrap_or(rest);
    let value = rest
        .strip_prefix("autocommit")?
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    if ["0", "off", "false"].iter().any(|v| starts(value, v)) {
        Some(false)
    } else {
        ["1", "on", "true"]
            .iter()
            .any(|v| starts(value, v))
            .then_some(true)
    }
}

/// The id of an `XA START`, as written.
fn xa_start(statement: &str) -> Option<&str> {
    let lower = statement.to_ascii_lowercase();
    let rest = after(&lower, "xa start").or_else(|| after(&lower, "xa begin"))?;
    let from = lower.len() - rest.len();
    let mut id = statement[from..].trim_start().trim_end();
    id = id.strip_suffix(';').unwrap_or(id).trim_end();
    for tail in ["join", "resume"] {
        let cut = id.len().saturating_sub(tail.len());
        if id.is_char_boundary(cut)
            && id[cut..].eq_ignore_ascii_case(tail)
            && id[..cut].ends_with(char::is_whitespace)
        {
            id = id[..cut].trim_end();
        }
    }
    Some(id)
}

/// The connection and database a transaction lives on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub connection_id: String,
    pub path: String,
}

impl Target {
    fn session(&self) -> String {
        let database = self.path.split('/').next().unwrap_or_default();
        format!("{}\n{database}", self.connection_id)
    }
}

/// Where a failed run stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Failure {
    /// The statement the engine stopped at; `None` when none ran.
    pub index: Option<usize>,
    /// MySQL's server error number.
    pub errno: Option<u64>,
}

/// What a run reported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunOutcome {
    pub failed: Option<Failure>,
    /// The server's own transaction state, which wins over the statements.
    pub open: Option<bool>,
}

impl RunOutcome {
    /// Reads the details of a failed run's error.
    pub fn failure(details: Option<&Value>) -> Self {
        let number = |key: &str| details.and_then(|d| d.get(key)).and_then(Value::as_u64);
        Self {
            failed: Some(Failure {
                index: number("statementIndex").and_then(|n| usize::try_from(n).ok()),
                errno: number("sqlErrno"),
            }),
            open: details
                .and_then(|d| d.get("inTransaction"))
                .and_then(Value::as_bool),
        }
    }
}

/// What ends a session's transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEnd {
    pub target: Target,
    pub statements: Vec<String>,
}

#[derive(Clone, Debug)]
struct Session {
    target: Target,
    open: bool,
    /// MySQL family: `autocommit=0` is on, so the next statement opens a transaction.
    autocommit_off: bool,
    /// MySQL family: the XA transaction not yet ended for good, and whether `XA END` ran.
    xa: Option<(String, bool)>,
}

impl Session {
    fn apply(&mut self, statement: &str, kind: &str) {
        let stripped = strip_leading_comments(statement, kind);
        let lower = stripped.to_ascii_lowercase();
        let s = lower.trim_end();
        if starts(s, "begin") || starts(s, "start transaction") {
            self.open = true;
            return;
        }
        let ends = starts(s, "commit") || starts(s, "rollback");
        if starts(s, "rollback") && has_phrase(s, "to") {
            return;
        }
        // `AND CHAIN` starts the next transaction at once.
        if ends && has_phrase(s.lines().next().unwrap_or_default(), "and chain") {
            return;
        }
        if ends || starts(s, "end") || starts(s, "abort") {
            self.open = false;
            return;
        }
        if !is_mysql(kind) {
            // A savepoint outside a transaction opens one.
            if starts(s, "savepoint") {
                self.open = true;
            }
            return;
        }
        if let Some(id) = xa_start(stripped) {
            self.open = true;
            self.xa = Some((id.to_owned(), false));
        } else if starts(s, "xa end") {
            if let Some((_, ended)) = &mut self.xa {
                *ended = true;
            }
        } else if ["xa commit", "xa rollback", "xa prepare"]
            .iter()
            .any(|phrase| starts(s, phrase))
        {
            self.xa = None;
            self.open = false;
        } else if let Some(on) = autocommit(s) {
            self.autocommit_off = !on;
            // Switching autocommit on commits.
            self.open &= !on;
        } else if commits_implicitly(s) {
            self.open = false;
        } else if self.autocommit_off
            && (TOUCHES_TABLES.iter().any(|phrase| starts(s, phrase))
                || ((starts(s, "select") || starts(s, "with")) && has_phrase(s, "from")))
        {
            self.open = true;
        }
    }

    fn end_statements(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((id, ended)) = &self.xa {
            if !ended {
                out.push(format!("XA END {id}"));
            }
            out.push(format!("XA ROLLBACK {id}"));
        } else if self.open {
            out.push("ROLLBACK".to_owned());
        }
        // Left off, later commits on the pinned session would never commit.
        if self.autocommit_off {
            out.push("SET autocommit=1".to_owned());
        }
        out
    }
}

/// The sessions console tabs ran on.
#[derive(Debug, Default)]
pub struct Transactions {
    sessions: HashMap<String, Session>,
    tabs: HashMap<String, String>,
}

impl Transactions {
    /// Applies a run. A failed run applied the statements before the failing one, except the
    /// implicit commit of a MySQL statement the parser accepted.
    pub fn track(
        &mut self,
        tab_id: &str,
        kind: &str,
        target: Target,
        statements: &[String],
        outcome: RunOutcome,
    ) {
        if !is_sql(kind) {
            return;
        }
        let key = target.session();
        self.tabs.insert(tab_id.to_owned(), key.clone());
        let mut session = self.sessions.remove(&key).unwrap_or_else(|| Session {
            target: target.clone(),
            open: false,
            autocommit_off: false,
            xa: None,
        });
        session.target = target;
        let ran = outcome.failed.map_or(statements.len(), |failure| {
            failure.index.unwrap_or(0).min(statements.len())
        });
        for statement in &statements[..ran] {
            session.apply(statement, kind);
        }
        if let Some(Failure {
            index: Some(index),
            errno: Some(errno),
        }) = outcome.failed
            && is_mysql(kind)
            && errno != ER_PARSE_ERROR
            && statements.get(index).is_some_and(|statement| {
                commits_implicitly(&strip_leading_comments(statement, kind).to_ascii_lowercase())
            })
        {
            session.open = false;
        }
        if let Some(open) = outcome.open {
            session.open = open;
            if !open {
                session.xa = None;
            }
        }
        if session.open || session.autocommit_off || session.xa.is_some() {
            self.sessions.insert(key, session);
        }
    }

    /// Another tab still runs on the session, so closing this one leaves the transaction to it.
    fn shared(&self, tab_id: &str, key: &str) -> bool {
        self.tabs
            .iter()
            .any(|(id, other)| id != tab_id && other == key)
    }

    /// Whether closing this tab would end a transaction.
    pub fn has_open(&self, tab_id: &str) -> bool {
        self.tabs.get(tab_id).is_some_and(|key| {
            self.sessions
                .get(key)
                .is_some_and(|session| session.open || session.xa.is_some())
                && !self.shared(tab_id, key)
        })
    }

    /// Forgets the tab, and returns what ends the transaction when closing the tab ends it.
    pub fn take(&mut self, tab_id: &str) -> Option<SessionEnd> {
        let key = self.tabs.remove(tab_id)?;
        if self.shared(tab_id, &key) {
            return None;
        }
        let session = self.sessions.remove(&key)?;
        let statements = session.end_statements();
        (!statements.is_empty()).then_some(SessionEnd {
            target: session.target,
            statements,
        })
    }

    pub fn forget_connection(&mut self, connection_id: &str) {
        self.sessions
            .retain(|_, session| session.target.connection_id != connection_id);
    }
}
