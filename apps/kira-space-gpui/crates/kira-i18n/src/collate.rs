//! Name order as the web sorts it: digit runs by value, case and accents ignored.

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};

use crate::format::system_locale;

/// The order of `Intl.Collator(undefined, {numeric: true, sensitivity: 'base'})`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    static COLLATOR: OnceLock<Option<CollatorBorrowed<'static>>> = OnceLock::new();
    let collator = COLLATOR.get_or_init(|| {
        let mut preferences = CollatorPreferences::from(&system_locale());
        preferences.numeric_ordering = Some(CollationNumericOrdering::True);
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Primary);
        Collator::try_new(preferences, options).ok()
    });
    // Compiled data always loads; byte order keeps a sort total if it ever does not.
    collator
        .as_ref()
        .map_or_else(|| a.cmp(b), |c| c.compare(a, b))
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::natural_cmp;

    #[test]
    fn digits_by_value_case_and_accents_ignored() {
        assert_eq!(natural_cmp("wt-2", "wt-10"), Ordering::Less);
        assert_eq!(natural_cmp("Alpha", "alpha"), Ordering::Equal);
        assert_eq!(natural_cmp("resume", "r\u{e9}sum\u{e9}"), Ordering::Equal);
        assert_eq!(natural_cmp("b", "A"), Ordering::Greater);
    }
}
