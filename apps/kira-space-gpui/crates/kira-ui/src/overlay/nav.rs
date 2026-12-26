//! Arrow-key movement over a list with disabled rows, shared by the menu, the palette and the
//! suggestion list.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Next,
    Prev,
    First,
    Last,
}

impl Step {
    /// The move a key asks of a strip that runs both ways: arrows on either axis, Home and End.
    pub fn of_key(key: &str) -> Option<Self> {
        match key {
            "down" | "right" => Some(Self::Next),
            "up" | "left" => Some(Self::Prev),
            "home" => Some(Self::First),
            "end" => Some(Self::Last),
            _ => None,
        }
    }
}

/// The enabled row `step` reaches from `from`, wrapping at the ends. `None` when no row is enabled.
pub fn step(enabled: &[bool], from: Option<usize>, step: Step) -> Option<usize> {
    let len = enabled.len();
    if len == 0 {
        return None;
    }
    let ok = |i: &usize| enabled[*i];
    match step {
        Step::First => (0..len).find(ok),
        Step::Last => (0..len).rev().find(ok),
        Step::Next => {
            let start = from.map_or(0, |i| i + 1);
            (0..len).map(|n| (start + n) % len).find(ok)
        }
        Step::Prev => {
            let start = from.map_or(len - 1, |i| i + len - 1);
            (0..len).map(|n| (start + len - n) % len).find(ok)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_disabled_and_wraps() {
        let rows = [false, true, false, true];
        assert_eq!(step(&rows, None, Step::Next), Some(1));
        assert_eq!(step(&rows, Some(1), Step::Next), Some(3));
        assert_eq!(step(&rows, Some(3), Step::Next), Some(1));
        assert_eq!(step(&rows, None, Step::Prev), Some(3));
        assert_eq!(step(&rows, Some(1), Step::Prev), Some(3));
        assert_eq!(step(&rows, Some(3), Step::Prev), Some(1));
        assert_eq!(step(&rows, None, Step::Last), Some(3));
        assert_eq!(step(&[false, false], Some(0), Step::Next), None);
        assert_eq!(step(&[], None, Step::Prev), None);
    }
}
