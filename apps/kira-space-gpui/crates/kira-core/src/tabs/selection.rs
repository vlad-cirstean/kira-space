//! Which tabs of a strip are selected, by strip scope. Separate from the active tab: a toggle
//! adds or removes one, a range selects the strip-order span, a plain click clears.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Selected {
    ids: Vec<String>,
    /// Where the next range starts.
    anchor: Option<String>,
}

#[derive(Default)]
pub struct TabSelection {
    by_scope: BTreeMap<String, Selected>,
}

impl TabSelection {
    pub fn selected(&self, scope: &str) -> &[String] {
        self.by_scope.get(scope).map_or(&[], |s| s.ids.as_slice())
    }

    pub fn is_selected(&self, scope: &str, id: &str) -> bool {
        self.selected(scope).iter().any(|x| x == id)
    }

    /// The tab is in the set and the set holds two or more.
    pub fn is_multi(&self, scope: &str, id: &str) -> bool {
        self.selected(scope).len() >= 2 && self.is_selected(scope, id)
    }

    /// Toggles `id`. The first toggle on an empty set seeds it with the active tab too.
    pub fn toggle(&mut self, scope: &str, id: &str, active: Option<&str>) {
        let current = self.selected(scope);
        let ids = if current.is_empty() {
            match active {
                Some(active) if active != id => vec![active.to_owned(), id.to_owned()],
                _ => vec![id.to_owned()],
            }
        } else if current.iter().any(|x| x == id) {
            current.iter().filter(|x| *x != id).cloned().collect()
        } else {
            let mut ids = current.to_vec();
            ids.push(id.to_owned());
            ids
        };
        self.by_scope.insert(
            scope.to_owned(),
            Selected {
                ids,
                anchor: Some(id.to_owned()),
            },
        );
    }

    /// Replaces the set with the strip-order range from the anchor, else the active tab, to `id`.
    pub fn range(&mut self, scope: &str, ordered: &[String], id: &str, active: Option<&str>) {
        let anchor = self
            .by_scope
            .get(scope)
            .and_then(|s| s.anchor.clone())
            .or_else(|| active.map(str::to_owned))
            .unwrap_or_else(|| id.to_owned());
        let Some(to) = ordered.iter().position(|x| x == id) else {
            return;
        };
        let from = ordered.iter().position(|x| *x == anchor).unwrap_or(to);
        let (lo, hi) = (from.min(to), from.max(to));
        self.by_scope.insert(
            scope.to_owned(),
            Selected {
                ids: ordered[lo..=hi].to_vec(),
                anchor: Some(anchor),
            },
        );
    }

    /// Empties the set; `anchor` is where the next range starts.
    pub fn clear(&mut self, scope: &str, anchor: Option<&str>) {
        let has_anchor = self.by_scope.get(scope).is_some_and(|s| s.anchor.is_some());
        if self.selected(scope).is_empty() && anchor.is_none() && !has_anchor {
            return;
        }
        self.by_scope.insert(
            scope.to_owned(),
            Selected {
                ids: Vec::new(),
                anchor: anchor.map(str::to_owned),
            },
        );
    }

    /// Drops ids no longer in the strip.
    pub fn prune(&mut self, scope: &str, live: &[String]) {
        let Some(current) = self.by_scope.get_mut(scope) else {
            return;
        };
        let before = current.ids.len();
        current.ids.retain(|id| live.contains(id));
        if current.ids.len() != before && current.anchor.as_ref().is_some_and(|a| !live.contains(a))
        {
            current.anchor = None;
        }
    }
}
