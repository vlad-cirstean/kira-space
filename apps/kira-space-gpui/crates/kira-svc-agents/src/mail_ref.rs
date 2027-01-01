//! The delivery mark of a mail in a prompt.

use std::sync::LazyLock;

use regex::Regex;

/// A mark on a line of its own; an indented copy quoted in a message is not one.
static LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^\[kira-mail ([A-Za-z0-9]{10})\]\r?$").ok());

/// The delivery refs of `prompt`, in order.
pub fn mail_refs(prompt: &str) -> Vec<String> {
    LINE.iter()
        .flat_map(|line| line.captures_iter(prompt))
        .map(|found| found[1].to_owned())
        .collect()
}
