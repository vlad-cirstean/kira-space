//! What the variables file dialog writes, in the file's own keys, and the rows it rewrites.

use kira_wire::Json;
use kira_wire::configfs::Edit;

use super::config_form::{self, KeyDefault, Leaf, leaf, mapping, optional};

/// Every leaf the dialog writes. A collection's name and description never change here.
const LEAVES: [Leaf; 8] = [
    leaf(&["name"], KeyDefault::Never),
    optional(&["description"]),
    leaf(&["color"], KeyDefault::Str("none")),
    leaf(&["agentAutoApproveReads"], KeyDefault::Bool(false)),
    mapping(&["agentReview"]),
    leaf(&["agentReview", "read"], KeyDefault::Str("inherit")),
    leaf(&["agentReview", "write"], KeyDefault::Str("inherit")),
    optional(&["variables"]),
];

/// The edits taking the file's parsed `base` to `model`.
pub fn diff(base: &Json, model: &Json) -> Vec<Edit> {
    config_form::diff(&LEAVES, base, model)
}

/// A variable row as the file holds it: empty keys dropped, and a secret never keeps a plain
/// value.
pub fn clean_variable(variable: &Json) -> Json {
    let text = |key: &str| {
        variable
            .get(key)
            .and_then(Json::as_str)
            .filter(|v| !v.is_empty())
    };
    let mut out = serde_json::Map::new();
    let secret = text("secret");
    let agent = variable.get("agent").and_then(Json::as_bool) == Some(true);
    for (key, value) in [
        ("name", variable.get("name").and_then(Json::as_str)),
        ("secret", secret),
        ("value", text("value").filter(|_| secret.is_none())),
        ("description", text("description")),
    ] {
        if let Some(value) = value {
            out.insert(key.to_owned(), value.into());
        }
    }
    if agent {
        out.insert("agent".to_owned(), true.into());
        if secret.is_some()
            && let Some(hosts) = variable.get("agentHosts").and_then(Json::as_array)
            && !hosts.is_empty()
        {
            out.insert("agentHosts".to_owned(), hosts.clone().into());
        }
    }
    Json::Object(out)
}
