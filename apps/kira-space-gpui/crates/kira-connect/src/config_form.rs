//! The leaves of a connection file the form writes.

use kira_studio::environments::config_form::{KeyDefault, Leaf, leaf, mapping, optional};
pub(crate) use kira_studio::environments::config_form::{covers, diff};

use KeyDefault::{Bool, Int, Never, Str};

/// Every leaf of a connection file the form writes. Unlisted keys are never sent.
pub(crate) const CONNECTION_LEAVES: &[Leaf] = &[
    leaf(&["name"], Never),
    leaf(&["kind"], Never),
    leaf(&["color"], Str("none")),
    leaf(&["read_only"], Bool(false)),
    leaf(&["mode"], Str("fields")),
    optional(&["host"]),
    leaf(&["port"], Int(0)),
    optional(&["database"]),
    optional(&["username"]),
    optional(&["password"]),
    optional(&["uri"]),
    leaf(&["auto_explain"], Bool(false)),
    leaf(&["throttle_per_sec"], Int(0)),
    leaf(&["explain_threshold_rows"], Int(0)),
    mapping(&["preconnect"]),
    leaf(&["preconnect", "command"], Never),
    leaf(&["preconnect", "sidecar"], Bool(false)),
    leaf(&["preconnect", "delay_sec"], Int(0)),
    mapping(&["mcp"]),
    leaf(&["mcp", "enabled"], Bool(false)),
    optional(&["mcp", "description"]),
    leaf(&["mcp", "read"], Str("allow")),
    leaf(&["mcp", "write"], Str("prompt")),
    leaf(&["mcp", "ddl"], Str("deny")),
    leaf(&["mcp", "masked"], Str("inherit")),
    leaf(&["mcp", "auto_explain"], Bool(true)),
    mapping(&["mcp", "review"]),
    leaf(&["mcp", "review", "read"], Str("inherit")),
    leaf(&["mcp", "review", "write"], Str("inherit")),
    leaf(&["mcp", "review", "ddl"], Str("inherit")),
    leaf(&["mcp", "review", "masked"], Str("inherit")),
    leaf(&["mcp", "statement_timeout_sec"], Int(10)),
    // `[]` allows no table; a missing list allows every table.
    leaf(&["mcp", "tables"], Never),
    optional(&["masks"]),
    mapping(&["mask_review"]),
    leaf(&["mask_review", "columns"], Never),
];

#[cfg(test)]
mod tests;
