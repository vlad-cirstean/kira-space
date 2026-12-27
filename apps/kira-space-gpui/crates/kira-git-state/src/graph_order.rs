//! The graph's row plan and the branch groups the user expanded.

use std::collections::HashSet;

use crate::graph::{OTHER_GROUP_KEY, RowPlan, TipRef};
use crate::store::CommitStore;

#[derive(Clone)]
pub struct GraphOrder {
    plan: RowPlan,
    revision: u64,
    tips: Vec<TipRef>,
    applied: Vec<TipRef>,
    expanded: HashSet<String>,
    collapse: bool,
}

impl Default for GraphOrder {
    fn default() -> Self {
        Self {
            plan: RowPlan::identity(0, 0),
            revision: 0,
            tips: Vec::new(),
            applied: Vec::new(),
            expanded: HashSet::new(),
            collapse: false,
        }
    }
}

fn is_full_sha(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl GraphOrder {
    pub fn plan(&self) -> &RowPlan {
        &self.plan
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn tips(&self) -> &[TipRef] {
        &self.tips
    }

    pub fn set_tips(&mut self, tips: Vec<TipRef>) {
        self.tips = tips;
    }

    pub fn toggle_group(&mut self, key: &str) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key.to_owned());
        }
    }

    pub fn set_collapse(&mut self, on: bool) {
        self.collapse = on;
    }

    pub fn rebuild(&mut self, store: &CommitStore) {
        self.revision += 1;
        self.applied = self.effective_tips(store);
        self.plan = RowPlan::grouped(
            store,
            &self.applied,
            &self.expanded,
            self.collapse,
            self.revision,
        );
        let tips = &self.tips;
        self.expanded
            .retain(|key| key == OTHER_GROUP_KEY || tips.iter().any(|tip| &tip.key == key));
    }

    /// Takes the plan built from a copy of this order. The inputs stay: they may have changed
    /// since.
    pub(crate) fn adopt(&mut self, built: GraphOrder) {
        self.plan = built.plan;
        self.applied = built.applied;
        self.revision = built.revision;
        let tips = &self.tips;
        self.expanded
            .retain(|key| key == OTHER_GROUP_KEY || tips.iter().any(|tip| &tip.key == key));
    }

    /// A tip the loaded rows lack keeps the sha it last had, so its group does not move while the
    /// graph walks again.
    fn effective_tips(&self, store: &CommitStore) -> Vec<TipRef> {
        let holds = |sha: &str| is_full_sha(sha) && store.row_of_sha(sha).is_some();
        let head = self.applied.first();
        self.tips
            .iter()
            .enumerate()
            .map(|(index, tip)| {
                if holds(&tip.sha) {
                    return tip.clone();
                }
                let previous = head.filter(|h| index == 0 && holds(&h.sha)).or_else(|| {
                    self.applied
                        .iter()
                        .rfind(|a| a.key == tip.key)
                        .filter(|a| holds(&a.sha))
                });
                TipRef {
                    sha: previous.map_or_else(|| tip.sha.clone(), |p| p.sha.clone()),
                    ..tip.clone()
                }
            })
            .collect()
    }

    pub fn reset(&mut self) {
        self.revision += 1;
        *self = Self {
            revision: self.revision,
            plan: RowPlan::identity(0, self.revision),
            collapse: self.collapse,
            ..Self::default()
        };
    }
}

#[cfg(test)]
#[path = "graph_order_tests.rs"]
mod tests;
