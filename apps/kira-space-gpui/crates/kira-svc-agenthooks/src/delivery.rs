//! One event, local or relayed: decoded, answered and put on its terminal's lane.

use std::sync::Arc;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, ready};
use kira_backend::guard_future;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::headless::RateLimits;
use kira_svc_agents::hooks::is_answerable;
use kira_svc_agents::lanes::{Lanes, lanes};
use kira_svc_agents::provider::HookEvent;
use kira_svc_agents::registry::Registry;
use kira_wire::harness::EventKind;
use tokio::sync::RwLock;

/// What the app says back to an answerable event. Each answers nothing by default.
pub trait Answerer: Send + Sync {
    /// Text that blocks a main-session turn end, so the agent goes on with it.
    fn stop<'a>(&'a self, _event: &'a HookEvent) -> BoxFuture<'a, Option<String>> {
        ready(None).boxed()
    }

    /// Text that joins the context of a new, cleared or compacted session.
    fn session_start<'a>(&'a self, _event: &'a HookEvent) -> BoxFuture<'a, Option<String>> {
        ready(None).boxed()
    }

    /// Whether the one read in [`HookEvent::read_path`] is allowed.
    fn read_allowed<'a>(&'a self, _event: &'a HookEvent) -> BoxFuture<'a, bool> {
        ready(false).boxed()
    }
}

/// The handler of the delivered events: one at a time per terminal, in arrival order.
pub trait Events: Send + Sync {
    fn event(&self, event: HookEvent) -> BoxFuture<'_, ()>;
}

/// Gets the account's rate limits; they never wait on a lane.
pub trait Usage: Send + Sync {
    fn usage(&self, terminal_id: &str, limits: RateLimits);
}

/// Why an event was not taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// No provider of that id decodes hooks.
    UnknownProvider,
    /// The body does not decode. The text holds nothing of the body.
    Decode(AgentError),
    /// The hub is closing: the event is not handled.
    Stopped,
}

pub struct Delivery {
    providers: Arc<Registry>,
    answerer: Arc<dyn Answerer>,
    usage: Arc<dyn Usage>,
    lanes: Lanes<HookEvent>,
    /// Held for reading while an event is queued, so none is queued after the lanes closed.
    closed: RwLock<bool>,
}

impl Delivery {
    /// The delivery and the future that runs its handlers.
    pub(crate) fn new(
        providers: Arc<Registry>,
        answerer: Arc<dyn Answerer>,
        events: Arc<dyn Events>,
        usage: Arc<dyn Usage>,
    ) -> (Self, impl Future<Output = ()> + Send) {
        let (lanes, driver) = lanes(move |event| {
            let events = Arc::clone(&events);
            async move { events.event(event).await }
        });
        let delivery = Self {
            providers,
            answerer,
            usage,
            lanes,
            closed: RwLock::new(false),
        };
        (delivery, driver)
    }

    /// Takes the body `terminal` posted and gives the reply for the agent, `None` for none. An
    /// event that gets a reply is queued before the reply is given; a blocked turn end is no turn
    /// end and a read request is never queued.
    pub async fn take(
        &self,
        terminal: &str,
        provider: &str,
        body: &[u8],
    ) -> Result<Option<Vec<u8>>, Refused> {
        if *self.closed.read().await {
            return Err(Refused::Stopped);
        }
        let found = self
            .providers
            .get(provider)
            .ok_or(Refused::UnknownProvider)?;
        let codec = found.hook_codec().ok_or(Refused::UnknownProvider)?;
        let Some(event) = codec.decode_hook(terminal, body).map_err(Refused::Decode)? else {
            return Ok(None);
        };
        if event.data.event == EventKind::KIRA_USAGE {
            if let Some(limits) = event.usage {
                self.usage.usage(terminal, limits);
            }
            return Ok(None);
        }
        let reply = self
            .answer(terminal, &event)
            .await
            .map(|text| codec.encode_answer(&event, &text));
        let kind = &event.data.event;
        if *kind == EventKind::PERMISSION_REQUEST || (reply.is_some() && *kind == EventKind::STOP) {
            return Ok(reply);
        }
        let closed = self.closed.read().await;
        if *closed {
            return Err(Refused::Stopped);
        }
        self.lanes.enqueue(terminal, event).await;
        Ok(reply)
    }

    async fn answer(&self, terminal: &str, event: &HookEvent) -> Option<String> {
        if !is_answerable(event) {
            return None;
        }
        let asked = guard_future("agent hook answer", async {
            let kind = &event.data.event;
            if *kind == EventKind::STOP {
                self.answerer.stop(event).await
            } else if *kind == EventKind::SESSION_START {
                self.answerer.session_start(event).await
            } else {
                // The reply to a read request carries no text.
                return self.answerer.read_allowed(event).await.then(String::new);
            }
            .filter(|text| !text.is_empty())
        });
        asked.await.unwrap_or_else(|error| {
            tracing::error!(scope = "ade", terminal, err = %error.message, "agent hooks: answer panic");
            None
        })
    }

    /// Returns once every event queued before the call is handled.
    pub(crate) async fn flush(&self) {
        self.lanes.barrier().await;
    }

    /// Refuses what comes now and returns once the queued events are handled.
    pub(crate) async fn close(&self) {
        *self.closed.write().await = true;
        self.lanes.close().await;
    }
}
