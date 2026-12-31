//! Panic isolation: a panic is one failed answer, worded as the Go backend words it.

use std::any::Any;
use std::fmt::Display;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};

use futures_util::FutureExt;

use crate::host::{codes, wire_error};
use crate::message::WireError;

/// Runs `work`; a panic becomes `E_INTERNAL` "`what`: panic: ...".
pub fn guard<T>(what: impl Display, work: impl FnOnce() -> T) -> Result<T, WireError> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|panic| panicked(what, panic.as_ref()))
}

/// [`guard`] around every poll of `work`.
pub async fn guard_future<F: Future>(what: impl Display, work: F) -> Result<F::Output, WireError> {
    AssertUnwindSafe(work)
        .catch_unwind()
        .await
        .map_err(|panic| panicked(what, panic.as_ref()))
}

fn panicked(what: impl Display, panic: &(dyn Any + Send)) -> WireError {
    let text = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message");
    wire_error(codes::INTERNAL, format!("{what}: panic: {text}"))
}
