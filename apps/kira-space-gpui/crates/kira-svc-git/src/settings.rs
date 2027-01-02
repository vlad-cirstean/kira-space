use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_wire::gitrpc::{RepoSettingsPatchWire, RepoSettingsSnapshot};

/// What the git views read of the app's settings and of one repository's. A repository is named by
/// its id, which is its root.
pub trait Settings: Send + Sync + 'static {
    /// The configured git, empty for the one found.
    fn git_path(&self) -> String;

    fn date_format(&self) -> String;

    fn repo(
        &self,
        ctx: &Ctx,
        repo_id: &str,
    ) -> BoxFuture<'static, Result<RepoSettingsSnapshot, ServiceError>>;

    /// Writes the fields `patch` has and answers the settings as they are then.
    fn set_repo(
        &self,
        ctx: &Ctx,
        repo_id: &str,
        patch: RepoSettingsPatchWire,
    ) -> BoxFuture<'static, Result<RepoSettingsSnapshot, ServiceError>>;
}
