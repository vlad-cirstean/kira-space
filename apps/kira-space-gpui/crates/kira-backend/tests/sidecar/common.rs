//! A real sidecar on a temporary home: what drives it.

use kira_base::sync::unpoisoned;
use std::sync::{Mutex, RwLockWriteGuard};

pub(crate) use kira_backend::testkit::{Home, MACHINE, TestResult, eventually, repo_root, shared};

pub(crate) fn alone() -> RwLockWriteGuard<'static, ()> {
    unpoisoned(MACHINE.write())
}

/// What a `Mutex` in a test holds, whether or not another test thread panicked.
pub(crate) fn locked<T: Clone>(value: &Mutex<T>) -> T {
    unpoisoned(value.lock()).clone()
}
