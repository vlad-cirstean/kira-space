//! What a catalog type name means, for the names that do not explain themselves.

use std::sync::LazyLock;

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;
use regex::Regex;

type Table = LazyLock<Vec<(Regex, Message)>>;

fn compile(rows: &[(&str, Message)]) -> Vec<(Regex, Message)> {
    // A pattern that does not compile is left out; the test counts the rows.
    rows.iter()
        .filter_map(|&(pattern, message)| Some((Regex::new(pattern).ok()?, message)))
        .collect()
}

/// Matched against the lowercased name without its size.
static GENERIC: Table = LazyLock::new(|| {
    compile(&[
        (r"^tsrange$", studio::TYPE_GLOSSARY_TSRANGE_DESCRIPTION),
        (r"^tstzrange$", studio::TYPE_GLOSSARY_TSTZRANGE_DESCRIPTION),
        (r"^daterange$", studio::TYPE_GLOSSARY_DATERANGE_DESCRIPTION),
        (r"^interval$", studio::TYPE_GLOSSARY_INTERVAL_DESCRIPTION),
        (r"^date$", studio::TYPE_GLOSSARY_DATE_DESCRIPTION),
        (
            r"^time(\s+without\s+time\s+zone)?$",
            studio::TYPE_GLOSSARY_TIME_DESCRIPTION,
        ),
        (
            r"^(timetz|time\s+with\s+time\s+zone)$",
            studio::TYPE_GLOSSARY_TIMETZ_DESCRIPTION,
        ),
        (
            r"^(timestamp(\s+without\s+time\s+zone)?|datetime)$",
            studio::TYPE_GLOSSARY_TIMESTAMP_DESCRIPTION,
        ),
        (
            r"^(timestamptz|timestamp\s+with\s+time\s+zone)$",
            studio::TYPE_GLOSSARY_TIMESTAMPTZ_DESCRIPTION,
        ),
        (r"^year$", studio::TYPE_GLOSSARY_YEAR_DESCRIPTION),
        (r"^int4range$", studio::TYPE_GLOSSARY_INT4RANGE_DESCRIPTION),
        (r"^int8range$", studio::TYPE_GLOSSARY_INT8RANGE_DESCRIPTION),
        (r"^numrange$", studio::TYPE_GLOSSARY_NUMRANGE_DESCRIPTION),
        (
            r"^(tinyint)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_TINYINT_DESCRIPTION,
        ),
        (
            r"^(smallint|int2)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_SMALLINT_DESCRIPTION,
        ),
        (
            r"^mediumint(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_MEDIUMINT_DESCRIPTION,
        ),
        (
            r"^(integer|int|int4)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_INTEGER_DESCRIPTION,
        ),
        (
            r"^(bigint|int8|long)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_BIGINT_DESCRIPTION,
        ),
        (
            r"^(decimal|numeric)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_DECIMAL_DESCRIPTION,
        ),
        (
            r"^(real|float4|float)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_FLOAT32_DESCRIPTION,
        ),
        (
            r"^(double(\s+precision)?|float8)(\s+unsigned)?(\s+zerofill)?$",
            studio::TYPE_GLOSSARY_FLOAT64_DESCRIPTION,
        ),
        (r"^money$", studio::TYPE_GLOSSARY_MONEY_DESCRIPTION),
        (
            r"^(smallserial|serial2)$",
            studio::TYPE_GLOSSARY_SMALLSERIAL_DESCRIPTION,
        ),
        (
            r"^(serial|serial4)$",
            studio::TYPE_GLOSSARY_SERIAL_DESCRIPTION,
        ),
        (
            r"^(bigserial|serial8)$",
            studio::TYPE_GLOSSARY_BIGSERIAL_DESCRIPTION,
        ),
        (r"^bool(ean)?$", studio::TYPE_GLOSSARY_BOOL_DESCRIPTION),
        (
            r"^(character|char|bpchar)$",
            studio::TYPE_GLOSSARY_CHAR_DESCRIPTION,
        ),
        (
            r"^(character\s+varying|varchar)$",
            studio::TYPE_GLOSSARY_VARCHAR_DESCRIPTION,
        ),
        (r"^text$", studio::TYPE_GLOSSARY_TEXT_DESCRIPTION),
        (r"^tinytext$", studio::TYPE_GLOSSARY_TINYTEXT_DESCRIPTION),
        (
            r"^mediumtext$",
            studio::TYPE_GLOSSARY_MEDIUMTEXT_DESCRIPTION,
        ),
        (r"^longtext$", studio::TYPE_GLOSSARY_LONGTEXT_DESCRIPTION),
        (r"^bytea$", studio::TYPE_GLOSSARY_BYTEA_DESCRIPTION),
        (r"^binary$", studio::TYPE_GLOSSARY_BINARY_DESCRIPTION),
        (r"^varbinary$", studio::TYPE_GLOSSARY_VARBINARY_DESCRIPTION),
        (r"^tinyblob$", studio::TYPE_GLOSSARY_TINYBLOB_DESCRIPTION),
        (r"^blob$", studio::TYPE_GLOSSARY_BLOB_DESCRIPTION),
        (
            r"^mediumblob$",
            studio::TYPE_GLOSSARY_MEDIUMBLOB_DESCRIPTION,
        ),
        (r"^longblob$", studio::TYPE_GLOSSARY_LONGBLOB_DESCRIPTION),
        (r"^uuid$", studio::TYPE_GLOSSARY_UUID_DESCRIPTION),
        (r"^jsonb?$", studio::TYPE_GLOSSARY_JSON_DESCRIPTION),
        (r"^inet$", studio::TYPE_GLOSSARY_INET_DESCRIPTION),
        (r"^cidr$", studio::TYPE_GLOSSARY_CIDR_DESCRIPTION),
        (r"^macaddr8?$", studio::TYPE_GLOSSARY_MACADDR_DESCRIPTION),
        (r"^xml$", studio::TYPE_GLOSSARY_XML_DESCRIPTION),
        (
            r"^(point|line|lseg|box|path|polygon|circle)$",
            studio::TYPE_GLOSSARY_GEOMETRIC_DESCRIPTION,
        ),
        (r"^(var)?bit$", studio::TYPE_GLOSSARY_BIT_DESCRIPTION),
        (r"^tsvector$", studio::TYPE_GLOSSARY_TSVECTOR_DESCRIPTION),
        (r"^tsquery$", studio::TYPE_GLOSSARY_TSQUERY_DESCRIPTION),
        (r"^oid$", studio::TYPE_GLOSSARY_OID_DESCRIPTION),
        (r"^enum$", studio::TYPE_GLOSSARY_ENUM_DESCRIPTION),
        (r"^set$", studio::TYPE_GLOSSARY_SET_DESCRIPTION),
        (
            r"^geometry|geography",
            studio::TYPE_GLOSSARY_SPATIAL_DESCRIPTION,
        ),
        (r"^any$", studio::TYPE_GLOSSARY_ANY_DESCRIPTION),
        (r"^objectid$", studio::TYPE_GLOSSARY_OBJECTID_DESCRIPTION),
        (r"^bindata$", studio::TYPE_GLOSSARY_BYTEA_DESCRIPTION),
        (r"^javascript$", studio::TYPE_GLOSSARY_SCRIPT_DESCRIPTION),
        (r"^regex$", studio::TYPE_GLOSSARY_REGEX_DESCRIPTION),
        (r"^minkey$", studio::TYPE_GLOSSARY_MINKEY_DESCRIPTION),
        (r"^maxkey$", studio::TYPE_GLOSSARY_MAXKEY_DESCRIPTION),
    ])
});

