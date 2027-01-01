//! The protected tokens a rewrite of a text dropped: template actions, quoted spans, numbers,
//! identifiers, argument names and negations.

use std::collections::BTreeMap;

use regex::Regex;

pub(crate) struct Loss {
    actions: Regex,
    /// Numbers, backtick spans, quoted spans, identifiers.
    tokens: [Regex; 4],
    negations: Regex,
    words: Regex,
}

fn counts<'a>(re: &Regex, text: &'a str) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for found in re.find_iter(text) {
        *out.entry(found.as_str()).or_insert(0) += 1;
    }
    out
}

impl Loss {
    pub(crate) fn new() -> Result<Self, regex::Error> {
        let re = Regex::new;
        Ok(Self {
            actions: re(r"\{\{.*?\}\}")?,
            tokens: [
                re(r"[0-9]+(?:\.[0-9]+)?")?,
                re("`[^`]+`")?,
                re(r#""[^"\n]+""#)?,
                re(concat!(
                    r"[A-Za-z0-9]+(?:[_.][A-Za-z0-9]+)+",
                    r"|(?-u:\b)[a-z]+[A-Z][A-Za-z0-9]*(?-u:\b)"
                ))?,
            ],
            negations: re(concat!(
                r"(?i)(?-u:\b)(?:not|never|no|only|except)(?-u:\b)",
                r"|n't(?-u:\b)"
            ))?,
            words: re(r"[A-Za-z_][A-Za-z0-9_]*")?,
        })
    }

    /// What `new` no longer has of `old`, sorted; `fields` are the argument names to keep.
    pub(crate) fn lost(&self, old: &str, new: &str, fields: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        let actions = |text: &str| -> Vec<String> {
            self.actions
                .find_iter(text)
                .map(|found| found.as_str().to_owned())
                .collect()
        };
        let (before, after) = (actions(old), actions(new));
        if before != after {
            out.push(format!(
                "actions {} changed to {}",
                before.join(" "),
                after.join(" ")
            ));
        }
        let old = self.actions.replace_all(old, "");
        let new = self.actions.replace_all(new, "");
        for re in &self.tokens {
            let kept = counts(re, &new);
            out.extend(
                counts(re, &old)
                    .into_keys()
                    .filter(|token| !kept.contains_key(token))
                    .map(str::to_owned),
            );
        }
        let (had, has) = (counts(&self.words, &old), counts(&self.words, &new));
        out.extend(
            fields
                .iter()
                .filter(|field| had.contains_key(*field) && !has.contains_key(*field))
                .map(|field| format!("field {field}")),
        );
        let (old, new) = (old.to_ascii_lowercase(), new.to_ascii_lowercase());
        let kept = counts(&self.negations, &new);
        for (word, count) in counts(&self.negations, &old) {
            let left = kept.get(word).copied().unwrap_or(0);
            if left < count {
                out.push(format!("negation \"{word}\" ({count} to {left})"));
            }
        }
        out.sort();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Loss;

    #[derive(serde::Deserialize)]
    struct Case {
        old: String,
        new: String,
        fields: Option<Vec<String>>,
        lost: Option<Vec<String>>,
    }

    #[test]
    fn losses_are_listed_as_go_did() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../../testdata/go/textloss.json")).unwrap();
        let loss = Loss::new().unwrap();
        for case in cases {
            let fields = case.fields.unwrap_or_default();
            let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
            assert_eq!(
                loss.lost(&case.old, &case.new, &fields),
                case.lost.unwrap_or_default(),
                "{}",
                case.old
            );
        }
    }

    #[test]
    fn a_rewrite_is_reported_by_what_it_dropped() {
        let cases: &[(&str, &str, &[&str], &[&str])] = &[
            ("Set `max` to 30 s.", "Set `max` 30 s.", &[], &[]),
            (
                "Timeout is 30 s in `cfg.go`.",
                "Timeout in file.",
                &[],
                &["30", "`cfg.go`", "cfg.go"],
            ),
            (
                "Never retry; do not wait.",
                "Never retry; wait.",
                &[],
                &["negation \"not\" (1 to 0)"],
            ),
            ("No retry. Not twice.", "No retry; not twice.", &[], &[]),
            (
                "Fill reason and fact.",
                "Fill fact.",
                &["reason", "fact"],
                &["field reason"],
            ),
            (
                "Hello {{.Name}}.",
                "Hello.",
                &[],
                &["actions {{.Name}} changed to "],
            ),
            ("Use Postgres at a/b.", "Use it.", &[], &[]),
        ];
        let loss = Loss::new().unwrap();
        for (old, new, fields, want) in cases {
            assert_eq!(loss.lost(old, new, fields), *want, "{old}");
        }
    }
}
