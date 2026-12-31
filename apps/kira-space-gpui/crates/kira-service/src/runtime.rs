//! The one `tokio` runtime and every way a task starts on it.

use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinHandle;
use tokio_util::task::TaskTracker;

/// Go stacks grew on demand, and a stack overflow is no panic: it closes the app. Reserved, not
/// used.
const STACK: usize = 8 << 20;

pub(crate) fn build() -> io::Result<Runtime> {
    let workers = std::thread::available_parallelism()
        .map_or(2, std::num::NonZero::get)
        .clamp(2, 4);
    Builder::new_multi_thread()
        .worker_threads(workers)
        .thread_name("backend")
        .thread_stack_size(STACK)
        .enable_all()
        .build()
}

/// Starts work. Calls and tasks are tracked apart, so a stop can wait for each.
pub(crate) struct Spawner {
    handle: Handle,
    pub(crate) calls: TaskTracker,
    pub(crate) tasks: TaskTracker,
}

impl Spawner {
    pub(crate) fn new(handle: Handle) -> Self {
        Self {
            handle,
            calls: TaskTracker::new(),
            tasks: TaskTracker::new(),
        }
    }

    pub(crate) fn call(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.calls.spawn_on(work, &self.handle);
    }

    pub(crate) fn task(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.tasks.spawn_on(work, &self.handle);
    }

    pub(crate) fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> JoinHandle<T> {
        self.tasks.spawn_blocking_on(work, &self.handle)
    }

    /// Work of the base itself, which a stop does not wait for unless it asks the handle.
    pub(crate) fn detached<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> JoinHandle<T> {
        self.handle.spawn(work)
    }
}

#[derive(Default)]
struct Entries {
    next: u64,
    names: BTreeMap<u64, String>,
}

/// The names of the calls and tasks that run now, for a program asked what keeps it busy.
/// Never arguments. Clones share one list.
#[derive(Clone, Default)]
pub struct Running(Arc<Mutex<Entries>>);

impl Running {
    fn lock(&self) -> MutexGuard<'_, Entries> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn names(&self) -> Vec<String> {
        self.lock().names.values().cloned().collect()
    }

    /// Lists `name` until the entry drops.
    pub(crate) fn enter(&self, name: impl Into<String>) -> Entry {
        let mut entries = self.lock();
        entries.next += 1;
        let id = entries.next;
        entries.names.insert(id, name.into());
        Entry {
            list: self.clone(),
            id,
        }
    }
}

pub(crate) struct Entry {
    list: Running,
    id: u64,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.list.lock().names.remove(&self.id);
    }
}
