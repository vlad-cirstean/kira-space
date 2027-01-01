//! Tabs moved to a window, until it pulls them.

use kira_base::sync::unpoisoned;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use kira_wire::bridge::TabInbound;

#[derive(Default)]
pub(crate) struct Inbox(Mutex<HashMap<String, Vec<TabInbound>>>);

impl Inbox {
    fn entries(&self) -> MutexGuard<'_, HashMap<String, Vec<TabInbound>>> {
        unpoisoned(self.0.lock())
    }

    pub(crate) fn push(&self, window: &str, tab: TabInbound) {
        self.entries()
            .entry(window.to_owned())
            .or_default()
            .push(tab);
    }

    pub(crate) fn take_all(&self, window: &str) -> Vec<TabInbound> {
        self.entries().remove(window).unwrap_or_default()
    }
}
