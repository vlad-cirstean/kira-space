//! Finds `gh`, runs `--version` then `gh auth status`, and classifies; cached per host.

use crate::SharedLocator;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use kira_base::clock::Clock;
use kira_process::probe::{
    Cache, Fault, Output, REASON_CANCELLED, asymmetric, parse_version_line, step, timeout_reason,
};
use kira_service::{Ctx, Flight};
use tokio_util::sync::CancellationToken;

use super::runner::{RunError, Runner};
use crate::{Kind, Status};

const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const CONFIGURED: &str = "configured";

pub(super) struct Discovery {
    locator: SharedLocator,
    runner: Arc<dyn Runner>,
    cache: Cache<Status>,
    /// The hosts `gh auth status` lists, one probe for all of them.
    configured: Cache<Vec<String>>,
    warming: Flight<(), ()>,
}

impl Discovery {
    pub(super) fn new(
        locator: SharedLocator,
        runner: Arc<dyn Runner>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            locator,
            runner,
            cache: Cache::new(clock.clone(), asymmetric(Status::ok)),
            configured: Cache::new(clock, asymmetric(|hosts: &Vec<String>| !hosts.is_empty())),
            warming: Flight::default(),
        }
    }

    /// `gh`'s state for `host`, cached.
    pub(super) async fn status(&self, cancel: &CancellationToken, host: &str) -> Status {
        self.cache
            .get(cancel, host, || self.probe(cancel, host))
            .await
    }

    pub(super) fn forget(&self, host: &str) {
        self.cache.forget(&[host]);
    }

    /// Every host probed ok.
    pub(super) fn hosts(&self) -> Vec<String> {
        self.cache.keys(Status::ok)
    }

    /// The hosts `gh` has a login for, from one `gh auth status`. Output is read, never
    /// credentials.
    async fn configured_hosts(&self, cancel: &CancellationToken) -> Vec<String> {
        self.configured
            .get(cancel, CONFIGURED, || async {
                let Some(path) = self.locator.locate("").path else {
                    return Vec::new();
                };
                let (out, _) = self
                    .step(cancel, &path, &["auth", "status"], AUTH_TIMEOUT)
                    .await;
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.push('\n');
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                parse_auth_hosts(&text)
            })
            .await
    }

    /// The configured hosts from the cache only, never starting `gh`.
    pub(super) fn peek_configured_hosts(&self) -> Vec<String> {
        self.configured.peek(CONFIGURED).unwrap_or_default()
    }

    /// Refreshes the configured hosts in the background, one probe at a time, so that offline
    /// readers see them soon.
    pub(super) fn warm_configured_hosts(self: &Arc<Self>, call: &Ctx) {
        let discovery = self.clone();
        let backend = call.detached();
        call.spawn("code host list", async move {
            discovery
                .clone()
                .warming
                .run(&backend, "code host list", (), move |ctx| async move {
                    let (_ctx, cancel) = ctx.cancellable();
                    discovery.configured_hosts(&cancel).await;
                    Ok(())
                })
                .await
        });
    }

    async fn step(
        &self,
        cancel: &CancellationToken,
        path: &Path,
        args: &[&str],
        timeout: Duration,
    ) -> (Output, Option<Fault<RunError>>) {
        let args: Vec<String> = args.iter().map(|&a| a.to_owned()).collect();
        step(cancel, timeout, |token| async move {
            let out = self.runner.run(&token, path, &args, timeout).await?;
            Ok(Output {
                stdout: out.stdout,
                stderr: out.stderr,
                exit_code: out.exit_code,
            })
        })
        .await
    }

    /// Locate, `gh --version`, `gh auth status --hostname <host>`; no version floor.
    async fn probe(&self, cancel: &CancellationToken, host: &str) -> Status {
        let located = self.locator.locate("");
        let Some(path) = located.path else {
            let mut status = Status::new(
                Kind::NotFound,
                host,
                "GitHub CLI is unavailable — install `gh` to see pull request status",
            );
            status.probed = located.probed;
            return status;
        };
        let shown = path.to_string_lossy().into_owned();
        let not_found = |reason: String| Status {
            path: shown.clone(),
            ..Status::new(Kind::NotFound, host, reason)
        };

        let (out, fault) = self
            .step(cancel, &path, &["--version"], VERSION_TIMEOUT)
            .await;
        match fault {
            Some(Fault::Timeout) => {
                return not_found(timeout_reason("gh --version", VERSION_TIMEOUT));
            }
            Some(Fault::Cancelled) => return not_found(REASON_CANCELLED.into()),
            Some(Fault::Start(error)) => return not_found(started_reason(&error)),
            Some(Fault::Exit) => return not_found("gh could not be started".into()),
            None => {}
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let Some(version) = parse_version_line(&text, "gh") else {
            return not_found("gh did not report a version".into());
        };
        let version = version.to_owned();

        let args = ["auth", "status", "--hostname", host];
        let (out, fault) = self.step(cancel, &path, &args, AUTH_TIMEOUT).await;
        let (kind, reason, account) = match fault {
            Some(Fault::Timeout) => {
                return not_found(timeout_reason("gh auth status", AUTH_TIMEOUT));
            }
            Some(Fault::Cancelled) => return not_found(REASON_CANCELLED.into()),
            Some(Fault::Start(error)) => return not_found(started_reason(&error)),
            Some(Fault::Exit) => (
                Kind::Unauthenticated,
                format!("not logged in to {host} — run `gh auth login`"),
                String::new(),
            ),
            None => {
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                (Kind::Ok, String::new(), parse_auth_account(&text))
            }
        };
        Status {
            path: shown,
            version,
            account,
            ..Status::new(kind, host, reason)
        }
    }
}

fn started_reason(error: &RunError) -> String {
    match error {
        RunError::Start(error) => format!("gh could not be started: {error}"),
        RunError::Timeout | RunError::Cancelled => "gh could not be started".into(),
    }
}

/// The account of "Logged in to github.com account octocat (keyring)"; empty when not recognised.
fn parse_auth_account(output: &str) -> String {
    output
        .lines()
        .find_map(|line| {
            let (_, rest) = line.trim().split_once("account ")?;
            rest.split_whitespace().next().map(str::to_owned)
        })
        .unwrap_or_default()
}

/// The host header lines of `gh auth status`: unindented, one word, a dot.
fn parse_auth_hosts(output: &str) -> Vec<String> {
    output
        .lines()
        .map(|line| line.trim_end_matches(['\r', ' ']))
        .filter(|line| !line.contains([' ', '\t']) && line.contains('.'))
        .map(str::to_lowercase)
        .collect()
}
