//! Copy and paste text. Rules follow the app's `shared/clipboardFormats.ts`: TSV out, TSV or CSV
//! in.

/// Quotes a field holding a quote, tab or line break, or paste would shift columns.
pub(crate) fn tsv_field(value: &str) -> String {
    if value.contains(['"', '\t', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// `None` is NULL and copies as empty text.
pub(crate) fn to_tsv(rows: &[Vec<Option<String>>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| cell.as_deref().map(tsv_field).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// TSV if the text has a tab. One value if it has no tab and no line break, or if it is ragged CSV.
/// Otherwise CSV.
pub(crate) fn parse_delimited(text: &str) -> Vec<Vec<String>> {
    let text = text.replace("\r\n", "\n");
    if text.contains('\t') {
        return parse_with(&text, '\t');
    }
    if !text.contains('\n') {
        return vec![vec![text]];
    }
    let rows = parse_with(&text, ',');
    let width = rows.first().map_or(0, Vec::len);
    if rows.iter().all(|r| r.len() == width) {
        rows
    } else {
        vec![vec![text]]
    }
}

fn parse_with(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            in_quotes = true;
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
    // A trailing line break leaves one bogus empty row.
    if rows.len() > 1 && rows.last().is_some_and(|r| r.len() == 1 && r[0].is_empty()) {
        rows.pop();
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<String>> {
        parse_delimited(text)
    }

    fn row(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|c| (*c).to_owned()).collect()
    }

    #[test]
    fn copy_then_paste_keeps_tabs_and_line_breaks_inside_one_cell() {
        let tsv = to_tsv(&[vec![
            Some("has\ttab".into()),
            Some("line one\nline two".into()),
            Some("say \"hi\"".into()),
            None,
        ]]);
        assert_eq!(
            tsv,
            "\"has\ttab\"\t\"line one\nline two\"\t\"say \"\"hi\"\"\"\t"
        );
        assert_eq!(
            rows(&tsv),
            vec![row(&["has\ttab", "line one\nline two", "say \"hi\"", ""])]
        );
    }

    #[test]
    fn trailing_line_break_adds_no_row_but_a_blank_line_inside_stays() {
        assert_eq!(
            rows("a\tb\nc\td\n"),
            vec![row(&["a", "b"]), row(&["c", "d"])]
        );
        assert_eq!(rows("a\tb\n"), vec![row(&["a", "b"])]);
        assert_eq!(
            rows("a\tb\n\nc\td\n"),
            vec![row(&["a", "b"]), row(&[""]), row(&["c", "d"])]
        );
    }

    #[test]
    fn empty_line_inside_a_single_column_stays_a_cell() {
        assert_eq!(rows("a\n\nb\n"), vec![row(&["a"]), row(&[""]), row(&["b"])]);
    }

    #[test]
    fn text_without_tab_or_line_break_is_one_value() {
        assert_eq!(rows("Main St, Apt 4"), vec![row(&["Main St, Apt 4"])]);
        assert_eq!(rows("[1,2]"), vec![row(&["[1,2]"])]);
    }

    #[test]
    fn rectangular_csv_splits_and_ragged_csv_stays_one_value() {
        assert_eq!(rows("a,b\nc,d"), vec![row(&["a", "b"]), row(&["c", "d"])]);
        assert_eq!(rows("a,b\nc"), vec![row(&["a,b\nc"])]);
    }

    #[test]
    fn quote_opens_a_quoted_field_only_at_field_start() {
        assert_eq!(rows("ab\"c\td"), vec![row(&["ab\"c", "d"])]);
        assert_eq!(rows("\"a\tb\"\tc"), vec![row(&["a\tb", "c"])]);
    }

    #[test]
    fn crlf_counts_as_one_line_break() {
        assert_eq!(
            rows("a\tb\r\nc\td"),
            vec![row(&["a", "b"]), row(&["c", "d"])]
        );
    }
}
