//! New ids, the shape the web app gives them.

pub use kira_base::ids::{new_id as new_op_uuid, new_user_uuid as new_uuid};

#[cfg(test)]
pub(crate) fn id_list(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}
