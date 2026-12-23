//! `t(message, params)`: the catalog text with its parameters filled in.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use icu_locale_core::Locale;

use crate::format;
use crate::message::{self, Message, Part};

type Branches = Rc<Vec<Vec<Part>>>;

/// A value for a placeholder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// Inserted as it is.
    Text(String),
    /// Grouped in the locale; the value of `count` also picks the branch.
    Count(i64),
}

impl From<&str> for Arg {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for Arg {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i64> for Arg {
    fn from(value: i64) -> Self {
        Self::Count(value)
    }
}

impl From<i32> for Arg {
    fn from(value: i32) -> Self {
        Self::Count(i64::from(value))
    }
}

impl From<u32> for Arg {
    fn from(value: u32) -> Self {
        Self::Count(i64::from(value))
    }
}

impl From<usize> for Arg {
    fn from(value: usize) -> Self {
        Self::Count(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

/// The locale, the pseudo switch and the parameters every message may use.
#[derive(Clone, Debug)]
pub struct Translator {
    locale: Locale,
    pseudo: bool,
    defaults: BTreeMap<String, Arg>,
    /// Parsed messages by key and pseudo switch, shared by clones: a message parses once.
    parsed: Rc<RefCell<HashMap<(&'static str, bool), Branches>>>,
}

impl Translator {
    pub fn new(locale: Locale) -> Self {
        Self {
            locale,
            pseudo: false,
            defaults: BTreeMap::new(),
            parsed: Rc::default(),
        }
    }

    fn branches(&self, message: Message) -> Option<Branches> {
        let slot = (message.key(), self.pseudo);
        if let Some(hit) = self.parsed.borrow().get(&slot) {
            return Some(hit.clone());
        }
        let text = if self.pseudo {
            message::pseudo(message.text())
        } else {
            message.text().to_owned()
        };
        match message::parse(&text) {
            Ok(branches) => {
                let branches = Rc::new(branches);
                self.parsed.borrow_mut().insert(slot, branches.clone());
                Some(branches)
            }
            Err(error) => {
                debug_assert!(false, "{}: {error}", message.key());
                None
            }
        }
    }

    /// The pseudo locale of the look check: each branch wrapped in `⟦ ⟧`.
    pub fn pseudo(mut self, on: bool) -> Self {
        self.pseudo = on;
        self
    }

    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    /// Parameters a message may use without the call passing them, such as the agent's names.
    pub fn set_defaults(&mut self, defaults: impl IntoIterator<Item = (String, Arg)>) {
        self.defaults = defaults.into_iter().collect();
    }

    /// A parameter missing at a call panics in a debug build; a release build shows `{name}`.
    pub fn t(&self, message: Message, params: &[(&str, Arg)]) -> String {
        let Some(branches) = self.branches(message) else {
            return message.key().to_owned();
        };
        let lookup = |name: &str| {
            params
                .iter()
                .find(|(given, _)| *given == name)
                .map(|(_, arg)| arg)
                .or_else(|| self.defaults.get(name))
        };
        let index = if branches.len() > 1 {
            match lookup("count") {
                Some(Arg::Count(n)) => message::branch_index(*n, branches.len()),
                _ => {
                    debug_assert!(false, "{} needs a numeric count", message.key());
                    0
                }
            }
        } else {
            0
        };
        let mut out = String::new();
        for part in branches.get(index).map(Vec::as_slice).unwrap_or_default() {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Param(name) => match lookup(name) {
                    Some(Arg::Text(text)) => out.push_str(text),
                    Some(Arg::Count(n)) => out.push_str(&format::count(&self.locale, *n)),
                    None => {
                        #[cfg(debug_assertions)]
                        panic!("{} lacks parameter {name}", message.key());
                        #[cfg(not(debug_assertions))]
                        {
                            out.push('{');
                            out.push_str(name);
                            out.push('}');
                        }
                    }
                },
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use icu_locale_core::locale;

    use super::{Arg, Translator};
    use crate::message::Message;

    const FILES: Message = Message::new("t.files", "{count} file | {count} files");
    const THREE: Message = Message::new("t.three", "none | one {count} | many {count}");
    const AT: Message = Message::new("t.at", "mail{'@'}{host} for {name}");

    fn english() -> Translator {
        Translator::new(locale!("en-US"))
    }

    #[test]
    fn count_picks_the_branch_and_groups_digits() {
        let tr = english();
        let files = |n: i64| tr.t(FILES, &[("count", n.into())]);
        assert_eq!(files(1), "1 file");
        assert_eq!(files(0), "0 files");
        assert_eq!(files(12_345), "12,345 files");
        let three = |n: i64| tr.t(THREE, &[("count", n.into())]);
        assert_eq!(three(0), "none");
        assert_eq!(three(1), "one 1");
        assert_eq!(three(2), "many 2");
        let german = Translator::new(locale!("de-DE"));
        assert_eq!(german.t(FILES, &[("count", 12_345.into())]), "12.345 files");
    }

    #[test]
    fn escape_defaults_and_pseudo() {
        let mut tr = english();
        tr.set_defaults([("name".to_owned(), Arg::from("Ada"))]);
        assert_eq!(tr.t(AT, &[("host", "x.io".into())]), "mail@x.io for Ada");
        assert_eq!(
            tr.t(AT, &[("host", "x.io".into()), ("name", "Bo".into())]),
            "mail@x.io for Bo"
        );
        let pseudo = english().pseudo(true);
        assert_eq!(pseudo.t(FILES, &[("count", 2.into())]), "⟦2 files⟧");
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "lacks parameter host")]
    fn a_missing_parameter_panics_in_debug() {
        english().t(AT, &[("name", "x".into())]);
    }
}
