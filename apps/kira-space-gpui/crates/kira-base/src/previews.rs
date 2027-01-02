//! The preview tokens an apply is checked against.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};

pub const TTL: SignedDuration = SignedDuration::from_mins(10);
pub const MAX: usize = 8;
const TOKEN_BYTES: usize = 16;

/// A token no one can guess.
pub fn token() -> Result<String, crate::random::Error> {
    crate::random::hex(TOKEN_BYTES)
}

/// Each token is taken once, within ten minutes; the oldest go first past eight.
pub struct Previews<T>(BTreeMap<String, (Timestamp, T)>);

impl<T> Default for Previews<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> Previews<T> {
    pub fn add(&mut self, token: String, now: Timestamp, value: T) {
        self.0.retain(|_, (expires, _)| now <= *expires);
        while self.0.len() >= MAX {
            let oldest = self
                .0
                .iter()
                .min_by_key(|(_, (expires, _))| *expires)
                .map(|(token, _)| token.clone());
            let Some(oldest) = oldest else { break };
            self.0.remove(&oldest);
        }
        let expires = now.saturating_add(TTL).unwrap_or(Timestamp::MAX);
        self.0.insert(token, (expires, value));
    }

    pub fn take(&mut self, token: &str, now: Timestamp) -> Option<T> {
        let (expires, value) = self.0.remove(token)?;
        (now <= expires).then_some(value)
    }

    /// Drops a preview that will not be applied.
    pub fn remove(&mut self, token: &str) {
        self.0.remove(token);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_taken_once_in_time_and_the_oldest_goes_past_the_cap() {
        let start = Timestamp::UNIX_EPOCH;
        let after = |seconds| {
            start
                .saturating_add(SignedDuration::from_secs(seconds))
                .unwrap()
        };
        let mut previews = Previews::default();
        previews.add("once".to_owned(), start, 1);
        assert_eq!(previews.take("once", after(600)), Some(1));
        assert_eq!(previews.take("once", after(600)), None);
        previews.add("late".to_owned(), start, 2);
        assert_eq!(previews.take("late", after(601)), None);
        previews.add("cancelled".to_owned(), start, 3);
        previews.remove("cancelled");
        assert_eq!(previews.take("cancelled", start), None);
        for at in 0..=MAX {
            previews.add(at.to_string(), after(at as i64), at);
        }
        assert_eq!(previews.take("0", after(9)), None);
        assert_eq!(previews.take("1", after(9)), Some(1));
    }
}
