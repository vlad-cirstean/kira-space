//! A real sidecar on a temporary home: what drives it.

use std::sync::{Mutex, PoisonError, RwLockWriteGuard};

pub(crate) use kira_backend::testkit::{Home, MACHINE, TestResult, eventually, repo_root, shared};

pub(crate) fn alone() -> RwLockWriteGuard<'static, ()> {
    MACHINE.write().unwrap_or_else(PoisonError::into_inner)
}

/// What a `Mutex` in a test holds, whether or not another test thread panicked.
pub(crate) fn locked<T: Clone>(value: &Mutex<T>) -> T {
    value.lock().unwrap_or_else(PoisonError::into_inner).clone()
}
