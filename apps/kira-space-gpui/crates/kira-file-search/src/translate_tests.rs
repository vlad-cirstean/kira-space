//! `testdata/commits/answers.json` is what the Go commit matcher answered over its `texts`, and
//! every set of letters its expression library reads as one.

use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::*;
use crate::{CommitQuery, CompiledQuery, compile_commit_query};

#[derive(Deserialize)]
struct Reference {
    texts: Vec<String>,
    answers: Vec<Answer>,
    folds: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    query: String,
    regex: bool,
    case_sensitive: bool,
    whole_word: bool,
    error: bool,
    matches: Vec<usize>,
}

fn reference() -> Reference {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/commits/answers.json");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn the_commit_answers_are_the_references() {
    let reference = reference();
    let mut wrong = Vec::new();
    for answer in &reference.answers {
        let compiled = compile_commit_query(CommitQuery {
            text: &answer.query,
            case_sensitive: answer.case_sensitive,
            whole_word: answer.whole_word,
            regex: answer.regex,
        });
        let got = match compiled {
            CompiledQuery::Ok(compiled) => Some(
                reference
                    .texts
                    .iter()
                    .enumerate()
                    .filter(|(_, text)| compiled.pattern.is_match(text))
                    .map(|(at, _)| at)
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        };
        let want = (!answer.error).then(|| answer.matches.clone());
        if got != want {
            wrong.push(format!(
                "{:?} regex={} case={} word={}: got {got:?}, want {want:?}",
                answer.query, answer.regex, answer.case_sensitive, answer.whole_word
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn letters_fold_as_the_references() {
    let mut ours: Vec<String> = FOLDS.groups.iter().map(|g| g.iter().collect()).collect();
    ours.sort();
    let theirs = reference().folds;
    let only = |a: &[String], b: &[String]| -> Vec<String> {
        a.iter().filter(|g| !b.contains(g)).cloned().collect()
    };
    assert_eq!(
        (only(&ours, &theirs), only(&theirs, &ours)),
        (Vec::<String>::new(), Vec::<String>::new())
    );
}
