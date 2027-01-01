//! The overrides file as config sync reads and writes it: by prompt id, over bytes.

use std::collections::BTreeMap;

use crate::check::{unknown, validate_changes, validate_text};
use crate::prompt::default_text;
use crate::registry::entry;
use crate::store::{Document, Stored, VERSION, document_bytes, hash, parse_document};

/// The override texts of an overrides file by prompt id; no bytes are no overrides.
pub fn decode_overrides(data: &[u8]) -> Result<BTreeMap<String, String>, String> {
    if data.is_empty() {
        return Ok(BTreeMap::new());
    }
    let document = parse_document(data)?;
    Ok(document
        .overrides
        .into_iter()
        .map(|(id, stored)| (id, stored.text))
        .collect())
}

/// `texts` as an overrides file built on `base`, the current file, which may be empty. A text that
/// `base` already holds keeps its record, and the revision moves only when something changed.
pub fn encode_overrides(
    base: &[u8],
    texts: &BTreeMap<String, String>,
    now_ms: i64,
) -> Result<Vec<u8>, String> {
    let mut current = if base.is_empty() {
        Document {
            version: VERSION,
            ..Document::default()
        }
    } else {
        parse_document(base)?
    };
    let mut dirty = texts.len() != current.overrides.len();
    let mut next = BTreeMap::new();
    for (id, text) in texts {
        let Some(entry) = entry(id) else {
            return Err(format!("unknown prompt {id:?}"));
        };
        let stored = match current.overrides.remove(id) {
            Some(stored) if stored.text == *text => stored,
            _ => {
                dirty = true;
                Stored {
                    text: text.clone(),
                    default_hash: hash(entry.default),
                    updated_at: now_ms,
                }
            }
        };
        next.insert(id.clone(), stored);
    }
    current.overrides = next;
    current.revision = current.revision.saturating_add(u64::from(dirty));
    document_bytes(&current)
}

/// The first finding for `texts` taken together as overrides, none when all pass. It never quotes a
/// text.
pub fn validate_overrides(texts: &BTreeMap<String, String>) -> Option<String> {
    for (id, text) in texts {
        if entry(id).is_none() {
            return Some(unknown(id).message);
        }
        if let Some(problem) = validate_text(id, text, &default_text).into_iter().next() {
            return Some(problem.message);
        }
    }
    validate_changes(texts, &default_text)
        .into_iter()
        .next()
        .map(|problem| problem.message)
}
