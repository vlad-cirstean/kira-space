//! JSON pointers into a config value, and the words a field has in a message.

use crate::problem::Message;

pub(crate) fn escape(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

/// `pointer` with `token` appended, escaped.
pub fn child(pointer: &str, token: &str) -> String {
    format!("{pointer}/{}", escape(token))
}

/// `pointer` as `a.b.0`, for a message.
pub(crate) fn field_name(pointer: &str) -> String {
    let Some(rest) = pointer.strip_prefix('/') else {
        return Message::Root.text();
    };
    // Separators first: an escaped `/` must stay one.
    rest.replace('/', ".").replace("~1", "/").replace("~0", "~")
}

/// Whether `pointer` is `base` or lies below it.
pub(crate) fn under(pointer: &str, base: &str) -> bool {
    pointer
        .strip_prefix(base)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}
