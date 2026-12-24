use std::collections::HashSet;

use super::*;

#[test]
fn shell_text_of_every_wrapper() {
    let shell = |value: &str| {
        let text = shell_text(&format!("{{\"v\":{value}}}"));
        let inner = text.strip_prefix("{\n  \"v\": ").unwrap_or(&text);
        inner.strip_suffix("\n}").unwrap_or(inner).to_owned()
    };
    let cases = [
        (
            r#"{"$oid":"507f1f77bcf86cd799439011"}"#,
            r#"ObjectId("507f1f77bcf86cd799439011")"#,
        ),
        (
            r#"{"$date":{"$numberLong":"1704067200000"}}"#,
            r#"ISODate("2024-01-01T00:00:00.000Z")"#,
        ),
        (
            r#"{"$date":"2024-01-01T00:00:00.000Z"}"#,
            r#"ISODate("2024-01-01T00:00:00.000Z")"#,
        ),
        (r#"{"$numberInt":"42"}"#, "NumberInt(42)"),
        (
            r#"{"$numberLong":"9223372036854775807"}"#,
            r#"NumberLong("9223372036854775807")"#,
        ),
        (r#"{"$numberDecimal":"19.99"}"#, r#"NumberDecimal("19.99")"#),
        (r#"{"$numberDouble":"3.14"}"#, "3.14"),
        (
            r#"{"$numberDouble":"NaN"}"#,
            "{\n    \"$numberDouble\": \"NaN\"\n  }",
        ),
    ];
    for (value, want) in cases {
        assert_eq!(shell(value), want, "{value}");
    }
    let verbatim = [
        r#"{"$binary":{"base64":"Zm9vYmFy","subType":"00"}}"#,
        r#"{"$timestamp":{"t":1700000000,"i":1}}"#,
        r#"{"$regularExpression":{"pattern":"^abc$","options":"i"}}"#,
        r#"{"$code":"function() { return x; }","$scope":{"x":1}}"#,
        r#"{"$ref":"other","$id":{"$oid":"507f1f77bcf86cd799439012"},"$db":"mydb"}"#,
        r#"{"$minKey":1}"#,
        r#"{"$maxKey":1}"#,
    ];
    for value in verbatim {
        assert_eq!(shell(value), value);
    }
}

#[test]
fn bodies_that_are_not_documents() {
    let raw = "{not valid json";
    for text in [shell_text(raw), relaxed_text(raw), plain_json(raw)] {
        assert_eq!(text, raw);
    }
    assert!(parse("[1,2,3]").is_none());
    let sentinel = r#"{"d":{"$date":{"$numberLong":"9223372036854775807"}}}"#;
    assert!(shell_text(sentinel).contains("9223372036854775807"));
    assert!(relaxed_text(sentinel).contains("9223372036854775807"));
}

#[test]
fn id_labels() {
    let label = |id: &str| {
        let (text, kind) = id_label(id);
        (text, kind.name())
    };
    assert_eq!(
        label(r#"{"$numberLong":"123"}"#),
        (r#"NumberLong("123")"#.to_owned(), "Int64")
    );
    assert_eq!(
        label(r#"{"$binary":{"base64":"AAAA","subType":"04"}}"#).1,
        "UUID"
    );
    assert_eq!(label("\"plain\""), ("\"plain\"".to_owned(), "json"));
    assert_eq!(label("42"), ("42".to_owned(), "json"));
    assert_eq!(label("not-json"), ("not-json".to_owned(), "json"));
}

#[test]
fn relaxed_unwraps_numbers_and_dates_only() {
    assert_eq!(
        relaxed_text(r#"{"a":{"$numberInt":"5"},"b":{"$numberDouble":"3.0"}}"#),
        "{\n  \"a\": 5,\n  \"b\": 3\n}"
    );
    assert_eq!(
        relaxed_text(r#"{"n":{"$numberLong":"9007199254740993"}}"#),
        "{\n  \"n\": {\n    \"$numberLong\": \"9007199254740993\"\n  }\n}"
    );
    assert_eq!(
        relaxed_text(r#"{"d":{"$date":{"$numberLong":"1704067200000"}}}"#),
        "{\n  \"d\": {\n    \"$date\": \"2024-01-01T00:00:00.000Z\"\n  }\n}"
    );
    let body = r#"{"_id":{"$oid":"507f1f77bcf86cd799439011"}}"#;
    assert_eq!(
        relaxed_text(body),
        "{\n  \"_id\": {\n    \"$oid\": \"507f1f77bcf86cd799439011\"\n  }\n}"
    );
}

#[test]
fn plain_json_drops_every_annotation() {
    let body = concat!(
        r#"{"_id":{"$oid":"507f"},"d":{"$date":"2024-01-01T00:00:00Z"},"#,
        r#""n":{"$numberDecimal":"19.99"},"x":{"$numberDouble":"NaN"},"#,
        r#""r":{"$regularExpression":{"pattern":"^a+$","options":"i"}},"#,
        r#""f":{"$code":"go"},"b":{"$binary":{"base64":"ZA==","subType":"00"}}}"#
    );
    let got: serde_json::Value = serde_json::from_str(&plain_json(body)).unwrap_or_default();
    assert_eq!(
        got,
        serde_json::json!({
            "_id": "507f", "d": "2024-01-01T00:00:00.000Z", "n": 19.99, "x": "NaN",
            "r": "^a+$", "f": "go", "b": { "binary": { "base64": "ZA==", "subType": "00" } },
        })
    );
}

#[test]
fn lines_follow_the_toggled_paths() {
    let root = parse(r#"{"b":{"c":1},"a":[2]}"#);
    let Some(root) = root else {
        panic!("a document");
    };
    let shown = |toggled: &[&str], open| {
        let toggled: HashSet<String> = toggled.iter().map(|&s| s.to_owned()).collect();
        let all = lines(&root, &toggled, open);
        all.iter().map(|l| l.node.path.clone()).collect::<Vec<_>>()
    };
    assert_eq!(shown(&[], false), ["b", "a"]);
    assert_eq!(shown(&["a"], false), ["b", "a", "a.0"]);
    assert_eq!(shown(&["a"], true), ["b", "b.c", "a"]);
}

#[test]
fn sort_text_round_trips() {
    let sort = parse_sort("createdAt: -1, \"a b\": asc, junk");
    assert_eq!(sort_text(sort.as_ref()), "{ createdAt: -1, \"a b\": 1 }");
    assert_eq!(parse_sort(&sort_text(sort.as_ref())), sort);
    assert_eq!(parse_sort("{}"), None);
    assert_eq!(sort_text(None), "");
}

#[test]
fn closing_the_fields_menu() {
    let names = |list: &[&str]| list.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
    let (ab, a) = (names(&["a", "b"]), names(&["a"]));
    assert_eq!(projection_on_close(&ab, &ab, 2, false), None);
    assert_eq!(
        projection_on_close(&a, &ab, 2, false),
        Some(Some(a.clone()))
    );
    assert_eq!(projection_on_close(&[], &ab, 2, false), Some(None));
    assert_eq!(projection_on_close(&ab, &ab, 2, true), Some(None));
}
