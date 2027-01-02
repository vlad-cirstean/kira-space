use crate::read::{NotJson, top_level};

/// Blanking comments and trailing commas has to leave strings and offsets alone.
#[test]
fn only_wanted_keys_are_read_from_a_file_with_comments() {
    let text = "// é\n{\"a\": {\"url\": \"http://x\", /* c */ \"n\": 1.0,}, \"b\": [1,], }";
    let top = top_level(text, &["a"]).unwrap_or_else(|_| panic!("not read"));
    assert_eq!(
        top.found["a"],
        "{\"url\": \"http://x\",         \"n\": 1.0 }"
    );
    assert_eq!(top.others, ["b"]);
    for refused in ["[1]", "", "{a: 1}", "{\"a\": 1 \"b\": 2}", "{\"a\": 'x'}"] {
        assert_eq!(top_level(refused, &["a"]).err(), Some(NotJson), "{refused}");
    }
}
