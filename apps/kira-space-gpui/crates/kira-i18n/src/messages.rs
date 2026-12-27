//! Messages of `packages/theme/src/i18n/en.json`, the file the web app reads. A missing key is a
//! compile error: call sites name a generated constant.

use icu_locale_core::locale;

use crate::Translator;

/// One constant per message, in a module per top-level key: `common::ERROR_CONTRACT_BODY`.
pub mod catalog {
    include!(concat!(env!("OUT_DIR"), "/messages.rs"));
}

fn english() -> Translator {
    Translator::new(locale!("en-US"))
}

/// The text of a contract violation, a Kira bug; `detail` is the backend's message.
pub fn contract_error(detail: &str) -> String {
    english().t(
        catalog::common::ERROR_CONTRACT_BODY,
        &[("detail", detail.into())],
    )
}

/// The heading of the view that replaces a window that could not start.
pub fn boot_failure_title(product: &str) -> String {
    english().t(
        catalog::workbench::BOOT_FAILURE_TITLE,
        &[("product", product.into())],
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::catalog::ALL;
    use crate::message::Part;
    use crate::message::parse;

    fn known(name: &str) -> bool {
        let mut chars = name.chars();
        chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_alphanumeric())
    }

    fn leaves(node: &serde_json::Value) -> usize {
        node.as_object()
            .map_or(1, |map| map.values().map(leaves).sum())
    }

    #[test]
    fn every_message_parses_and_names_known_parameters() {
        let catalog = include_str!("../../../../../packages/theme/src/i18n/en.json");
        let catalog = serde_json::from_str(catalog).unwrap();
        assert_eq!(ALL.len(), leaves(&catalog));
        let mut keys = BTreeSet::new();
        for message in ALL {
            assert!(keys.insert(message.key()), "{} twice", message.key());
            let branches =
                parse(message.text()).unwrap_or_else(|error| panic!("{}: {error}", message.key()));
            assert!((1..=3).contains(&branches.len()), "{}", message.key());
            for branch in &branches {
                for part in branch {
                    if let Part::Param(name) = part {
                        assert!(known(name), "{}: parameter {name}", message.key());
                    }
                }
            }
            if branches.len() > 1 {
                assert!(
                    branches
                        .iter()
                        .flatten()
                        .any(|p| *p == Part::Param("count".into())),
                    "{} is plural without count",
                    message.key()
                );
            }
        }
    }
}
