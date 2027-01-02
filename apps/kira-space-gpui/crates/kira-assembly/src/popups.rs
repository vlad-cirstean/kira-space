//! Popups, approvals, agent texts, git password prompts and desktop notes, one line per service.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use kira_service::{BoxFuture, Clock, Service};
use kira_svc_agent_texts::LlmPromptsService;
use kira_svc_approvals::ApprovalsService;
use kira_svc_gitcred::{GitCredentialService, Relay};
use kira_svc_notify::{AgentNotifyService, NoSubjects, Notifier};
use kira_svc_prompts::{Notes, PromptsService, Router, Windows};
use kira_svc_settings::SettingsService;

/// Until there is a window service: every popup waits in the queue with no target.
struct NoWindows;

impl Windows for NoWindows {
    fn registered(&self, _: &str) -> bool {
        false
    }

    fn main(&self) -> Option<String> {
        None
    }

    fn focused(&self, _: &str) -> bool {
        false
    }

    fn focus(&self, _: &str) {}

    fn reopen(&self) -> BoxFuture<'static, Option<String>> {
        Box::pin(std::future::ready(None))
    }
}

/// Filled by [`start`](crate::start), for a program that runs git with the app's askpass.
pub type GitCredentials = Arc<OnceLock<Arc<GitCredentialService>>>;

pub(crate) struct Popups {
    /// The one that runs the note lane is first, and the texts are read before a later service
    /// starts.
    pub(crate) services: [Arc<dyn Service>; 5],
    pub(crate) texts: Arc<LlmPromptsService>,
}

pub(crate) fn popups(
    home: &Path,
    settings: &Arc<SettingsService>,
    clock: &Arc<dyn Clock>,
    git: &GitCredentials,
) -> Popups {
    let windows: Arc<dyn Windows> = Arc::new(NoWindows);
    let notes = Notes::new();
    let router = Router::new(
        windows.clone(),
        notes.clone(),
        settings.clone(),
        clock.clone(),
    );
    let notifier = Notifier::new(
        windows,
        Arc::new(NoSubjects),
        notes,
        router.clone(),
        settings.clone(),
        clock.clone(),
    );
    let texts = LlmPromptsService::new(home);
    let credentials = GitCredentialService::new(Relay::new(router.clone()));
    // One backend per slot.
    git.set(credentials.clone()).ok();
    Popups {
        services: [
            PromptsService::new(router.clone()),
            ApprovalsService::new(router),
            credentials,
            texts.clone(),
            AgentNotifyService::new(notifier),
        ],
        texts,
    }
}
