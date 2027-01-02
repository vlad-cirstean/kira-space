use std::path::PathBuf;
use std::sync::Arc;

use kira_service::{BoxFuture, Ctx, Registry, ServerStream, Service, ServiceError};
use kira_svc_gitclient::{Call, Discovery};
use kira_svc_gitcred::Relay;
use kira_svc_gitsession::{Conn, RepoEntry};
use kira_wire::gitclient::GitStatus;

use crate::calls;
use crate::check::nfc;
use crate::error;
use crate::plane;
use crate::settings::Settings;
use crate::windows::GitWindows;

pub struct Options {
    /// The repositories, shared with every other holder.
    pub registry: Arc<kira_svc_gitsession::Registry>,
    pub discovery: Arc<Discovery>,
    pub settings: Arc<dyn Settings>,
    /// Where a window answers git's credential prompts.
    pub relay: Arc<Relay>,
    /// The app's version.
    pub version: String,
}

pub struct GitService {
    pub(crate) registry: Arc<kira_svc_gitsession::Registry>,
    pub(crate) discovery: Arc<Discovery>,
    pub(crate) settings: Arc<dyn Settings>,
    pub(crate) version: String,
    windows: GitWindows,
}

impl GitService {
    pub fn new(options: Options) -> Arc<Self> {
        Arc::new(Self {
            registry: options.registry,
            discovery: options.discovery,
            settings: options.settings,
            version: options.version,
            windows: GitWindows::new(options.relay),
        })
    }

    pub fn windows(&self) -> &GitWindows {
        &self.windows
    }

    /// Serves one graph stream of the app.
    pub async fn graph_stream(
        self: Arc<Self>,
        ctx: Ctx,
        stream: ServerStream,
    ) -> Result<(), ServiceError> {
        let source = Arc::new(calls::graph::Source(self));
        plane::serve(ctx, stream, source, plane::MAX_FRAME).await;
        Ok(())
    }

    /// A call of `conn`'s window, which the operation log names.
    pub(crate) fn call(conn: &Conn, ctx: Ctx) -> Call {
        Call {
            origin: Some(conn.origin().clone()),
            ..Call::new(ctx)
        }
    }

    /// The window's connection and the repository it opened as `repo_id`.
    pub(crate) fn held(
        &self,
        window: &str,
        repo_id: &str,
    ) -> Result<(Arc<Conn>, Arc<RepoEntry>), ServiceError> {
        let conn = self.windows.of(window)?;
        let entry = conn.entry(&nfc(repo_id)).map_err(error::git)?;
        Ok((conn, entry))
    }

    pub(crate) async fn git_status(&self, ctx: &Ctx) -> GitStatus {
        let configured = self.settings.git_path();
        self.discovery
            .status(&Call::new(ctx.clone()), &configured)
            .await
    }

    /// The git to run, read at each call: a stale setting would run the wrong one.
    pub(crate) async fn git(&self, ctx: &Ctx) -> Result<PathBuf, ServiceError> {
        let status = self.git_status(ctx).await;
        if status.kind != "ok" {
            return Err(error::git_unavailable());
        }
        Ok(status.path.into())
    }
}

impl Service for GitService {
    fn name(&self) -> &'static str {
        "git"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        calls::register(to);
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        self.windows.start(ctx.events());
        Box::pin(async { Ok(()) })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.windows.close_all().await })
    }
}
