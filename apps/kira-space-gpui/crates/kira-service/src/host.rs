//! The service's side of the host calls: each on a thread of its own, so an open file dialog never
//! takes one of the runtime's blocking threads.

use std::sync::Arc;

use kira_backend::{HostCalls, HostCancel, HostResult, guard};
use tokio::sync::{oneshot, watch};
use tokio_util::sync::CancellationToken;

use crate::error::{ServiceError, codes};

pub(crate) type HostSlot = watch::Sender<Option<Arc<dyn HostCalls>>>;

struct CancelOnDrop(HostCancel);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

pub struct Host<'a> {
    pub(crate) slot: &'a HostSlot,
    pub(crate) cancelled: &'a CancellationToken,
    /// The app is closing: a call might need the thread that waits for the backend to end.
    pub(crate) closing: &'a CancellationToken,
}

impl Host<'_> {
    /// Makes one host call, such as `call("dialog.openFile", |host| host.dialog_open_file(args))`.
    /// Waits for the app to serve them; a cancel or a closing app ends the wait. A server that can
    /// take a call back is told to; else the abandoned thread's answer is dropped.
    pub async fn call<R: Send + 'static>(
        &self,
        what: &'static str,
        call: impl FnOnce(&dyn HostCalls) -> HostResult<R> + Send + 'static,
    ) -> Result<R, ServiceError> {
        let cancelled = || ServiceError::new(codes::CANCELLED, format!("{what}: cancelled"));
        let closing =
            || ServiceError::new(codes::UNAVAILABLE, format!("{what}: the app is closing"));
        let answer = async {
            let mut slot = self.slot.subscribe();
            let served = slot.wait_for(Option::is_some).await;
            let Some(calls) = served.ok().and_then(|served| served.clone()) else {
                return Err(closing());
            };
            // Dropped with this wait, however it ends.
            let cancel = CancelOnDrop(HostCancel::default());
            let calls = calls.cancellable(&cancel.0).unwrap_or(calls);
            let (answered, answer) = oneshot::channel();
            std::thread::Builder::new()
                .name("host-call".into())
                .spawn(move || {
                    let result = guard(what, || call(calls.as_ref())).and_then(|result| result);
                    // It fails only when the caller gave up.
                    answered.send(result).ok();
                })?;
            answer
                .await
                .map_err(|_| closing())?
                .map_err(ServiceError::from_wire)
        };
        tokio::select! {
            biased;
            () = self.closing.cancelled() => Err(closing()),
            () = self.cancelled.cancelled() => Err(cancelled()),
            result = answer => result,
        }
    }
}
