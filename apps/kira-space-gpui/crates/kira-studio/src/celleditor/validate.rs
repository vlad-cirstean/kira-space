use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;

use super::binary::{base64_bytes, is_base64_std, is_base64_url};
use super::detect::{csv_columns, non_empty_lines};
use super::timestamp::parse_timestamp;
use super::{CellFormat, Note};
use crate::beautify::{is_xml, scan_json};
use crate::sql::{LexOptions, lexical_problems};

#[derive(Clone, Debug)]
pub struct FormatProblem {
    pub note: Note,
    /// Where in the shown text, when the check knows.
    pub offset: Option<usize>,
}

fn problem(message: Message) -> Option<FormatProblem> {
    Some(FormatProblem {
        note: Note::new(message),
        offset: None,
    })
}

fn check(format: CellFormat, value: &str) -> Option<FormatProblem> {
    match format {
        CellFormat::Json => {
            let offset = scan_json(value).err()?;
            Some(FormatProblem {
                note: Note::new(studio::CELL_EDITOR_VALIDATE_JSON_ERROR)
                    .with("offset", offset.unwrap_or(0).to_string()),
                offset,
            })
        }
        CellFormat::Xml if is_xml(value) => None,
        CellFormat::Xml => problem(studio::CELL_EDITOR_VALIDATE_XML_ERROR),
        CellFormat::Csv => {
            let lines = non_empty_lines(value);
            if lines.len() < 2 {
                problem(studio::CELL_EDITOR_VALIDATE_CSV_SINGLE_LINE_ERROR)
            } else if csv_columns(&lines).is_some() {
                None
            } else {
                problem(studio::CELL_EDITOR_VALIDATE_CSV_COLUMNS_ERROR)
            }
        }
        CellFormat::Sql => {
            let issue = lexical_problems(value, &LexOptions::default())
                .into_iter()
                .find(|p| !p.warning)?;
            Some(FormatProblem {
                offset: Some(issue.range.start),
                note: Note {
                    message: issue.message,
                    params: issue.params,
                },
            })
        }
        CellFormat::Iso8601 | CellFormat::EpochSeconds | CellFormat::EpochMillis => {
            if parse_timestamp(format, value).is_some() {
                None
            } else {
                problem(studio::CELL_EDITOR_VALIDATE_TIMESTAMP_ERROR)
            }
        }
        CellFormat::Base64 => {
            let shaped = is_base64_std(value) || is_base64_url(value);
            if shaped && base64_bytes(value).is_some() {
                None
            } else {
                problem(studio::CELL_EDITOR_VALIDATE_BASE64_ERROR)
            }
        }
        CellFormat::Hex => {
            let digits = value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .unwrap_or(value);
            if digits.len().is_multiple_of(2) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                None
            } else {
                problem(studio::CELL_EDITOR_VALIDATE_HEX_ERROR)
            }
        }
        CellFormat::Text => None,
    }
}

/// Empty is valid. A truncated value is never checked: the error would describe the cut.
pub fn validate(format: CellFormat, text: &str, truncated: bool) -> Option<FormatProblem> {
    let value = text.trim();
    if truncated || value.is_empty() {
        return None;
    }
    let mut problem = check(format, value)?;
    // The editor shows `text` untrimmed.
    if let Some(offset) = &mut problem.offset {
        *offset += text.len() - text.trim_start().len();
    }
    Some(problem)
}
