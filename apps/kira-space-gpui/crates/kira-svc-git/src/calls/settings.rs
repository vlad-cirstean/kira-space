//! A repository's git settings.

use std::sync::Arc;

use kira_messages::messages::catalog::backend::SPACE_GITRPC_FIELD_UNAVAILABLE_BODY;
use kira_service::{Ctx, Registry, ServiceError};
use kira_wire::bridge::{
    GIT_SERVICE_REPO_SETTINGS_GET, GIT_SERVICE_REPO_SETTINGS_SET, GitRepoSettingsGetArgs,
    GitRepoSettingsSetArgs,
};
use kira_wire::channels::GIT_REPO_SETTINGS_CHANGED;
use kira_wire::codes;
use kira_wire::gitrpc::{RepoSettingsChangedPayload, RepoSettingsPatchWire, RepoSettingsSnapshot};

use crate::check::{nfc, require};
use crate::error::catalog;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_REPO_SETTINGS_GET, get);
    to.method(GIT_SERVICE_REPO_SETTINGS_SET, set);
}

/// Whether the patch writes what only the repository's form writes. Every field is named, so that a
/// new one has to be placed here.
fn restricted(patch: &RepoSettingsPatchWire) -> bool {
    let RepoSettingsPatchWire {
        kira_space_graph_page_size: _,
        kira_space_graph_scope: _,
        kira_space_stash_show_in_graph: _,
        kira_space_stash_include_untracked: _,
        kira_space_review_base_candidates: _,
        kira_space_pull_strategy: _,
        kira_space_git_host_provider: _,
        kira_space_worktree_prepare_script: script,
        kira_space_worktree_base_path: folder,
        kira_space_checkout_auto_stash: _,
    } = patch;
    script.is_some() || folder.is_some()
}

async fn get(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRepoSettingsGetArgs,),
) -> Result<RepoSettingsSnapshot, ServiceError> {
    service.windows().of(&args.window_key)?;
    require("repoSettings.get", &[("repoId", &args.params.repo_id)])?;
    service
        .settings
        .repo(&ctx, &nfc(&args.params.repo_id))
        .await
}

/// The change goes to every window.
async fn set(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRepoSettingsSetArgs,),
) -> Result<RepoSettingsSnapshot, ServiceError> {
    service.windows().of(&args.window_key)?;
    let params = args.params;
    if restricted(&params.patch) {
        return Err(catalog(
            codes::READ_ONLY,
            SPACE_GITRPC_FIELD_UNAVAILABLE_BODY,
        ));
    }
    require("repoSettings.set", &[("repoId", &params.repo_id)])?;
    let repo_id = nfc(&params.repo_id);
    let settings = service
        .settings
        .set_repo(&ctx, &repo_id, params.patch)
        .await?;
    ctx.events().emit(
        GIT_REPO_SETTINGS_CHANGED,
        RepoSettingsChangedPayload {
            repo_id,
            settings: settings.clone(),
        },
    );
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_script_and_the_folder_are_refused() {
        let open = RepoSettingsPatchWire {
            kira_space_graph_scope: Some("head".to_owned()),
            ..RepoSettingsPatchWire::default()
        };
        assert!(!restricted(&open));
        let script = RepoSettingsPatchWire {
            kira_space_worktree_prepare_script: Some(String::new()),
            ..RepoSettingsPatchWire::default()
        };
        assert!(restricted(&script));
        let folder = RepoSettingsPatchWire {
            kira_space_worktree_base_path: Some(String::new()),
            ..RepoSettingsPatchWire::default()
        };
        assert!(restricted(&folder));
    }
}
