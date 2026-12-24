//! New ids, the shape the web app gives them.

/// A random UUID in its hyphenated form.
pub fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// A time-ordered UUID, what the web names its tabs and operations with.
pub fn new_op_uuid() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg(test)]
pub(crate) fn id_list(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}
