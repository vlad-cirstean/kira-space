//! The URL text and its query table, kept as the user typed it: nothing here turns a space into
//! `+` or parses a half-typed address.

use std::collections::BTreeMap;

use super::reference::spans;
use kira_core::percent::decode_strict;

use super::template::encode_component;

/// `base`, then the query without `?`, then the fragment without `#`.
pub fn split(text: &str) -> (&str, &str, &str) {
    let (before, hash) = text.split_once('#').unwrap_or((text, ""));
    let (base, query) = before.split_once('?').unwrap_or((before, ""));
    (base, query, hash)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pair {
    pub name: String,
    pub value: String,
    /// The pair had no `=`, and writes back without one while its value stays empty.
    pub bare: bool,
}

pub fn parse_query(query: &str) -> Vec<Pair> {
    let decode = |s: &str| decode_strict(s).unwrap_or_else(|| s.to_owned());
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            Pair {
                name: decode(name),
                value: decode(value),
                bare: !pair.contains('='),
            }
        })
        .collect()
}

/// A `{{name}}` stays unencoded: no substitution reads its encoded form.
fn encode(text: &str) -> String {
    spans(text)
        .into_iter()
        .map(|span| {
            let raw = &text[span.range];
            match span.reference {
                Some(_) => raw.to_owned(),
                None => encode_component(raw).replace("%2B", "+"),
            }
        })
        .collect()
}

pub fn build_query(pairs: &[Pair]) -> String {
    pairs
        .iter()
        .map(|p| {
            if p.bare && p.value.is_empty() {
                encode(&p.name)
            } else {
                format!("{}={}", encode(&p.name), encode(&p.value))
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// `url` with its query replaced by `pairs`.
pub fn with_query(url: &str, pairs: &[Pair]) -> String {
    let (base, _, hash) = split(url);
    let query = build_query(pairs);
    let mut out = base.to_owned();
    if !query.is_empty() {
        out.push('?');
        out.push_str(&query);
    }
    if !hash.is_empty() {
        out.push('#');
        out.push_str(hash);
    }
    out
}

/// Descriptions by param name from the rows as written; the last row of a name wins.
pub fn param_descriptions<'a>(
    rows: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<String, String> {
    rows.into_iter()
        .filter(|(name, description)| !name.is_empty() && !description.is_empty())
        .map(|(name, description)| (name.to_owned(), description.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_build_are_inverses() {
        for query in [
            "q=hello+world",
            "debug",
            "flag=",
            "region={{region}}",
            "a%20b=c%26d",
            "q=hello+world&debug&page=2",
        ] {
            assert_eq!(build_query(&parse_query(query)), query);
        }
        let pairs = [Pair {
            name: "q".into(),
            value: "prefix {{name}} suffix&more".into(),
            bare: false,
        }];
        assert_eq!(build_query(&pairs), "q=prefix%20{{name}}%20suffix%26more");
        assert_eq!(
            with_query("https://x.test/a?z=1#top", &[]),
            "https://x.test/a#top"
        );
    }
}
