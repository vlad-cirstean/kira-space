//! Prompts waiting for a window's answer, oldest first, sent to the windows as whole lists.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::PROMPT_GIT_CREDENTIAL_TITLE;
use kira_messages::text::backend::PromptGitCredentialNamedTitle;
use kira_service::Emitter;
use kira_svc_prompts::{Opened, Pending, Router};
use kira_wire::bridge::GitCredentialPrompt;
use kira_wire::channels::GIT_CREDENTIAL;
use kira_wire::prompts::Kind;
use tokio::sync::oneshot;

use crate::prompt::{Answer, Prompter, Request};

struct Waiting {
    prompt: GitCredentialPrompt,
    answer: oneshot::Sender<Option<Answer>>,
}

pub struct Relay {
    router: Arc<Router>,
    events: OnceLock<Emitter>,
    pending: Mutex<Pending<Waiting>>,
}

/// Takes a prompt off when its wait ends without an answer.
struct Withdraw<'a> {
    relay: &'a Relay,
    id: String,
}

impl Drop for Withdraw<'_> {
    fn drop(&mut self) {
        self.relay.take(&self.id);
    }
}

impl Relay {
    /// Lock order is the relay, then the router.
    pub fn new(router: Arc<Router>) -> Arc<Self> {
        Arc::new(Self {
            router,
            events: OnceLock::new(),
            pending: Mutex::default(),
        })
    }

    pub(crate) fn start(&self, events: Emitter) {
        // A second start keeps the first queue.
        self.events.set(events).ok();
    }

    /// The prompter of one operation: `origin` is the window it came from, empty for a background
    /// one, `source` the asking client's label and `repo_label` the repository's folder name.
    pub fn prompter(
        self: &Arc<Self>,
        origin: impl Into<String>,
        source: impl Into<String>,
        repo_label: impl Into<String>,
    ) -> Arc<dyn Prompter> {
        Arc::new(Asking {
            relay: self.clone(),
            origin: origin.into(),
            source: source.into(),
            repo_label: repo_label.into(),
        })
    }

    /// Queues `request` and waits. `None` for every unanswered outcome; dropping the future
    /// withdraws the prompt.
    pub async fn ask(&self, origin: &str, source: &str, request: Request) -> Option<Answer> {
        let id = kira_base::ids::new_id();
        // Never the prompt's text: a note shows on a locked screen.
        let title = if request.repo_label.is_empty() {
            PROMPT_GIT_CREDENTIAL_TITLE.text().to_owned()
        } else {
            PromptGitCredentialNamedTitle {
                repository: &request.repo_label,
            }
            .to_string()
        };
        let (answer, answered) = oneshot::channel();
        let prompt = GitCredentialPrompt {
            request_id: id.clone(),
            source: source.to_owned(),
            repo_label: request.repo_label,
            prompt: request.prompt,
            masked: request.masked,
        };
        let _withdraw = {
            let mut pending = self.pending();
            pending.add(id.clone(), Waiting { prompt, answer });
            self.router.open(Opened {
                kind: Kind::GIT_CREDENTIAL,
                reference: id.clone(),
                origin: origin.to_owned(),
                title,
                created_at: None,
            });
            self.publish(&pending);
            Withdraw { relay: self, id }
        };
        answered.await.ok()?.filter(|answer| !answer.is_empty())
    }

    pub fn list(&self) -> Vec<GitCredentialPrompt> {
        snapshot(&self.pending())
    }

    /// Answers `id`, `None` dismisses. False when it no longer waits.
    pub fn provide(&self, id: &str, secret: Option<Answer>) -> bool {
        match self.take(id) {
            Some(waiting) => {
                // The asker may be gone by now.
                waiting.answer.send(secret).ok();
                true
            }
            None => false,
        }
    }

    fn take(&self, id: &str) -> Option<Waiting> {
        let mut pending = self.pending();
        let waiting = pending.remove(id)?;
        self.router.close(&Kind::GIT_CREDENTIAL, id);
        self.publish(&pending);
        Some(waiting)
    }

    fn pending(&self) -> MutexGuard<'_, Pending<Waiting>> {
        lock(&self.pending)
    }

    /// Called under the queue's lock, which keeps lists in the order of the changes.
    fn publish(&self, pending: &Pending<Waiting>) {
        if let Some(events) = self.events.get() {
            events.emit(GIT_CREDENTIAL, snapshot(pending));
        }
    }
}

fn snapshot(pending: &Pending<Waiting>) -> Vec<GitCredentialPrompt> {
    pending
        .values()
        .map(|waiting| waiting.prompt.clone())
        .collect()
}

struct Asking {
    relay: Arc<Relay>,
    origin: String,
    source: String,
    repo_label: String,
}

impl Prompter for Asking {
    fn ask(&self, mut request: Request) -> BoxFuture<'_, Option<Answer>> {
        request.repo_label.clone_from(&self.repo_label);
        Box::pin(self.relay.ask(&self.origin, &self.source, request))
    }
}