/// Matched with case: ClickHouse `Int8` is 8 bits, `int8` elsewhere is 64.
static CLICKHOUSE: Table = LazyLock::new(|| {
    compile(&[
        (r"^UInt8$", studio::TYPE_GLOSSARY_UINT8_DESCRIPTION),
        (r"^UInt16$", studio::TYPE_GLOSSARY_UINT16_DESCRIPTION),
        (r"^UInt32$", studio::TYPE_GLOSSARY_UINT32_DESCRIPTION),
        (r"^UInt64$", studio::TYPE_GLOSSARY_UINT64_DESCRIPTION),
        (
            r"^UInt(128|256)$",
            studio::TYPE_GLOSSARY_UINT128_DESCRIPTION,
        ),
        (r"^Int8$", studio::TYPE_GLOSSARY_INT8_DESCRIPTION),
        (r"^Int16$", studio::TYPE_GLOSSARY_INT16_DESCRIPTION),
        (r"^Int32$", studio::TYPE_GLOSSARY_INT32_DESCRIPTION),
        (r"^Int64$", studio::TYPE_GLOSSARY_INT64_DESCRIPTION),
        (r"^Int(128|256)$", studio::TYPE_GLOSSARY_INT128_DESCRIPTION),
        (r"^Float32$", studio::TYPE_GLOSSARY_FLOAT32_DESCRIPTION),
        (r"^Float64$", studio::TYPE_GLOSSARY_FLOAT64_DESCRIPTION),
        (
            r"^Decimal(32|64|128|256)?$",
            studio::TYPE_GLOSSARY_FIXED_DECIMAL_DESCRIPTION,
        ),
        (r"^Bool$", studio::TYPE_GLOSSARY_BOOL_UNSIGNED_DESCRIPTION),
        (r"^String$", studio::TYPE_GLOSSARY_STRING_DESCRIPTION),
        (
            r"^FixedString$",
            studio::TYPE_GLOSSARY_FIXED_STRING_DESCRIPTION,
        ),
        (r"^Date$", studio::TYPE_GLOSSARY_DATE_FROM1970_DESCRIPTION),
        (r"^Date32$", studio::TYPE_GLOSSARY_DATE32_DESCRIPTION),
        (r"^DateTime$", studio::TYPE_GLOSSARY_DATE_TIME_DESCRIPTION),
        (
            r"^DateTime64$",
            studio::TYPE_GLOSSARY_DATE_TIME64_DESCRIPTION,
        ),
        (r"^Time$", studio::TYPE_GLOSSARY_TIME_NO_DATE_DESCRIPTION),
        (r"^Time64$", studio::TYPE_GLOSSARY_TIME64_DESCRIPTION),
        (r"^UUID$", studio::TYPE_GLOSSARY_UUID_DESCRIPTION),
        (r"^IPv4$", studio::TYPE_GLOSSARY_IPV4_DESCRIPTION),
        (r"^IPv6$", studio::TYPE_GLOSSARY_IPV6_DESCRIPTION),
        (r"^Enum(8|16)?$", studio::TYPE_GLOSSARY_ENUM_INT_DESCRIPTION),
        (r"^Array$", studio::TYPE_GLOSSARY_ARRAY_DESCRIPTION),
        (r"^Tuple$", studio::TYPE_GLOSSARY_TUPLE_DESCRIPTION),
        (r"^Map$", studio::TYPE_GLOSSARY_MAP_DESCRIPTION),
        (r"^Nested$", studio::TYPE_GLOSSARY_NESTED_DESCRIPTION),
        (
            r"^(Point|Ring|Polygon|MultiPolygon)$",
            studio::TYPE_GLOSSARY_GEO_SHAPE_DESCRIPTION,
        ),
        (r"^JSON$", studio::TYPE_GLOSSARY_JSON_DYNAMIC_DESCRIPTION),
        (
            r"^(Aggregate|SimpleAggregate)Function$",
            studio::TYPE_GLOSSARY_AGG_STATE_DESCRIPTION,
        ),
    ])
});

