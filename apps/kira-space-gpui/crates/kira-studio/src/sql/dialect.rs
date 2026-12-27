use super::LexOptions;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SqlDialect {
    Postgres,
    Mysql,
    Sqlite,
    Clickhouse,
}

impl SqlDialect {
    /// The dialect of a connection kind; `None` for a kind with no SQL surface.
    pub fn of_kind(kind: &str) -> Option<Self> {
        match kind {
            "postgres" => Some(Self::Postgres),
            "mariadb" | "mysql" => Some(Self::Mysql),
            "sqlite" => Some(Self::Sqlite),
            "clickhouse" => Some(Self::Clickhouse),
            _ => None,
        }
    }

    /// MySQL, MariaDB and ClickHouse quote with backticks and escape literals with `\`.
    fn backticks(self) -> bool {
        matches!(self, Self::Mysql | Self::Clickhouse)
    }

    /// Quote characters of a quoted identifier, not of a string.
    pub fn identifier_quotes(self) -> &'static str {
        match self {
            Self::Postgres => "\"",
            Self::Mysql => "`",
            Self::Sqlite | Self::Clickhouse => "\"`",
        }
    }

    pub fn lex_options(self) -> LexOptions {
        LexOptions::for_dialect(Some(self))
    }
}

impl LexOptions {
    /// `None` is a connection with no SQL dialect: the universal behaviour.
    pub fn for_dialect(dialect: Option<SqlDialect>) -> Self {
        use SqlDialect::{Mysql, Postgres, Sqlite};
        Self {
            backslash_escapes: dialect.is_none_or(SqlDialect::backticks),
            dollar_quoting: dialect.is_none_or(|d| d == Postgres),
            hash_comments: dialect.is_some_and(SqlDialect::backticks),
            slash_comments: false,
            nested_block_comments: dialect == Some(Postgres),
            bracket_identifiers: dialect == Some(Sqlite),
            postgres_escape_strings: dialect == Some(Postgres),
            compound_blocks: matches!(dialect, Some(Sqlite | Mysql)),
            delimiter_directive: dialect == Some(Mysql),
        }
    }
}

pub fn quote_ident(dialect: Option<SqlDialect>, name: &str) -> String {
    match dialect {
        Some(d) if d.backticks() => {
            // ClickHouse reads backslash escapes inside backticks; MySQL does not. NUL has no
            // quoted spelling.
            let safe = if d == SqlDialect::Clickhouse {
                name.replace('\0', "").replace('\\', "\\\\")
            } else {
                name.to_owned()
            };
            format!("`{}`", safe.replace('`', "``"))
        }
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

pub fn quote_literal(dialect: Option<SqlDialect>, value: &str) -> String {
    let escaped = if LexOptions::for_dialect(dialect).backslash_escapes {
        value.replace('\\', "\\\\")
    } else {
        value.to_owned()
    };
    format!("'{}'", escaped.replace('\'', "''"))
}

const RESERVED: &[&str] = &[
    "select",
    "from",
    "where",
    "order",
    "group",
    "by",
    "and",
    "or",
    "not",
    "null",
    "table",
    "index",
    "key",
    "primary",
    "foreign",
    "references",
    "default",
    "check",
    "as",
    "in",
    "is",
    "like",
    "between",
    "exists",
    "union",
    "all",
    "distinct",
    "insert",
    "update",
    "delete",
    "create",
    "drop",
    "alter",
    "grant",
    "revoke",
    "user",
    "column",
    "value",
    "values",
    "limit",
    "offset",
    "join",
    "on",
    "case",
    "when",
    "then",
    "else",
    "end",
    "true",
    "false",
];

/// Whether a name must be quoted: not a lowercase bare word, or reserved.
pub fn ident_needs_quoting(name: &str) -> bool {
    let bare = name
        .bytes()
        .enumerate()
        .all(|(i, b)| b == b'_' || b.is_ascii_lowercase() || (i > 0 && b.is_ascii_digit()));
    !bare || name.is_empty() || RESERVED.contains(&name.to_lowercase().as_str())
}
