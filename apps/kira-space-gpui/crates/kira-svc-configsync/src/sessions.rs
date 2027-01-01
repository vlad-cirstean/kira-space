//! The preview tokens an apply is checked against.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};

pub const TTL: SignedDuration = SignedDuration::from_mins(10);
pub const MAX: usize = 8;
const TOKEN_BYTES: usize = 16;

/// A token no one can guess.
pub fn token() -> Result<String, kira_base::random::Error> {
    kira_base::random::hex(TOKEN_BYTES)
}

/// Each token is taken once, within ten minutes; the oldest go first past eight.
pub struct Sessions<T>(BTreeMap<String, (Timestamp, T)>);

impl<T> Default for Sessions<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> Sessions<T> {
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

    pub fn clear(&mut self) {
        self.0.clear();
    }
}
