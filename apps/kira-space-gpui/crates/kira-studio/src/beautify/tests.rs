use std::collections::HashMap;
use std::path::Path;

use kira_i18n::Arg;
use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Corpus {
    json: Vec<serde_json::Value>,
    #[serde(rename = "jsonInvalid")]
    json_invalid: Vec<String>,
    xml: Vec<String>,
    #[serde(rename = "xmlInvalid")]
    xml_invalid: Vec<String>,
    shell: Vec<String>,
}

#[derive(Deserialize)]
struct Golden {
    json: HashMap<String, JsonGolden>,
    xml: HashMap<String, XmlGolden>,
    shell: HashMap<String, ShellGolden>,
}

#[derive(Deserialize)]
struct ShellGolden {
    indented: Outcome,
    compact: Outcome,
}

#[derive(Deserialize)]
struct Outcome {
    #[serde(default)]
    text: String,
    ok: bool,
    reason: Option<Wanted>,
}

#[derive(Deserialize)]
struct Wanted {
    key: String,
    #[serde(default)]
    params: HashMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct Scan {
    ok: bool,
    offset: Option<usize>,
}

#[derive(Deserialize)]
struct JsonGolden {
    indented: Outcome,
    compact: Outcome,
    scan: Scan,
}

#[derive(Deserialize)]
struct XmlGolden {
    indented: Outcome,
    compact: Outcome,
    #[serde(rename = "scanOk")]
    scan_ok: bool,
}

fn read<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../kira-space/tests/unit/studio/testdata/beautify");
    serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
}

fn check(input: &str, got: Result<String, Reason>, want: &Outcome) {
    match got {
        Ok(text) => {
            assert!(want.ok, "{input:?} should fail");
            assert_eq!(text, want.text, "{input:?}");
        }
        Err(reason) => {
            let wanted = want
                .reason
                .as_ref()
                .unwrap_or_else(|| panic!("{input:?} failed: {}", reason.message.key()));
            assert_eq!(reason.message.key(), wanted.key, "{input:?}");
            let params: HashMap<String, String> = reason
                .params
                .into_iter()
                .map(|(name, value)| match value {
                    Arg::Text(text) => (name.to_owned(), text),
                    Arg::Count(n) => (name.to_owned(), n.to_string()),
                })
                .collect();
            let want_params: HashMap<String, String> = wanted
                .params
                .iter()
                .map(|(name, value)| {
                    let text = value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned);
                    (name.clone(), text)
                })
                .collect();
            assert_eq!(params, want_params, "{input:?}");
        }
    }
}

#[test]
fn corpus_matches_the_web_golden() {
    let corpus: Corpus = read("corpus.json");
    let golden: Golden = read("golden.json");
    let json_inputs = corpus
        .json
        .iter()
        .filter_map(serde_json::Value::as_str)
        .chain(corpus.json_invalid.iter().map(String::as_str));
    for input in json_inputs {
        let want = &golden.json[input];
        check(input, json(input, Mode::Indented), &want.indented);
        check(input, json(input, Mode::Compact), &want.compact);
        match scan_json(input) {
            Ok(()) => assert!(want.scan.ok, "{input:?}"),
            Err(offset) => assert_eq!((false, offset), (want.scan.ok, want.scan.offset)),
        }
    }
    for input in corpus.xml.iter().chain(&corpus.xml_invalid) {
        let want = &golden.xml[input];
        check(input, xml(input, Mode::Indented), &want.indented);
        check(input, xml(input, Mode::Compact), &want.compact);
        assert_eq!(is_xml(input), want.scan_ok, "{input:?}");
    }
    for input in &corpus.shell {
        let want = &golden.shell[input];
        check(input, shell(input, Mode::Indented), &want.indented);
        check(input, shell(input, Mode::Compact), &want.compact);
    }
}

#[test]
fn oversized_output_is_refused() {
    let too_large = studio::BEAUTIFY_NESTED_TOO_DEEP_ERROR.key();
    let items = "1,".repeat(300_000);
    let text = format!("{}{items}1{}", "[".repeat(999), "]".repeat(999));
    assert_eq!(
        json(&text, Mode::Indented).unwrap_err().message.key(),
        too_large
    );
    assert_eq!(json(&text, Mode::Compact).unwrap(), text);
    let text = format!(
        "{}{}{}",
        "<a>".repeat(999),
        "<b/>".repeat(300_000),
        "</a>".repeat(999)
    );
    assert_eq!(
        xml(&text, Mode::Indented).unwrap_err().message.key(),
        too_large
    );
}

#[test]
fn extreme_nesting_is_refused() {
    let deep = "[".repeat(200_000) + &"]".repeat(200_000);
    assert_eq!(scan_json(&deep), Err(None));
    let deep = "<a>".repeat(200_000) + &"</a>".repeat(200_000);
    assert!(!is_xml(&deep));
}

#[test]
fn shell_literals_keep_their_values() {
    let text = "{ name: 'a', _id: ObjectId(\"1\"), n: [1.50, {}], }";
    assert_eq!(
        shell(text, Mode::Indented).unwrap(),
        "{\n  \"name\": 'a',\n  \"_id\": ObjectId(\"1\"),\n  \"n\": [\n    1.50,\n    {}\n  ]\n}"
    );
    assert_eq!(
        shell(text, Mode::Compact).unwrap(),
        "{\"name\":'a',\"_id\":ObjectId(\"1\"),\"n\":[1.50,{}]}"
    );
    assert!(shell("{a: b}", Mode::Compact).is_err());
}
