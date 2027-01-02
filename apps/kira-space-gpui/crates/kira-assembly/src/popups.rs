//! Popups, approvals, agent texts, git password prompts and desktop notes, one line per service.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use kira_service::{Clock, Service};
use kira_svc_agent_texts::LlmPromptsService;
use kira_svc_approvals::ApprovalsService;
use kira_svc_gitcred::{GitCredentialService, Relay};
use kira_svc_notify::{AgentNotifyService, NoSubjects, Notifier};
use kira_svc_prompts::{Notes, PromptsService, Router, Windows};
use kira_svc_settings::SettingsService;

/// Filled by [`start`](crate::start), for a program that runs git with the app's askpass.
pub type GitCredentials = Arc<OnceLock<Arc<GitCredentialService>>>;

pub(crate) struct Popups {
    /// The one that runs the note lane is first, and the texts are read before a later service
    /// starts.
    pub(crate) services: [Arc<dyn Service>; 5],
    pub(crate) texts: Arc<LlmPromptsService>,
    /// Who asks for a git password, for a service that runs git.
    pub(crate) credentials: Arc<GitCredentialService>,
    /// For the windows, which show its popups.
    pub(crate) router: Arc<Router>,
    /// For the windows, which hear the click on a desktop note.
    pub(crate) notifier: Arc<Notifier>,
}

pub(crate) fn popups(
    home: &Path,
    settings: &Arc<SettingsService>,
    clock: &Arc<dyn Clock>,
    git: &GitCredentials,
    windows: Arc<dyn Windows>,
) -> Popups {
    let notes = Notes::new(clock.clone());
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
            ApprovalsService::new(router.clone()),
            credentials.clone(),
            texts.clone(),
            AgentNotifyService::new(notifier.clone()),
        ],
        texts,
        credentials,
        router,
        notifier,
    }
}
