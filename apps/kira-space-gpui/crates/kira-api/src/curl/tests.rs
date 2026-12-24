use std::path::Path;

use kira_i18n::Arg;
use serde_json::{Value, json};

use super::{WarningKind, looks_like_curl, parse_curl, tokenize};

/// The corpus the web parser runs too.
fn corpus(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../packages/api-core/test")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cases<'a>(corpus: &'a Value, key: &str) -> &'a [Value] {
    let cases = corpus[key].as_array().unwrap();
    assert!(!cases.is_empty());
    cases
}

fn kind_name(kind: WarningKind) -> &'static str {
    match kind {
        WarningKind::ShellOperator => "shell-operator",
        WarningKind::UnknownFlag => "unknown-flag",
        WarningKind::UnsupportedFlag => "unsupported-flag",
        WarningKind::MethodCoerced => "method-coerced",
        WarningKind::MultipleUrls => "multiple-urls",
        WarningKind::HeaderMalformed => "header-malformed",
        WarningKind::DataFileInline => "data-file-inline",
        WarningKind::UnresolvedFile => "unresolved-file",
        WarningKind::FormFileContent => "form-file-content",
        WarningKind::FormFilename => "form-filename",
        WarningKind::ImpliedContentType => "implied-content-type",
        WarningKind::CredentialInCommand => "credential-in-command",
        WarningKind::NoUrl => "no-url",
    }
}

fn kinds(warnings: &[super::CurlWarning]) -> Value {
    warnings.iter().map(|w| kind_name(w.kind)).collect()
}

#[test]
fn tokenize_corpus() {
    let corpus = corpus("curl-cases.json");
    for case in cases(&corpus, "tokenize") {
        let name = case["name"].as_str().unwrap();
        let result = tokenize(case["command"].as_str().unwrap());
        if let Some(error) = case["error"].as_str() {
            assert_eq!(result.err(), Some(error), "{name}");
            continue;
        }
        let (argv, warnings) = result.unwrap_or_else(|e| panic!("{name}: {e}"));
        let list = |key: &str| case.get(key).cloned().unwrap_or_else(|| json!([]));
        assert_eq!(json!(argv), list("argv"), "{name}");
        assert_eq!(kinds(&warnings), list("warnings"), "{name}");
    }
}

#[test]
fn parse_corpus() {
    let corpus = corpus("curl-cases.json");
    for case in cases(&corpus, "parse") {
        let name = case["name"].as_str().unwrap();
        let parsed =
            parse_curl(case["command"].as_str().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut want = json!({
            "method": "GET", "url": "", "headers": [], "bodyMode": "none", "body": "",
            "code": "", "codeLanguage": "json", "urlEncoded": [], "formData": [],
            "binaryFile": null,
        });
        for (key, value) in case["want"].as_object().unwrap() {
            want[key] = value.clone();
        }
        let mut got = serde_json::to_value(&parsed.request).unwrap();
        got.as_object_mut().unwrap().remove("paramDescriptions");
        assert_eq!(got, want, "{name}");
        assert_eq!(kinds(&parsed.warnings), case["warnings"], "{name}");
    }
}

#[test]
fn get_query_matches_curl_on_the_wire() {
    let recorded = corpus("testdata/curl-g-wire.json");
    for case in cases(&recorded, "cases") {
        let name = case["name"].as_str().unwrap();
        let parsed = parse_curl(case["command"].as_str().unwrap()).unwrap();
        let url = url::Url::parse(&parsed.request.url).unwrap();
        let target = format!("{}?{}", url.path(), url.query().unwrap_or_default());
        assert_eq!(target, case["requestTarget"].as_str().unwrap(), "{name}");
    }
}

#[test]
fn ansi_c_and_double_quotes_decode() {
    let argv = |text| tokenize(text).unwrap().0;
    assert_eq!(
        argv(r#"curl $'a\'b\n\x41\101\u00e9\ud83d\ude00' "q\"\\\n" $"c" '\n'"#),
        ["a'b\nAA\u{e9}\u{1f600}", "q\"\\\\n", "c", "\\n"]
    );
}

#[test]
fn broken_and_quiet_commands() {
    assert!(parse_curl("curl 'https://h").is_err());

    let two = parse_curl("curl https://a https://b").unwrap();
    assert_eq!(two.request.url, "https://a");
    assert_eq!(two.warnings[0].params, [("count", Arg::Count(1))]);

    let parsed =
        parse_curl("curl --retry 3 --my-flag https://h/x -sSL --compressed -o out.txt").unwrap();
    assert_eq!(parsed.request.url, "https://h/x");
    assert_eq!(kinds(&parsed.warnings), json!(["unknown-flag"]));
}

#[test]
fn only_a_curl_command_is_taken_from_a_paste() {
    for text in [
        "curl https://api.example.com/users",
        "\n\n   curl https://x.dev  ",
        "$ curl https://x.dev",
        "# curl https://x.dev",
        "> curl https://x.dev",
        "% curl https://x.dev",
        "❯ curl https://x.dev",
        "curl 'https://x.dev' \\\n  -H 'Accept: application/json'",
        "/usr/bin/curl https://x.dev",
        "C:\\tools\\curl.exe https://x.dev",
        "\"C:\\Program Files\\curl.exe\" https://x.dev",
        "CURL https://x.dev",
    ] {
        assert!(looks_like_curl(text), "{text}");
    }
    for text in [
        "https://api.example.com/curl",
        "curl-config --version",
        "wget https://h",
        "curlopts https://x.dev",
        "curl",
        "  curl  ",
        "$ curl\n",
        "POST /users HTTP/1.1\ncurl https://x.dev",
        "",
        "   \n\t\n",
        "{\"name\":\"gizmo\",\"cmd\":\"curl x\"}",
    ] {
        assert!(!looks_like_curl(text), "{text}");
    }
}
