//! Reads of a provider's files: capped, and for JSON only the wanted keys.

use std::collections::BTreeMap;
use std::path::Path;

use jsonc_parser::ast::{Object, Value};
use jsonc_parser::common::Ranged;
use jsonc_parser::tokens::{Token, TokenAndRange};
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions, parse_to_ast};
use kira_files::{Kind, Service};
use kira_messages::text::backend::{CoreAgentPortTooLargeBody, CoreAgentPortUnreadableBody};

pub const MAX_SETTINGS: u64 = 4 << 20;
/// `.claude.json` grows with use.
pub const MAX_MAIN: u64 = 64 << 20;
pub const MAX_CONTEXT: u64 = 4 << 20;

/// A file that exists. Its bytes can hold credentials, so it is never printed.
pub struct Found {
    pub data: Vec<u8>,
    /// Permission bits.
    pub mode: u32,
}

/// Why a file that may exist was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    TooLarge,
    /// A directory, or a read that failed.
    Unreadable,
}

impl ReadError {
    /// The text a user reads, naming the file and never its content.
    pub fn problem(self, path: &Path, max: u64) -> String {
        let file = path.file_name().unwrap_or(path.as_os_str());
        let file = file.to_string_lossy();
        match self {
            Self::TooLarge => CoreAgentPortTooLargeBody {
                file: &file,
                limit: &(max >> 20),
            }
            .to_string(),
            Self::Unreadable => CoreAgentPortUnreadableBody { file: &file }.to_string(),
        }
    }
}

/// `path`'s bytes, following a link; `None` for no file.
pub fn read_if_exists(path: &Path, max: u64) -> Result<Option<Found>, ReadError> {
    let files = Service::host();
    let info = match files.stat(path) {
        Ok(info) => info,
        Err(error) if error.kind() == Kind::NotFound => return Ok(None),
        Err(_) => return Err(ReadError::Unreadable),
    };
    if info.is_dir() {
        return Err(ReadError::Unreadable);
    }
    if info.size > max {
        return Err(ReadError::TooLarge);
    }
    match files.read(path, max) {
        Ok((data, info)) => Ok(Some(Found {
            data,
            mode: info.mode,
        })),
        Err(_) => Err(ReadError::Unreadable),
    }
}

/// The text is not JSON with comments and trailing commas, or its top level is no object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotJson;

/// The top level of a JSON file. Values can hold credentials, so it is never printed.
pub struct Top {
    /// Each wanted key's value as plain JSON, its keys and numbers as written.
    pub found: BTreeMap<String, String>,
    /// The other keys in file order; their values are not read.
    pub others: Vec<String>,
}

/// Comments and trailing commas on, every other leniency off.
pub(crate) fn parse_options() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_loose_object_property_names: false,
        allow_trailing_commas: true,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// `text` with comments and trailing commas blanked, at the same byte offsets.
fn plain(text: &str, tokens: &[TokenAndRange<'_>]) -> Result<String, NotJson> {
    let mut out = text.as_bytes().to_vec();
    let mut comma = None;
    for token in tokens {
        match token.token {
            Token::CommentLine(_) | Token::CommentBlock(_) => {
                out[token.range.start..token.range.end].fill(b' ');
                continue;
            }
            Token::CloseBrace | Token::CloseBracket => {
                if let Some(at) = comma {
                    out[at] = b' ';
                }
            }
            _ => {}
        }
        comma = matches!(token.token, Token::Comma).then_some(token.range.start);
    }
    String::from_utf8(out).map_err(|_| NotJson)
}

/// Reads the top level of `text`, keeping the values of `wanted` only.
pub fn top_level(text: &str, wanted: &[&str]) -> Result<Top, NotJson> {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::AsTokens,
        tokens: true,
    };
    let parsed = parse_to_ast(text, &collect, &parse_options()).map_err(|_| NotJson)?;
    let Some(Value::Object(Object { properties, .. })) = parsed.value else {
        return Err(NotJson);
    };
    let plain = plain(text, parsed.tokens.as_deref().unwrap_or_default())?;
    let mut top = Top {
        found: BTreeMap::new(),
        others: Vec::new(),
    };
    for property in properties {
        let range = property.value.range();
        let name = property.name.into_string();
        if wanted.contains(&name.as_str()) {
            top.found
                .insert(name, plain[range.start..range.end].to_owned());
        } else {
            top.others.push(name);
        }
    }
    Ok(top)
}
