//! What the dialogs and rows know of each engine.

use kira_ui::tokens::{Colour, colours};

pub(crate) struct Engine {
    pub(crate) kind: &'static str,
    pub(crate) label: &'static str,
    pub(crate) port: Option<i64>,
    /// Each engine gets a hue distinct from engines it often sits beside.
    pub(crate) accent: Colour,
}

const fn engine(
    kind: &'static str,
    label: &'static str,
    port: Option<i64>,
    accent: Colour,
) -> Engine {
    Engine {
        kind,
        label,
        port,
        accent,
    }
}

pub(crate) const ENGINES: [Engine; 10] = [
    engine("postgres", "PostgreSQL", Some(5432), colours::CAT_CYAN),
    engine("mariadb", "MariaDB", Some(3306), colours::CAT_BLUE),
    engine("mysql", "MySQL", Some(3306), colours::CAT_TEAL),
    engine("sqlite", "SQLite", None, colours::CAT_VIOLET),
    // The HTTP interface, the only port the client speaks.
    engine("clickhouse", "ClickHouse", Some(8123), colours::CAT_ORANGE),
    engine("mongodb", "MongoDB", Some(27017), colours::CAT_GREEN),
    engine("redis", "Redis", Some(6379), colours::CAT_RED),
    engine("kafka", "Kafka", Some(9092), colours::CAT_AMBER),
    engine("sqs", "SQS", None, colours::CAT_MAGENTA),
    engine("s3", "S3", None, colours::CAT_OLIVE),
];

pub(crate) fn by_kind(kind: &str) -> Option<&'static Engine> {
    ENGINES.iter().find(|e| e.kind == kind)
}

/// A local file path in `database`: no host, port, username or password.
pub(crate) fn is_file(kind: &str) -> bool {
    kind == "sqlite"
}

pub(crate) fn is_aws(kind: &str) -> bool {
    matches!(kind, "sqs" | "s3")
}