#[derive(Debug, PartialEq, Eq)]
pub enum Described {
    Type(Message),
    /// An array, described by its element where that is known.
    Array {
        element: String,
        of: Option<Message>,
    },
}

fn find(table: &Table, name: &str) -> Option<Message> {
    table
        .iter()
        .find(|(pattern, _)| pattern.is_match(name))
        .map(|&(_, message)| message)
}

/// The name inside `Nullable(..)` and `LowCardinality(..)`, in either order.
fn unwrapped(data_type: &str) -> &str {
    let mut inner = data_type.trim();
    while let Some(next) = ["Nullable(", "LowCardinality("]
        .iter()
        .find_map(|wrapper| inner.strip_prefix(wrapper)?.strip_suffix(')'))
    {
        inner = next.trim();
    }
    inner
}

/// Lowercased, its first parenthesised size dropped, single spaced.
fn normalized(data_type: &str) -> String {
    let mut name = data_type.to_lowercase();
    if let Some(open) = name.find('(')
        && let Some(length) = name[open..].find(')')
    {
        name.replace_range(open..=open + length, "");
    }
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn describe(data_type: &str) -> Option<Described> {
    let inner = unwrapped(data_type);
    let base = inner.split('(').next().unwrap_or_default().trim();
    if let Some(message) = find(&CLICKHOUSE, base) {
        return Some(Described::Type(message));
    }
    let name = normalized(inner);
    let element = name.trim_end_matches("[]");
    if element != name && !element.is_empty() {
        let of = match describe(element) {
            Some(Described::Type(message)) => Some(message),
            _ => None,
        };
        return Some(Described::Array {
            element: element.to_owned(),
            of,
        });
    }
    find(&GENERIC, &name).map(Described::Type)
}

/// The glyph of a tree node's kind. A column with a known type draws `column_type_icon` instead.
pub fn node_icon(kind: &str) -> &'static str {
    match kind {
        "connection" => "plug",
        "database" => "database",
        "schema" | "namespace" => "symbol-namespace",
        "table" => "table",
        "view" => "eye",
        "matview" => "symbol-structure",
        "sequence" => "list-ordered",
        "function" => "symbol-method",
        "column" => "symbol-string",
        "collection" => "json",
        "key" => "tag",
        "topic" => "broadcast",
        "partition" => "symbol-array",
        "consumerGroup" => "organization",
        "queue" => "inbox",
        "bucket" => "archive",
        "object" => "file",
        _ => "folder",
    }
}

