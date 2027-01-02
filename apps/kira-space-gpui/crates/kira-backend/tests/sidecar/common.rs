//! A real data program on a temporary home: what drives it.

use kira_base::sync::unpoisoned;
use std::sync::RwLockWriteGuard;

pub(crate) use kira_backend::testkit::{Home, MACHINE, TestResult, eventually, shared};

pub(crate) fn alone() -> RwLockWriteGuard<'static, ()> {
    unpoisoned(MACHINE.write())
}
