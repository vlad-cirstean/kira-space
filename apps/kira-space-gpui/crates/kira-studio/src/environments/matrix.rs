//! The variable table: one row per name, one column per owner file. Derived, never stored.

use std::collections::{HashMap, HashSet};

use kira_core::behaviour::query::Needle;
use kira_wire::model::{Variable, VariableScope};

/// One column: a collection's default file or an environment file.
#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub scope: VariableScope,
    pub id: String,
    pub name: String,
    pub file: String,
    pub color: String,
    pub is_active: bool,
    /// The file has a problem: its cells are read-only until it is fixed.
    pub broken: bool,
}

impl Owner {
    pub fn is_environment(&self) -> bool {
        self.scope == VariableScope::ENVIRONMENT
    }
}

/// A row's lock: every holder a secret, none, or a mix (a hand-edited file).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    None,
    All,
    Mixed,
}

impl Lock {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::All => "all",
            Self::Mixed => "mixed",
        }
    }
}

#[derive(Debug, Default)]
pub struct Matrix {
    /// The default column first, when there is a collection.
    owners: Vec<Owner>,
    rows: HashMap<String, HashMap<String, Variable>>,
    names: Vec<String>,
    /// `(environment id, name)` pairs a terminal agent can see.
    shared: HashSet<(String, String)>,
}

impl Matrix {
    /// `variables` holds each owner's rows. The first row of a name wins inside one file, as a
    /// send resolves a duplicate.
    pub fn new<'a>(
        owners: Vec<Owner>,
        variables: impl Fn(&str) -> &'a [Variable],
        shared: HashSet<(String, String)>,
    ) -> Self {
        let mut rows = HashMap::new();
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        for owner in &owners {
            let mut by_name: HashMap<String, Variable> = HashMap::new();
            for v in variables(&owner.id) {
                if seen.insert(v.name.clone()) {
                    names.push(v.name.clone());
                }
                by_name.entry(v.name.clone()).or_insert_with(|| v.clone());
            }
            rows.insert(owner.id.clone(), by_name);
        }
        Self {
            owners,
            rows,
            names,
            shared,
        }
    }

    pub fn owners(&self) -> &[Owner] {
        &self.owners
    }

    pub fn owner(&self, id: &str) -> Option<&Owner> {
        self.owners.iter().find(|o| o.id == id)
    }

    pub fn default_owner(&self) -> Option<&Owner> {
        self.owners.first().filter(|o| !o.is_environment())
    }

    pub fn environments(&self) -> impl Iterator<Item = &Owner> {
        self.owners.iter().filter(|o| o.is_environment())
    }

    /// Narrow mode's one column: the picked owner, else the active environment, else the first.
    pub fn shown(&self, picked: Option<&str>) -> Option<&Owner> {
        picked
            .and_then(|id| self.owner(id))
            .or_else(|| self.environments().find(|o| o.is_active))
            .or_else(|| self.owners.first())
    }

    pub fn variable(&self, owner_id: &str, name: &str) -> Option<&Variable> {
        self.rows.get(owner_id)?.get(name)
    }

    pub fn has_names(&self) -> bool {
        !self.names.is_empty()
    }

    pub fn name_count(&self) -> usize {
        self.names.len()
    }

    /// The names the filter keeps, in first-seen order.
    pub fn filtered(&self, filter: &str) -> Vec<&str> {
        let needle = Needle::new(filter);
        self.names
            .iter()
            .map(String::as_str)
            .filter(|n| needle.matches(n))
            .collect()
    }

    /// The owners whose file holds this name.
    pub fn holders<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Owner> {
        self.owners
            .iter()
            .filter(move |o| self.variable(&o.id, name).is_some())
    }

    pub fn lock(&self, name: &str) -> Lock {
        let (mut secret, mut plain) = (false, false);
        for owner in &self.owners {
            if let Some(v) = self.variable(&owner.id, name) {
                if v.is_secret {
                    secret = true;
                } else {
                    plain = true;
                }
            }
        }
        match (secret, plain) {
            (true, true) => Lock::Mixed,
            (true, false) => Lock::All,
            _ => Lock::None,
        }
    }

    pub fn description(&self, name: &str) -> &str {
        self.environments()
            .chain(self.default_owner())
            .filter_map(|o| self.variable(&o.id, name))
            .map(|v| v.description.as_str())
            .find(|d| !d.is_empty())
            .unwrap_or_default()
    }

    pub fn is_shared(&self, environment_id: &str, name: &str) -> bool {
        self.shared
            .contains(&(environment_id.to_owned(), name.to_owned()))
    }

    /// Every environment overrides this default.
    pub fn overridden_everywhere(&self, name: &str) -> bool {
        self.default_owner()
            .is_some_and(|d| self.variable(&d.id, name).is_some())
            && self.environments().next().is_some()
            && self
                .environments()
                .all(|o| self.variable(&o.id, name).is_some())
    }

    /// Cells nobody can resolve: an environment with no value and no default, or a secret with no
    /// saved value.
    pub fn missing(&self) -> usize {
        let mut count = 0;
        for name in &self.names {
            let lock = self.lock(name);
            let base = self
                .default_owner()
                .and_then(|d| self.variable(&d.id, name));
            for owner in self.environments() {
                match self.variable(&owner.id, name) {
                    Some(v) => count += usize::from(v.is_secret && !v.secret_set),
                    None => count += usize::from(lock == Lock::All || base.is_none()),
                }
            }
        }
        count
    }
}

#[cfg(test)]
mod tests;

/// Milliseconds since the epoch of a history entry's timestamp; `0` when unreadable.
pub fn history_at(recorded_at: &str) -> i64 {
    recorded_at
        .parse::<jiff::Timestamp>()
        .map_or(0, jiff::Timestamp::as_millisecond)
}
