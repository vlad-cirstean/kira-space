//! `GitHostService`: names the hosts, lists their CLIs, opens a change request in the browser.

use std::sync::Arc;

use futures_util::future::join_all;
use kira_messages::text::backend::SpaceGitHostNotChangeRequestUrlBody;
use kira_service::{Ctx, Registry as Methods, Service, ServiceError, codes};
use kira_wire::bridge::{
    GIT_HOST_SERVICE_OPEN_CHANGE_REQUEST_URL, GIT_HOST_SERVICE_PROVIDERS, GIT_HOST_SERVICE_TOOLS,
    Tool, ToolStatus, ToolsResult,
};
use kira_wire::githost::Providers;
use kira_wire::hostcall::UrlArgs;

use crate::{Provider, Registry, Status};

const KIND_HOST: &str = "host";

pub struct GitHostService {
    hosts: Arc<Registry>,
}

impl GitHostService {
    pub fn new(hosts: Arc<Registry>) -> Self {
        Self { hosts }
    }

    /// Refuses any URL no provider accepts: macOS `open` acts on any scheme.
    pub async fn open_change_request_url(
        &self,
        ctx: &Ctx,
        url: String,
    ) -> Result<(), ServiceError> {
        if !self.hosts.is_change_request_url(ctx, &url).await {
            let labels = self.hosts.change_request_labels();
            return Err(ServiceError::text(
                codes::BAD_REQUEST,
                SpaceGitHostNotChangeRequestUrlBody {
                    change_requests: &labels,
                },
            ));
        }
        ctx.host()
            .call("browser.openUrl", |host| {
                host.browser_open_url(UrlArgs { url })
            })
            .await?;
        Ok(())
    }

    pub fn providers(&self) -> Providers {
        Providers {
            providers: self.hosts.infos(),
        }
    }

    /// Probes every host CLI at once; `refresh` skips the cache.
    pub async fn tools(&self, ctx: &Ctx, refresh: bool) -> ToolsResult {
        let probes = self.hosts.all().iter().filter_map(|provider| {
            let cli = provider.cli()?;
            let provider: &dyn Provider = provider.as_ref();
            Some(async move {
                let terms = provider.terms();
                Tool {
                    kind: KIND_HOST.into(),
                    provider: provider.id().into(),
                    label: terms.label.into(),
                    cli: terms.cli.into(),
                    setup: cli.setup(),
                    status: tool_status(cli.cli_status(ctx, refresh).await),
                }
            })
        });
        ToolsResult {
            tools: join_all(probes).await,
        }
    }
}

fn tool_status(status: Status) -> ToolStatus {
    ToolStatus {
        kind: status.kind.as_str().into(),
        path: status.path,
        version: status.version,
        account: status.account,
        site: status.site,
        reason: status.reason,
        probed: status.probed,
    }
}

impl Service for GitHostService {
    fn name(&self) -> &'static str {
        "githost"
    }

    fn register(self: Arc<Self>, to: &mut Methods) {
        to.method(
            GIT_HOST_SERVICE_OPEN_CHANGE_REQUEST_URL,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.open_change_request_url(&ctx, args.url).await
            },
        );
        to.method(
            GIT_HOST_SERVICE_PROVIDERS,
            |service: Arc<Self>, _, _| async move { Ok(service.providers()) },
        );
        to.method(
            GIT_HOST_SERVICE_TOOLS,
            |service: Arc<Self>, ctx, (args,)| async move {
                Ok(service.tools(&ctx, args.refresh).await)
            },
        );
    }
}
