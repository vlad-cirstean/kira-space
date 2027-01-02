//! Compares the crate with the answers recorded from the Go app, see
//! `testdata/generator_test.go.txt`.
#![cfg(test)]

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use kira_svc_agents::provider::Catalog;
use kira_svc_scripts::docs::{Decoder, decoder};
use kira_svc_scripts::file::{File, slug};
use kira_svc_scripts::{check, compose, cron, params};
use serde_json::{Value as Json, json};

fn recorded(text: &str) -> Json {
    serde_json::from_str(text).expect("recorded answers")
}

fn str_of<'a>(value: &'a Json, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn list<'a>(value: &'a Json, key: &str) -> &'a [Json] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

/// Numbers print as the Go app prints them: `1`, not `1.0`.
fn plain(mut value: Json) -> Json {
    match &mut value {
        Json::Array(items) => items.iter_mut().for_each(|v| *v = plain(v.take())),
        Json::Object(map) => map.values_mut().for_each(|v| *v = plain(v.take())),
        Json::Number(n) => {
            if let Some(f) = n.as_f64().filter(|f| n.is_f64() && f.fract() == 0.0) {
                value = json!(f as i64);
            }
        }
        _ => {}
    }
    value
}

/// The Go app records a decoded file after its checks trimmed the options in place.
fn trim_options(mut value: Json) -> Json {
    let params = value.get_mut("params").and_then(Json::as_array_mut);
    for param in params.into_iter().flatten() {
        let options = param.get_mut("options").and_then(Json::as_array_mut);
        for option in options.into_iter().flatten() {
            *option = json!(option.as_str().unwrap_or_default().trim());
        }
    }
    value
}

fn setup() -> (Catalog, Decoder, kira_config::DocModel) {
    let files = recorded(include_str!("../testdata/files.json"));
    let models = Catalog {
        aliases: serde_json::from_value(files["models"].clone()).expect("aliases"),
        default: str_of(&files, "default").to_owned(),
        efforts: Vec::new(),
        full_id_prefix: "claude-".to_owned(),
    };
    let (decode, model) =
        decoder(&Arc::new(models.clone()), true, "Space").expect("the run schema");
    (models, decode, model)
}

