//! The shown repository's git settings.

use gpui::{Context, Entity, Subscription, Task};
use kira_backend::CallError;
use kira_core::log;
use kira_query::{client, hub};
use kira_wire::bridge::GIT_HOST_SERVICE_PROVIDERS;
use kira_wire::channels;
use kira_wire::githost;
use kira_wire::gitrpc::{self, RepoSettingsSnapshot};

use crate::client::GitWindow;
use crate::scope::request;

/// What a repository without saved settings has.
pub fn default_repo_settings() -> RepoSettingsSnapshot {
    RepoSettingsSnapshot {
        kira_space_graph_page_size: 5000,
        kira_space_graph_scope: "all".into(),
        kira_space_stash_show_in_graph: true,
        kira_space_stash_include_untracked: false,
        kira_space_review_base_candidates: vec!["main".into(), "master".into()],
        kira_space_pull_strategy: "auto".into(),
        kira_space_git_host_provider: "auto".into(),
        kira_space_worktree_prepare_script: String::new(),
        kira_space_worktree_base_path: String::new(),
        kira_space_checkout_auto_stash: true,
    }
}

pub struct RepoSettings {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    settings: RepoSettingsSnapshot,
    /// The registered code hosts, read once.
    providers: Vec<githost::Info>,
    /// Moves with every newer value, so an older read does not replace it.
    revision: u64,
    _changed: Subscription,
}

impl RepoSettings {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        let changed = hub::subscribe(channels::GIT_REPO_SETTINGS_CHANGED, cx, move |push, cx| {
            this.update(cx, |this, cx| match push.payload {
                Ok(event) if this.repo_id.as_deref() == Some(&event.repo_id) => {
                    this.take(event.settings, cx);
                }
                Ok(_) => {}
                Err(_) => this.reload(cx),
            })
            .ok();
        });
        Self {
            window,
            repo_id: None,
            settings: default_repo_settings(),
            providers: Vec::new(),
            revision: 0,
            _changed: changed,
        }
    }

    pub fn get(&self) -> &RepoSettingsSnapshot {
        &self.settings
    }

    pub fn providers(&self) -> &[githost::Info] {
        &self.providers
    }

    pub fn load_providers(&mut self, cx: &mut Context<Self>) {
        if !self.providers.is_empty() {
            return;
        }
        let call = client::call(GIT_HOST_SERVICE_PROVIDERS, [], cx);
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(result) => {
                this.update(cx, |this, cx| {
                    this.providers = result.providers;
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn("repoSettings", "gitHost.providers failed", Some(&error)),
        })
        .detach();
    }

    pub(crate) fn take(&mut self, settings: RepoSettingsSnapshot, cx: &mut Context<Self>) {
        self.revision += 1;
        self.settings = settings;
        cx.notify();
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.repo_id = repo_id;
        if self.repo_id.is_some() {
            self.reload(cx);
        } else {
            self.take(default_repo_settings(), cx);
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        self.revision += 1;
        let revision = self.revision;
        let call = request!(
            self.window,
            GIT_SERVICE_REPO_SETTINGS_GET,
            GitRepoSettingsGetArgs,
            gitrpc::RepoSettingsGetParams { repo_id },
            cx
        );
        cx.spawn(async move |this, cx| match call.await {
            Ok(settings) => {
                this.update(cx, |this, cx| {
                    if this.revision == revision {
                        this.take(settings, cx);
                    }
                })
                .ok();
            }
            Err(error) => log::warn("repoSettings", "repoSettings.get failed", Some(&error)),
        })
        .detach();
    }

    pub fn set(
        &mut self,
        patch: gitrpc::RepoSettingsPatchWire,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), CallError>> {
        let Some(repo_id) = self.repo_id.clone() else {
            return Task::ready(Ok(()));
        };
        let params = gitrpc::RepoSettingsSetParams {
            repo_id: repo_id.clone(),
            patch,
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REPO_SETTINGS_SET,
            GitRepoSettingsSetArgs,
            params,
            cx
        );
        cx.spawn(async move |this, cx| {
            let settings = call.await?;
            this.update(cx, |this, cx| {
                if this.repo_id.as_deref() == Some(&repo_id) {
                    this.take(settings, cx);
                }
            })
            .ok();
            Ok(())
        })
    }
}
