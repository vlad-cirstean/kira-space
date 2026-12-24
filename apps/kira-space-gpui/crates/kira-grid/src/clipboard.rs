//! Copy formats and pasted text. A copy is what the screen shows: display column order, staged
//! values. These bytes equal the web's (contract `studio-grid-clipboard`).

use std::collections::{HashMap, HashSet};

/// One row as a copy takes it. `None` is NULL.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowSnapshot {
    pub columns: Vec<String>,
    pub values: Vec<Option<String>>,
    /// Columns the engine cut: a runnable format refuses the prefix.
    pub truncated: HashSet<String>,
    /// Binary columns, whose `0x<hex>` text no engine reads back from a quoted literal.
    pub binary: HashSet<String>,
}

/// A console result can repeat names: repeats get `_2`, `_3`.
pub fn disambiguate_names(names: &[&str]) -> Vec<String> {
    let mut used = HashSet::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    names
        .iter()
        .map(|&name| {
            let count = seen.entry(name).or_default();
            loop {
                *count += 1;
                let candidate = if *count == 1 {
                    name.to_owned()
                } else {
                    format!("{name}_{count}")
                };
                if used.insert(candidate.clone()) {
                    return candidate;
                }
            }
        })
        .collect()
}

/// A tab, quote or line break is quoted, or a paste would shift columns.
pub fn tsv_field(value: &str) -> String {
    if value.contains(['"', '\t', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// NULL copies as empty.
pub fn rows_to_tsv(rows: &[RowSnapshot]) -> String {
    joined(rows, tsv_field, "\t", "\n")
}

/// A leading `= + - @`, tab or CR runs as a spreadsheet formula (CWE-1236): quote it first.
fn csv_field(value: &str) -> String {
    let guarded = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

pub fn rows_to_csv(rows: &[RowSnapshot]) -> String {
    joined(rows, csv_field, ",", "\r\n")
}

/// The rows as an array of objects, keys in column order.
pub fn rows_to_json(rows: &[RowSnapshot]) -> String {
    let quoted = |value: &str| serde_json::Value::from(value).to_string();
    let objects: Vec<String> = rows
        .iter()
        .map(|row| {
            let fields: Vec<String> = row
                .columns
                .iter()
                .zip(&row.values)
                .map(|(name, value)| {
                    let value = value.as_deref().map_or_else(|| "null".into(), quoted);
                    format!("    {}: {value}", quoted(name))
                })
                .collect();
            format!("  {{\n{}\n  }}", fields.join(",\n"))
        })
        .collect();
    if objects.is_empty() {
        return "[]".to_owned();
    }
    format!("[\n{}\n]", objects.join(",\n"))
}

fn joined(rows: &[RowSnapshot], field: fn(&str) -> String, between: &str, end: &str) -> String {
    rows.iter()
        .map(|row| {
            row.values
                .iter()
                .map(|value| field(value.as_deref().unwrap_or_default()))
                .collect::<Vec<_>>()
                .join(between)
        })
        .collect::<Vec<_>>()
        .join(end)
}

/// The rows of some columns, as `text` reads each cell; `None` is NULL.
pub fn columns_to_tsv(
    rows: impl IntoIterator<Item = u64>,
    columns: &[usize],
    text: impl Fn(u64, usize) -> Option<String>,
) -> String {
    rows.into_iter()
        .map(|row| {
            columns
                .iter()
                .map(|&column| text(row, column).map_or_else(String::new, |v| tsv_field(&v)))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// How the target dialect writes names and values; the host owns quoting.
pub trait SqlWriter {
    fn ident(&self, name: &str) -> String;
    fn literal(&self, value: &str) -> String;
    fn binary(&self, hex: &str) -> String;
}

/// An INSERT for review. A truncated value becomes NULL and the statement says so.
pub fn rows_to_insert(table: &str, rows: &[RowSnapshot], sql: &dyn SqlWriter) -> String {
    let Some(first) = rows.first() else {
        return String::new();
    };
    let columns = first
        .columns
        .iter()
        .map(|c| sql.ident(c))
        .collect::<Vec<_>>()
        .join(", ");
    let mut cut: Vec<&str> = Vec::new();
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        let values: Vec<String> = row
            .columns
            .iter()
            .zip(&row.values)
            .map(|(column, value)| {
                if row.truncated.contains(column) {
                    if !cut.contains(&column.as_str()) {
                        cut.push(column);
                    }
                    return "NULL".to_owned();
                }
                match value {
                    None => "NULL".to_owned(),
                    Some(v) => match v.strip_prefix("0x") {
                        Some(hex)
                            if row.binary.contains(column)
                                && hex.bytes().all(|b| b.is_ascii_hexdigit()) =>
                        {
                            sql.binary(hex)
                        }
                        _ => sql.literal(v),
                    },
                }
            })
            .collect();
        lines.push(format!("  ({})", values.join(", ")));
    }
    let note = if cut.is_empty() {
        String::new()
    } else {
        format!(
            "-- {} truncated in the grid — NULL substituted, not the real value\n",
            cut.join(", ")
        )
    };
    format!(
        "{note}INSERT INTO {table} ({columns})\nVALUES\n{};",
        lines.join(",\n")
    )
}

/// TSV if the text has a tab; one value without a line break or for ragged CSV; else CSV.
pub fn parse_delimited(text: &str) -> Vec<Vec<String>> {
    let normalized = text.replace("\r\n", "\n");
    if normalized.contains('\t') {
        return parse_with(&normalized, '\t');
    }
    if !normalized.contains('\n') {
        return vec![vec![normalized]];
    }
    // Ragged CSV is prose or a snippet; a column copy of this app is rectangular.
    let rows = parse_with(&normalized, ',');
    let width = rows.first().map_or(0, Vec::len);
    if rows.iter().all(|row| row.len() == width) {
        rows
    } else {
        vec![vec![normalized]]
    }
}

/// RFC 4180: a quote opens a quoted section only at field start.
fn parse_with(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                field.push(c);
            } else if chars.next_if_eq(&'"').is_some() {
                field.push('"');
            } else {
                quoted = false;
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
    }
    row.push(field);
    rows.push(row);
    // A trailing line break gives one bogus empty row.
    if rows.len() > 1 && rows.last().is_some_and(|r| r.len() == 1 && r[0].is_empty()) {
        rows.pop();
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(values: &[Option<&str>]) -> RowSnapshot {
        RowSnapshot {
            columns: (0..values.len()).map(|i| format!("c{i}")).collect(),
            values: values.iter().map(|v| v.map(str::to_owned)).collect(),
            ..RowSnapshot::default()
        }
    }

    #[test]
    fn hostile_values_stay_in_their_cell() {
        let rows = [
            row(&[Some("a\tb"), None]),
            row(&[Some("=1+1"), Some("x,\"y\"")]),
        ];
        assert_eq!(rows_to_tsv(&rows), "\"a\tb\"\t\n=1+1\t\"x,\"\"y\"\"\"");
        assert_eq!(rows_to_csv(&rows), "a\tb,\r\n'=1+1,\"x,\"\"y\"\"\"");
    }

    #[test]
    fn repeated_names_never_collide() {
        assert_eq!(
            disambiguate_names(&["id", "id", "id_2", "id"]),
            ["id", "id_2", "id_2_2", "id_3"]
        );
    }

    #[test]
    fn pasted_text_splits_by_its_shape() {
        assert_eq!(parse_delimited("a\t\"b\nc\"\n"), [vec!["a", "b\nc"]]);
        assert_eq!(parse_delimited("a,b\nc,d"), [["a", "b"], ["c", "d"]]);
        assert_eq!(parse_delimited("one, two\nthree"), [["one, two\nthree"]]);
        assert_eq!(parse_delimited("say \"hi\"\tb"), [["say \"hi\"", "b"]]);
        // A quote opens a quoted field only at its start.
        assert_eq!(parse_delimited("ab\"c\td"), [["ab\"c", "d"]]);
        // A trailing line break adds no row; a blank line inside stays a cell.
        assert_eq!(parse_delimited("a\tb\n"), [["a", "b"]]);
        assert_eq!(parse_delimited("a\n\nb\n"), [["a"], [""], ["b"]]);
        assert_eq!(parse_delimited("Main St, Apt 4"), [["Main St, Apt 4"]]);
        assert_eq!(parse_delimited("a\tb\r\nc\td"), [["a", "b"], ["c", "d"]]);
    }

    struct Ansi;

    impl SqlWriter for Ansi {
        fn ident(&self, name: &str) -> String {
            format!("\"{name}\"")
        }
        fn literal(&self, value: &str) -> String {
            format!("'{value}'")
        }
        fn binary(&self, hex: &str) -> String {
            format!("X'{hex}'")
        }
    }

    #[test]
    fn insert_refuses_a_truncated_prefix() {
        let mut cut = row(&[Some("pre"), Some("0xab"), Some("0xzz")]);
        cut.truncated.insert("c0".into());
        cut.binary.extend(["c1".into(), "c2".into()]);
        assert_eq!(
            rows_to_insert("t", &[cut], &Ansi),
            "-- c0 truncated in the grid — NULL substituted, not the real value\n\
             INSERT INTO t (\"c0\", \"c1\", \"c2\")\nVALUES\n  (NULL, X'ab', '0xzz');"
        );
    }
}
