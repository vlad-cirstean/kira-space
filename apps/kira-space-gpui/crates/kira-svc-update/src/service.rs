//! `UpdateService`: status, a check on demand, the install and its cancel. No URL and no error
//! string of a fetch reaches the client.

use std::path::Path;
use std::sync::Arc;

use kira_messages::messages::catalog::backend::{
    CORE_APP_UPDATE_NO_NEWER_RELEASE_BODY, CORE_APP_UPDATE_NOT_RELEASE_BODY,
};
use kira_messages::text::backend::CoreAppUpdateCheckFailedBody;
use kira_release::consts::{INDEX_URL, INSTALL_SCRIPT_URL, platform_asset};
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_wire::bridge::{
    UPDATE_SERVICE_CANCEL_INSTALL, UPDATE_SERVICE_CHECK, UPDATE_SERVICE_INSTALL_UPDATE,
    UPDATE_SERVICE_STATUS, UpdateStatus,
};

use crate::checker::{CheckError, Checker, Found, Source};
use crate::installer::{Installer, Target};

/// What a test sets instead of the real places. Empty takes the real one.
#[derive(Clone, Debug, Default)]
pub struct UpdateOptions {
    /// The version the updater takes for the running one.
    pub running: Option<String>,
    pub index_url: Option<String>,
    pub asset: Option<String>,
    pub script_url: Option<String>,
    /// The process an install waits for, where another one hosts the app.
    pub wait_pid: Option<u32>,
}

/// For the dialog only; `scripts/install.sh` writes its log there.
const SHOWN_LOG: &str = "~/Library/Logs/Kira Space/install.log";

pub struct UpdateService {
    checker: Arc<Checker>,
    installer: Installer,
}

impl UpdateService {
    /// `version` is the program's own; `user_home` holds the install log.
    pub fn new(version: &str, user_home: &Path, options: UpdateOptions) -> Arc<Self> {
        let running = options.running.unwrap_or_else(|| version.to_owned());
        let agent = format!("Kira Space/{running}");
        let checker = Checker::new(Source {
            agent: agent.clone(),
            running: running.clone(),
            index_url: options.index_url.unwrap_or_else(|| INDEX_URL.to_owned()),
            asset: options.asset.unwrap_or_else(|| platform_asset().to_owned()),
        });
        let installer = Installer::new(Target {
            running,
            agent,
            wait_pid: options.wait_pid.unwrap_or_else(std::process::id),
            script_url: options
                .script_url
                .unwrap_or_else(|| INSTALL_SCRIPT_URL.to_owned()),
            log: user_home.join("Library/Logs/Kira Space/install.log"),
        });
        Arc::new(Self { checker, installer })
    }

    async fn status(&self, ctx: &Ctx) -> UpdateStatus {
        wire(self.checker.status(ctx).await)
    }

    async fn check(&self, ctx: &Ctx) -> Result<UpdateStatus, ServiceError> {
        match self.checker.check(ctx).await {
            Ok(found) => Ok(wire(found)),
            Err(CheckError::NotRelease) => {
                let text = CORE_APP_UPDATE_NOT_RELEASE_BODY.text();
                Err(ServiceError::text(codes::CONFLICT, text))
            }
            Err(CheckError::Fetch(cause)) => {
                tracing::warn!(scope = "appupdate", %cause, "manual check failed");
                let cause = cause.short();
                let text = CoreAppUpdateCheckFailedBody { cause: &cause };
                Err(ServiceError::text(codes::UNAVAILABLE, text))
            }
            Err(CheckError::Ended(error)) => Err(error),
        }
    }

    /// Stages the cached update, then quits so that the installer can swap the bundle.
    async fn install(&self, ctx: &Ctx) -> Result<(), ServiceError> {
        let found = self.checker.status(ctx).await;
        if found.step.target.is_empty() {
            let text = CORE_APP_UPDATE_NO_NEWER_RELEASE_BODY.text();
            return Err(ServiceError::text(codes::CONFLICT, text));
        }
        let tag = format!("v{}", found.step.target);
        self.installer.stage(ctx, &tag).await?;
        ctx.quit();
        Ok(())
    }
}

fn wire(found: Found) -> UpdateStatus {
    UpdateStatus {
        update_available: !found.step.target.is_empty(),
        current_version: found.current,
        target_version: found.step.target,
        newest_version: found.step.newest,
        install_log_path: SHOWN_LOG.to_owned(),
    }
}

impl Service for UpdateService {
    fn name(&self) -> &'static str {
        "update"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            UPDATE_SERVICE_STATUS,
            |service: Arc<Self>, ctx, _| async move { Ok(service.status(&ctx).await) },
        );
        to.method(
            UPDATE_SERVICE_CHECK,
            |service: Arc<Self>, ctx, _| async move { service.check(&ctx).await },
        );
        to.method(
            UPDATE_SERVICE_INSTALL_UPDATE,
            |service: Arc<Self>, ctx, _| async move { service.install(&ctx).await },
        );
        to.method(
            UPDATE_SERVICE_CANCEL_INSTALL,
            |service: Arc<Self>, _, _| async move {
                service.installer.cancel();
                Ok(())
            },
        );
    }
}