#[test]
fn run_files_match() {
    let (models, decode, _) = setup();
    let files = recorded(include_str!("../testdata/files.json"));
    let mut wrong = Vec::new();
    for case in list(&files, "cases") {
        let (name, text) = (str_of(case, "file"), str_of(case, "text"));
        let got = decode.decode(name, text.as_bytes());
        let want = &case["problem"];
        let file = match got {
            Err(problem) => {
                let got = serde_json::to_value(&problem).expect("problem");
                // The wording of a YAML syntax error is the parser library's.
                let syntax = |v: &Json| str_of(v, "message").starts_with("Invalid YAML syntax: ");
                if &got != want && !(syntax(&got) && syntax(want)) {
                    wrong.push(format!("{text:?}\n  want {want}\n  got  {got}"));
                }
                continue;
            }
            Ok(file) => file,
        };
        if !want.is_null() {
            wrong.push(format!("{text:?}\n  want {want}\n  got  no problem"));
            continue;
        }
        let value = trim_options(plain(serde_json::to_value(&file).expect("file")));
        if value != case["value"] {
            wrong.push(format!(
                "{text:?}\n  value {}\n  got   {value}",
                case["value"]
            ));
        }
        let mut fields = file.fields();
        check::validate(&mut fields, &models).expect("a file that decodes is valid");
        let got = plain(serde_json::to_value(&fields).expect("fields"));
        if got != case["fields"] {
            wrong.push(format!(
                "{text:?}\n  fields {}\n  got    {got}",
                case["fields"]
            ));
        }
        let written = File::of(&fields);
        let rendered = written.render().expect("render");
        if rendered != str_of(case, "rendered") {
            wrong.push(format!(
                "{text:?}\n  rendered {:?}\n  got      {rendered:?}",
                str_of(case, "rendered")
            ));
        }
        let again = decode
            .decode(name, rendered.as_bytes())
            .expect("a written file reads back");
        assert_eq!(again.fields().name, fields.name);
        assert_eq!(
            File::of(&{
                let mut fields = again.fields();
                check::validate(&mut fields, &models).expect("valid");
                fields
            }),
            written
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn docs_match() {
    let (_, _, model) = setup();
    assert_eq!(
        kira_config::render_agents_md(&model),
        include_str!("../testdata/AGENTS.md.txt")
    );
}

#[test]
fn values_and_prompts_match() {
    let answers = recorded(include_str!("../testdata/smart.json"));
    for (name, want) in answers["slugs"].as_object().expect("slugs") {
        assert_eq!(Some(slug(name).as_str()), want.as_str(), "slug of {name:?}");
    }
    let params: Vec<kira_wire::scripts::Param> = list(&answers, "params")
        .iter()
        .map(|p| {
            let strings = |key: &str| {
                list(p, key)
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            };
            let mut p = p.clone();
            p["options"] = json!(strings("options"));
            p["default"] = json!(strings("default"));
            serde_json::from_value(p).expect("param")
        })
        .collect();

    for case in list(&answers, "values") {
        let given: BTreeMap<String, Vec<String>> =
            serde_json::from_value(case["given"].clone()).expect("given");
        match params::values(&params, &given) {
            Err(error) => assert_eq!(error, str_of(case, "error"), "{given:?}"),
            Ok(got) => {
                assert_eq!(str_of(case, "error"), "", "{given:?}");
                let values: Vec<Json> = got
                    .values
                    .iter()
                    .map(|v| json!({"Name": v.name, "Secret": v.secret, "Rendered": v.rendered, "Env": v.env}))
                    .collect();
                assert_eq!(values, list(case, "values"), "{given:?}");
                assert_eq!(
                    json!(got.missing),
                    json!(list(case, "missing")),
                    "{given:?}"
                );
            }
        }
    }

    for case in list(&answers, "compose") {
        let text = str_of(case, "text");
        let vals: BTreeMap<String, String> =
            serde_json::from_value(case["vals"].clone()).expect("vals");
        let parts = compose::compose(text, &vals);
        assert_eq!(json!(parts), case["parts"], "parts of {text:?}");
        assert_eq!(
            json!(compose::known_vars(text, &params)),
            json!(list(case, "used"))
        );
    }
}

fn cron_key(error: &kira_svc_scripts::model::ScriptError) -> &str {
    error.key
}

#[test]
fn cron_matches() {
    let answers = recorded(include_str!("../testdata/cron.json"));
    let mut wrong = Vec::new();
    for case in list(&answers, "valid") {
        let expr = str_of(case, "expr");
        let got = cron::check(expr).err();
        let got = got.as_ref().map_or("", cron_key);
        if got != str_of(case, "key") {
            wrong.push(format!(
                "check {expr:?}: want {:?}, got {got:?}",
                str_of(case, "key")
            ));
        }
    }
    let cases = list(&answers, "next").iter().map(|c| (c, 6));
    let counted = list(&answers, "count").iter().zip([99, 0]);
    for (case, count) in cases.chain(counted) {
        let (expr, zone) = (str_of(case, "expr"), str_of(case, "zone"));
        let after: Timestamp = str_of(case, "after").parse().expect("after");
        let got: Vec<String> =
            match cron::next(expr, zone, &after.to_zoned_datetime(TimeZone::UTC), count) {
                Ok(list) => list
                    .iter()
                    .map(|at| {
                        let text = at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
                        match text.strip_suffix("+00:00") {
                            Some(head) => format!("{head}Z"),
                            None => text,
                        }
                    })
                    .collect(),
                Err(error) => {
                    assert_eq!(cron_key(&error), str_of(case, "error"), "{expr:?} {zone}");
                    Vec::new()
                }
            };
        if json!(got) != case["fires"] {
            wrong.push(format!(
                "next {expr:?} {zone} after {after}\n  want {}\n  got  {}",
                case["fires"],
                json!(got)
            ));
        }
    }
    for (name, known) in answers["zones"].as_object().expect("zones") {
        // Old link names come from the host's zone data, which may ship without them.
        if name.starts_with("US/") && cron::check_zone(name).is_err() {
            continue;
        }
        if cron::check_zone(name).is_ok() != known.as_bool().unwrap_or_default() {
            wrong.push(format!("zone {name:?}: want {known}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
