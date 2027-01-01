//! Two independent reasons composed onto one hold: taken when the set of reasons becomes non-empty,
//! given back when it empties. A counter would need perfectly paired calls.

mod caffeinate;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::io;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_wire::bridge::KeepAwakeStatus;

pub use caffeinate::{Caffeinate, Spawn};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// The title bar button.
    Manual,
    /// Agents at work, under the setting for it.
    Agent,
}

/// Told why a hold ended without a release.
pub type Lost = Box<dyn FnOnce(String) + Send>;

/// One system's hold.
pub trait Driver: Send + 'static {
    /// Takes the hold. `lost` is called if it ends without [`Driver::release`].
    fn acquire(&mut self, lost: Lost) -> BoxFuture<'_, io::Result<()>>;
    /// Safe when nothing is held.
    fn release(&mut self);
    fn supported(&self) -> bool;
}

/// The hold of this system: `caffeinate` on macOS, none elsewhere.
pub fn platform_driver(spawn: Spawn) -> Box<dyn Driver> {
    if cfg!(target_os = "macos") {
        Box::new(Caffeinate::new(spawn))
    } else {
        Box::new(Unsupported)
    }
}

struct Unsupported;

impl Driver for Unsupported {
    fn acquire(&mut self, _: Lost) -> BoxFuture<'_, io::Result<()>> {
        Box::pin(async { Ok(()) })
    }

    fn release(&mut self) {}

    fn supported(&self) -> bool {
        false
    }
}

#[derive(Default)]
struct State {
    reasons: BTreeSet<Reason>,
    held: bool,
    error: Option<String>,
    /// Counts holds taken and given back, so that the end of an old one changes nothing.
    generation: u64,
    /// The generation whose hold ended by itself, which may be before `acquire` returns.
    lost: u64,
}

pub struct Controller {
    supported: bool,
    /// Held over a whole change, so two calls cannot reorder the take and the release.
    driver: tokio::sync::Mutex<Box<dyn Driver>>,
    state: Arc<Mutex<State>>,
}

impl Controller {
    pub fn new(driver: Box<dyn Driver>) -> Self {
        Self {
            supported: driver.supported(),
            driver: tokio::sync::Mutex::new(driver),
            state: Arc::default(),
        }
    }

    /// Adds or removes a reason, then brings the hold in line with the reasons: any call takes
    /// again a hold that ended by itself.
    pub async fn set(&self, reason: Reason, on: bool) {
        let mut driver = self.driver.lock().await;
        let (want, held) = {
            let mut state = lock(&self.state);
            if on {
                state.reasons.insert(reason);
            } else {
                state.reasons.remove(&reason);
            }
            (!state.reasons.is_empty(), state.held)
        };
        match (want, held) {
            (true, false) => self.acquire(driver.as_mut()).await,
            (false, true) => self.release(driver.as_mut()),
            _ => {}
        }
    }

    /// Takes the hold again after a wake, which it may not have survived. Nothing while idle.
    pub async fn rearm(&self) {
        let mut driver = self.driver.lock().await;
        if !self.held() {
            return;
        }
        self.release(driver.as_mut());
        self.acquire(driver.as_mut()).await;
    }

    /// Gives the hold back at the app's end.
    pub async fn close(&self) {
        let mut driver = self.driver.lock().await;
        if self.held() {
            self.release(driver.as_mut());
        }
    }

    pub fn held(&self) -> bool {
        lock(&self.state).held
    }

    /// The button's state; starts and stops nothing.
    pub fn status(&self) -> KeepAwakeStatus {
        let state = lock(&self.state);
        KeepAwakeStatus {
            manual: state.reasons.contains(&Reason::Manual),
            supported: self.supported,
            error: state.error.clone().unwrap_or_default(),
        }
    }

    async fn acquire(&self, driver: &mut dyn Driver) {
        let generation = {
            let mut state = lock(&self.state);
            state.generation += 1;
            state.generation
        };
        let shared = self.state.clone();
        let lost: Lost = Box::new(move |why| {
            let mut state = lock(&shared);
            if state.generation == generation {
                state.lost = generation;
                state.held = false;
                state.error = Some(why);
            }
        });
        let taken = driver.acquire(lost).await;
        let mut state = lock(&self.state);
        match taken {
            Err(error) => state.error = Some(error.to_string()),
            Ok(()) if state.lost != generation => {
                state.held = true;
                state.error = None;
            }
            Ok(()) => {}
        }
    }

    fn release(&self, driver: &mut dyn Driver) {
        driver.release();
        let mut state = lock(&self.state);
        state.generation += 1;
        state.held = false;
        state.error = None;
    }
}
