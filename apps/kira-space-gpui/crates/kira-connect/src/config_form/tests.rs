use kira_wire::Json;

use super::{CONNECTION_LEAVES, covers, diff};

fn model(set: &[(&[&str], Json)]) -> Json {
    let mut root = Json::default();
    for (path, value) in set {
        let at = path.iter().fold(&mut root, |at, key| &mut at[*key]);
        *at = value.clone();
    }
    root
}

fn told(base: &Json, next: &Json) -> Vec<(String, Option<Json>)> {
    diff(CONNECTION_LEAVES, base, next)
        .into_iter()
        .map(|e| (e.path.join("."), (!e.unset).then_some(e.value)))
        .collect()
}

#[test]
fn a_default_or_an_emptied_value_removes_the_key() {
    let base = model(&[
        (&["name"], "Pg".into()),
        (&["host"], "db".into()),
        (&["port"], 5432.into()),
        (&["color"], "blue".into()),
    ]);
    let next = model(&[
        (&["name"], "".into()),
        (&["host"], "".into()),
        (&["port"], 0.into()),
        (&["color"], "none".into()),
        (&["throttle_per_sec"], 0.into()),
    ]);
    assert_eq!(
        told(&base, &next),
        vec![
            ("name".into(), Some("".into())),
            ("color".into(), None),
            ("host".into(), None),
            ("port".into(), None),
            ("throttle_per_sec".into(), None),
        ]
    );
}

#[test]
fn a_mapping_is_added_or_removed_and_its_leaves_follow() {
    let none = model(&[]);
    let with = model(&[(&["preconnect", "command"], "ssh".into())]);
    let added = told(&none, &with);
    assert_eq!(added[0].0, "preconnect");
    assert_eq!(added[1], ("preconnect.command".into(), Some("ssh".into())));
    assert_eq!(told(&with, &none)[0], ("preconnect".into(), None));
    assert!(told(&with, &with).is_empty());
}

#[test]
fn a_pointer_covers_itself_and_what_is_under_it() {
    assert!(covers("/mcp", "/mcp"));
    assert!(covers("/mcp/read", "/mcp"));
    assert!(!covers("/mcpx", "/mcp"));
}
