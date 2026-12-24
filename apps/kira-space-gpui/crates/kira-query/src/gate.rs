//! Single-flight re-reads for the pushes that come in bursts: a push during a read waits for it,
//! then one more read follows. The web's refetch gate.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{App, Global};

use crate::client::Client;
use crate::key::Prefix;

/// The reads the web gates.
const GATED: &[&str] = &[
    "AdeTaskService.Board",
    "AdeTaskService.ChangeRequests",
    "AdeTaskService.History",
];

/// Whether one reader has a read running; `None` once it is gone.
type Busy = Rc<dyn Fn(&App) -> Option<bool>>;

#[derive(Default)]
struct Gates {
    readers: HashMap<&'static str, Vec<Busy>>,
    owed: HashSet<&'static str>,
}

#[derive(Default)]
struct Shared(RefCell<Gates>);

impl Global for Shared {}

/// The gated name of `method`.
pub(crate) fn gated(method: &str) -> Option<&'static str> {
    GATED.iter().copied().find(|name| *name == method)
}

fn busy(name: &'static str, cx: &App) -> bool {
    let Some(shared) = cx.try_global::<Shared>() else {
        return false;
    };
    let readers = shared.0.borrow().readers.get(name).cloned();
    readers.is_some_and(|readers| readers.iter().any(|busy| busy(cx) == Some(true)))
}

fn renew(name: &'static str, cx: &App) {
    if let Some(client) = cx.try_global::<Client>() {
        client.swr.invalidate(Prefix::named(name).segments());
    }
}

/// A push renews `name`: at once, or after the read that runs.
pub(crate) fn signal(name: &'static str, cx: &App) {
    if busy(name, cx)
        && let Some(shared) = cx.try_global::<Shared>()
    {
        shared.0.borrow_mut().owed.insert(name);
    } else {
        renew(name, cx);
    }
}

/// Pays the read owed to `name`, once none runs.
pub(crate) fn settle(name: &'static str, cx: &App) {
    let owed = cx
        .try_global::<Shared>()
        .is_some_and(|shared| shared.0.borrow().owed.contains(name));
    if !owed || busy(name, cx) {
        return;
    }
    if let Some(shared) = cx.try_global::<Shared>() {
        shared.0.borrow_mut().owed.remove(name);
    }
    renew(name, cx);
}

pub(crate) fn join(name: &'static str, busy: Busy, cx: &mut App) {
    let shared = cx.default_global::<Shared>();
    let mut gates = shared.0.borrow_mut();
    let readers = gates.readers.entry(name).or_default();
    readers.push(busy);
    let readers = readers.clone();
    drop(gates);
    // Readers that are gone leave the list here, so it never grows with reopened views.
    let live: Vec<Busy> = readers
        .into_iter()
        .filter(|busy| busy(cx).is_some())
        .collect();
    cx.default_global::<Shared>()
        .0
        .borrow_mut()
        .readers
        .insert(name, live);
}
