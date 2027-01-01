//! The three sides of one unit and what is taken from them. A side is `None` when the unit is
//! absent there.

/// What a three-way decision does to a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Leaves the local unit.
    None,
    /// Writes the shared version, or removes the unit if shared lacks it.
    Take,
    /// Needs the user's choice; the default keeps local.
    Conflict,
}

/// `ours` is local, `base` the last applied shared version, `theirs` what a pull applies. Units
/// never synced have no base.
pub fn decide<T: PartialEq>(ours: Option<T>, base: Option<T>, theirs: Option<T>) -> Verdict {
    if theirs == base {
        Verdict::None
    } else if ours == base {
        Verdict::Take
    } else if ours == theirs {
        Verdict::None
    } else {
        Verdict::Conflict
    }
}

/// `theirs` after per-unit deactivation: a deactivated unit is absent.
pub fn effective<T>(theirs: Option<T>, deactivated: bool) -> Option<T> {
    theirs.filter(|_| !deactivated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_way_table() {
        use Verdict::{Conflict, None as Keep, Take};
        let (a, b, x, no) = (Some("a"), Some("b"), Some("x"), Option::<&str>::None);
        let cases = [
            ("untouched", a, a, a, false, Keep),
            ("shared changed", a, a, b, false, Take),
            ("shared added", no, no, b, false, Take),
            ("shared removed", a, a, no, false, Take),
            ("local changed only", x, a, a, false, Keep),
            ("both changed to same", b, a, b, false, Keep),
            ("both changed differently", x, a, b, false, Conflict),
            ("local changed, shared removed", x, a, no, false, Conflict),
            ("local removed, shared changed", no, a, b, false, Conflict),
            ("never synced, same text", a, no, a, false, Keep),
            ("never synced, differs", x, no, a, false, Conflict),
            ("never synced, local absent", no, no, a, false, Take),
            (
                "deactivated, applied earlier, untouched",
                a,
                a,
                a,
                true,
                Take,
            ),
            (
                "deactivated, applied earlier, edited",
                x,
                a,
                a,
                true,
                Conflict,
            ),
            ("deactivated, never applied", no, no, a, true, Keep),
            ("deactivated, never synced local file", x, no, a, true, Keep),
        ];
        for (name, ours, base, theirs, off, want) in cases {
            assert_eq!(decide(ours, base, effective(theirs, off)), want, "{name}");
        }
    }
}
