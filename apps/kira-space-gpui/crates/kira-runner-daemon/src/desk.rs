//! The slot of the one desktop link that serves: the daemon opens its streams to it.

use std::io;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_runner_proto::mux::{Session, Stream};
use tokio::sync::watch;

#[derive(Default)]
struct Slot {
    last: u64,
    current: Option<(u64, Arc<Session>)>,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    /// The number of the serving link, 0 when none does. Sent under the slot's lock.
    serving: watch::Sender<u64>,
}

/// The latest link that said it serves. Clones share one slot.
#[derive(Clone, Default)]
pub struct Desk {
    shared: Arc<Shared>,
}

impl Desk {
    /// Makes `link` the serving one, in place of any other. Dropping the claim frees the slot,
    /// unless a later link took it meanwhile.
    #[must_use = "dropping the claim frees the slot"]
    pub fn serve(&self, link: Arc<Session>) -> Claim {
        let mut slot = lock(&self.shared.slot);
        slot.last += 1;
        let number = slot.last;
        slot.current = Some((number, link));
        self.shared.serving.send_replace(number);
        Claim {
            desk: self.clone(),
            number,
        }
    }

    /// A new stream to the desktop; `NotConnected` when none serves.
    pub fn open(&self) -> io::Result<Stream> {
        let link = lock(&self.shared.slot)
            .current
            .as_ref()
            .map(|(_, link)| Arc::clone(link));
        link.ok_or_else(|| io::Error::from(io::ErrorKind::NotConnected))?
            .open()
    }

    pub fn is_serving(&self) -> bool {
        *self.shared.serving.borrow() != 0
    }

    /// Changes each time another link serves, and when none does any more (0).
    pub fn changed(&self) -> watch::Receiver<u64> {
        self.shared.serving.subscribe()
    }
}

/// One link's hold of the slot.
pub struct Claim {
    desk: Desk,
    number: u64,
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut slot = lock(&self.desk.shared.slot);
        if slot
            .current
            .as_ref()
            .is_some_and(|(number, _)| *number == self.number)
        {
            slot.current = None;
            self.desk.shared.serving.send_replace(0);
        }
    }
}
