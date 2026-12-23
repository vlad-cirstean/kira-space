//! What a draft changed against its base, by field.

use serde::Serialize;
use serde_json::{Map, Value};

/// The fields of `current` that differ from `base`, walking `base`'s fields so a new one needs no
/// edit here. `None` when nothing changed. Fresh copies are equal by value, never by identity.
pub fn changed_fields<S: Serialize>(base: &S, current: &S) -> Option<Map<String, Value>> {
    let (Ok(Value::Object(base)), Ok(Value::Object(current))) =
        (serde_json::to_value(base), serde_json::to_value(current))
    else {
        return None;
    };
    let changed: Map<String, Value> = base
        .keys()
        .filter(|key| base.get(*key) != current.get(*key))
        .map(|key| {
            (
                key.clone(),
                current.get(key).cloned().unwrap_or(Value::Null),
            )
        })
        .collect();
    (!changed.is_empty()).then_some(changed)
}

#[cfg(test)]
mod tests {
    use serde::Serialize;
    use serde_json::json;

    use super::changed_fields;

    #[derive(Serialize)]
    struct Form {
        name: String,
        tags: Vec<String>,
        port: u16,
    }

    #[test]
    fn names_the_fields_that_differ() {
        let base = Form {
            name: "a".into(),
            tags: vec!["x".into()],
            port: 1,
        };
        let same = Form {
            name: "a".into(),
            tags: vec!["x".into()],
            port: 1,
        };
        let next = Form {
            name: "a".into(),
            tags: vec!["x".into(), "y".into()],
            port: 2,
        };
        assert_eq!(changed_fields(&base, &same), None);
        let changed = changed_fields(&base, &next).unwrap();
        assert_eq!(
            serde_json::Value::Object(changed),
            json!({"tags": ["x", "y"], "port": 2})
        );
    }
}
