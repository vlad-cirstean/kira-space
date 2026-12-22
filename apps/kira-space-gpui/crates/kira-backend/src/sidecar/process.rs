//! The child process: its exit, and the end of what it wrote to stderr.

use std::collections::VecDeque;
use std::io::{Read, Write as _};
use std::process::Child;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How much of stderr an error carries.
const TAIL_LIMIT: usize = 8 << 10;
const POLL: Duration = Duration::from_millis(10);

pub(super) trait Process: Send {
    /// The exit status once the process has ended.
    fn try_exit(&mut self) -> Option<String>;
    /// Kills and reaps it.
    fn kill(&mut self);
}

impl Process for Child {
    fn try_exit(&mut self) -> Option<String> {
        self.try_wait()
            .ok()
            .flatten()
            .map(|status| status.to_string())
    }

    fn kill(&mut self) {
        // Both fail only when the process is already gone.
        Child::kill(self).ok();
        self.wait().ok();
    }
}

/// Polls until the process ends or `limit` passes.
pub(super) fn wait_exit(process: &Mutex<Box<dyn Process>>, limit: Duration) -> Option<String> {
    let deadline = Instant::now() + limit;
    loop {
        let status = process
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .try_exit();
        if status.is_some() || Instant::now() >= deadline {
            return status;
        }
        std::thread::sleep(POLL);
    }
}

#[derive(Default)]
pub(super) struct Tail {
    state: Mutex<(VecDeque<u8>, bool)>,
    done: Condvar,
}

impl Tail {
    /// Copies the child's stderr to ours and keeps its end, until it closes.
    pub(super) fn collect(&self, mut from: impl Read) {
        let mut chunk = [0; 4096];
        loop {
            let read = match from.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            let bytes = &chunk[..read];
            // Losing our own stderr must not stop the drain, or the child blocks.
            std::io::stderr().write_all(bytes).ok();
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.0.extend(bytes);
            let over = state.0.len().saturating_sub(TAIL_LIMIT);
            state.0.drain(..over);
        }
        self.state.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
        self.done.notify_all();
    }

    /// The tail, after waiting up to `limit` for stderr to close. A grandchild can hold it open.
    pub(super) fn text(&self, limit: Duration) -> String {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut state, _) = self
            .done
            .wait_timeout_while(state, limit, |state| !state.1)
            .unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(state.0.make_contiguous()).into_owned()
    }
}