/// `columnTypeIcon` of the web: the glyph of a column's declared type, in any of the engines'
/// spellings. A column with no type draws the string glyph.
pub fn column_type_icon(data_type: &str) -> &'static str {
    let lower = data_type.trim().to_lowercase();
    let mut name = lower.as_str();
    // ClickHouse wraps a type, sometimes twice; nullability says nothing about the value.
    while let Some(inner) = ["nullable(", "lowcardinality("]
        .iter()
        .find_map(|wrapper| name.strip_prefix(wrapper)?.strip_suffix(')'))
    {
        name = inner;
    }
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| name.starts_with(prefix));
    let word = name
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .next()
        .unwrap_or_default();
    if name.is_empty() {
        "symbol-string"
    } else if starts(&["tinyint(1)"]) {
        "symbol-boolean"
    // Before the numbers: `interval` starts with `int`.
    } else if starts(&["datetime", "timestamp", "time", "date", "year", "interval"]) {
        "calendar"
    } else if starts(&[
        "int",
        "uint",
        "numeric",
        "float",
        "double",
        "real",
        "decimal",
        "serial",
        "bigint",
        "smallint",
        "tinyint",
        "mediumint",
        "money",
    ]) {
        "symbol-numeric"
    } else if starts(&["bool"]) {
        "symbol-boolean"
    } else if starts(&["json"]) {
        "symbol-object"
    } else if name.contains("[]") || starts(&["array("]) {
        "symbol-array"
    } else if starts(&["uuid"]) {
        "symbol-key"
    } else if matches!(
        word,
        "bytea" | "blob" | "tinyblob" | "mediumblob" | "longblob" | "binary" | "varbinary" | "bit"
    ) {
        "file-binary"
    } else if starts(&[
        "char",
        "varchar",
        "character",
        "nchar",
        "nvarchar",
        "text",
        "ntext",
        "tinytext",
        "mediumtext",
        "longtext",
        "clob",
        "string",
        "citext",
        "fixedstring",
        "enum",
        "set",
    ]) {
        "symbol-string"
    } else {
        "symbol-misc"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        assert_eq!((GENERIC.len(), CLICKHOUSE.len()), (60, 33));
    }

    #[test]
    fn wrappers_case_sizes_and_arrays() {
        let int8 = describe("Nullable(Int8)");
        assert_eq!(
            int8,
            Some(Described::Type(studio::TYPE_GLOSSARY_INT8_DESCRIPTION))
        );
        let big = describe("int8");
        assert_eq!(
            big,
            Some(Described::Type(studio::TYPE_GLOSSARY_BIGINT_DESCRIPTION))
        );
        let sized = describe("character  varying(20)");
        assert_eq!(
            sized,
            Some(Described::Type(studio::TYPE_GLOSSARY_VARCHAR_DESCRIPTION))
        );
        let of = Some(studio::TYPE_GLOSSARY_INTEGER_DESCRIPTION);
        let element = "integer".to_owned();
        assert_eq!(
            describe("integer[]"),
            Some(Described::Array { element, of })
        );
        assert_eq!(describe("mystery"), None);
    }
}
