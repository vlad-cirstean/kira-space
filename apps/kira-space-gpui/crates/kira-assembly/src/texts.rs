//! The user's agent texts on their way to the data program: with its `Start`, then each change.
//! One task per program sends both, so neither passes the other and a new program starts with the
//! newest texts.

use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_service::Ctx;
use kira_svc_agent_texts::{LlmPromptsService, Versioned};
use kira_wire::door::Texts;
use kira_wire::door_in::DOOR_TEXTS_CHANGED;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

pub(crate) struct TextFeed {
    service: Arc<LlmPromptsService>,
    /// Ends the sends to the program that is current.
    current: Mutex<CancellationToken>,
}

impl TextFeed {
    pub(crate) fn new(service: Arc<LlmPromptsService>) -> Self {
        Self {
            service,
            current: Mutex::default(),
        }
    }

    /// The feed of a newer program. The one before ends.
    pub(crate) fn begin(&self) -> Feed {
        let stop = CancellationToken::new();
        std::mem::replace(&mut *lock(&self.current), stop.clone()).cancel();
        Feed {
            service: self.service.clone(),
            stop,
            texts: None,
            version: 0,
        }
    }

    pub(crate) fn end(&self) {
        lock(&self.current).cancel();
    }
}

pub(crate) struct Feed {
    service: Arc<LlmPromptsService>,
    stop: CancellationToken,
    /// Held from the program's `Start` on: a save waits only while one is.
    texts: Option<watch::Receiver<Versioned<Texts>>>,
    version: u64,
}

impl Feed {
    /// The texts of the program's `Start`.
    pub(crate) fn first(&mut self) -> Texts {
        let mut texts = self.service.texts();
        let first = texts.borrow_and_update().clone();
        self.texts = Some(texts);
        self.version = first.version;
        first.value
    }

    /// Runs once the program took its `Start`, until the program is replaced or `ctx` ends. A
    /// failed send is repeated by the next change, which carries every text.
    pub(crate) fn follow(self, ctx: &Ctx) {
        let Some(mut texts) = self.texts else { return };
        self.service.sent(self.version);
        let (service, stop, program) = (self.service, self.stop, ctx.clone());
        let send = async move {
            while texts.changed().await.is_ok() {
                let (version, value) = {
                    let now = texts.borrow_and_update();
                    (now.version, now.value.clone())
                };
                match program.door(DOOR_TEXTS_CHANGED, value).await {
                    Ok(_) => service.sent(version),
                    // Only the code: the text may quote what was sent.
                    Err(error) => tracing::warn!(
                        scope = "program",
                        code = error.code,
                        "the data program did not take the texts"
                    ),
                }
            }
        };
        let stopping = ctx.clone();
        ctx.spawn("data program texts", async move {
            tokio::select! {
                () = stop.cancelled() => {}
                () = stopping.cancelled() => {}
                () = send => {}
            }
            Ok(())
        });
    }
}
