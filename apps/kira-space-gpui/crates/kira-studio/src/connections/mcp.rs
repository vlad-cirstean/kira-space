//! What the database MCP server may do on a connection, per kind. Mirrors `internal/dbmcp`.

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;
use kira_wire::Json;

pub const TIMEOUT_DEFAULT: f64 = 10.0;
pub const TIMEOUT_MAX: f64 = 3600.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Enforcement {
    Session,
    App,
    None,
}

impl Enforcement {
    /// What the dialog and the approval card say about it.
    pub fn message(self) -> Message {
        match self {
            Self::Session => studio::DB_MCP_APPROVAL_ENFORCEMENT_SESSION_BODY,
            Self::App => studio::DB_MCP_APPROVAL_ENFORCEMENT_APP_BODY,
            Self::None => studio::DB_MCP_APPROVAL_ENFORCEMENT_NONE_BODY,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowCheck {
    Plan,
    Off,
    None,
}

pub(crate) fn is_sql(kind: &str) -> bool {
    matches!(
        kind,
        "postgres" | "mysql" | "mariadb" | "sqlite" | "clickhouse"
    )
}

pub fn has_write_console(kind: &str) -> bool {
    is_sql(kind) || matches!(kind, "mongodb" | "redis")
}

/// The kinds with masking, as `mask.Applies`.
pub fn maskable(kind: &str) -> bool {
    is_sql(kind) || kind == "mongodb"
}

/// `browse_table` exists for the kinds with masking.
pub fn browsable(kind: &str) -> bool {
    maskable(kind)
}

/// Whether the file limits what browsing shows: mask rules, column review or a table list.
pub fn restricted(form: &Json) -> bool {
    form.get("masks")
        .and_then(Json::as_array)
        .is_some_and(|rules| !rules.is_empty())
        || form.get("mask_review").is_some()
        || form.get("mcp").and_then(|mcp| mcp.get("tables")).is_some()
}

/// Whether a query mode of the file lets a statement through; an absent mode takes its default.
pub fn queries_on(form: &Json) -> bool {
    ["read", "write", "ddl"].into_iter().any(|mode| {
        let set = form
            .get("mcp")
            .and_then(|mcp| mcp.get(mode))
            .and_then(Json::as_str);
        set.unwrap_or(if mode == "ddl" { "deny" } else { "allow" }) != "deny"
    })
}

pub fn explains(kind: &str) -> bool {
    is_sql(kind)
}

pub fn lists_tables(kind: &str) -> bool {
    matches!(
        kind,
        "postgres" | "mysql" | "mariadb" | "clickhouse" | "mongodb" | "sqlite"
    )
}

/// Kinds whose plan has a row estimate.
pub fn estimates_rows(kind: &str) -> bool {
    matches!(kind, "postgres" | "mysql" | "mariadb" | "clickhouse")
}

pub fn enforcement(kind: &str) -> Enforcement {
    if is_sql(kind) {
        Enforcement::Session
    } else if matches!(kind, "mongodb" | "redis") {
        Enforcement::App
    } else {
        Enforcement::None
    }
}

/// Who stops a statement past the timeout, for read, write and DDL.
pub fn timeout_enforcement(kind: &str) -> [(&'static str, Enforcement); 3] {
    use Enforcement::{App, None as Nobody, Session};
    let by = match kind {
        "postgres" => [Session; 3],
        "mysql" | "clickhouse" => [Session, App, App],
        "mariadb" => [Session, Session, App],
        "sqlite" | "mongodb" | "redis" => [App; 3],
        _ => [Nobody; 3],
    };
    [("read", by[0]), ("write", by[1]), ("ddl", by[2])]
}

pub fn row_check(kind: &str, auto_explain: bool) -> RowCheck {
    match (estimates_rows(kind), auto_explain) {
        (false, _) => RowCheck::None,
        (true, true) => RowCheck::Plan,
        (true, false) => RowCheck::Off,
    }
}

/// What the three declared modes allow, e.g. `read, write (approval)`.
pub fn access_summary(kind: &str, read_only: bool, modes: [(&str, &str); 3]) -> String {
    let parts: Vec<String> = modes
        .iter()
        .filter(|(mode, _)| *mode == "read" || (!read_only && has_write_console(kind)))
        .filter_map(|(mode, configured)| match *configured {
            "allow" => Some((*mode).to_owned()),
            "prompt" => Some(format!("{mode} (approval)")),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        "none".to_owned()
    } else {
        parts.join(", ")
    }
}
