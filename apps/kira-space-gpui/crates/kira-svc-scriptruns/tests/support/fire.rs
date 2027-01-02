use std::sync::{Mutex, PoisonError};

use futures_util::future::{self, BoxFuture};
use jiff::ZonedDateTime;
use kira_svc_scriptruns::seams::{Fire, Missed};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fired {
    Fire(String, ZonedDateTime),
    Miss(String, ZonedDateTime, Missed),
    Retire(String, String),
}

/// Keeps what the scheduler asked, in order.
#[derive(Default)]
pub(crate) struct RecordFire(pub(crate) Mutex<Vec<Fired>>);

impl RecordFire {
    fn keep(&self, fired: Fired) -> BoxFuture<'_, ()> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push(fired);
        Box::pin(future::ready(()))
    }
}

impl Fire for RecordFire {
    fn fire<'a>(&'a self, script_id: &'a str, due: ZonedDateTime) -> BoxFuture<'a, ()> {
        self.keep(Fired::Fire(script_id.to_owned(), due))
    }

    fn miss<'a>(
        &'a self,
        script_id: &'a str,
        due: ZonedDateTime,
        why: Missed,
    ) -> BoxFuture<'a, ()> {
        self.keep(Fired::Miss(script_id.to_owned(), due, why))
    }

    fn retire<'a>(&'a self, script_id: &'a str, reason: &'a str) -> BoxFuture<'a, ()> {
        self.keep(Fired::Retire(script_id.to_owned(), reason.to_owned()))
    }
}
