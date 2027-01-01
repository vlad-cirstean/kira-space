//! Finds `az`, checks the azure-devops extension and probes sign-in per organization URL.

use crate::SharedLocator;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_process::probe::{Cache, NOT_OK_TTL, OK_TTL, asymmetric};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use super::errors::{REASON_DEFAULTS, REASON_EXTENSION, classify, status};
use super::remote::normalize_org_url;
use super::runner::{Failed, Runner, run_within};
use crate::{Kind, Status};

const VERSION_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULTS_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|&a| a.to_owned()).collect()
}

/// One `az` call naming its organization with `--detect false`, so `az` never reads the working
/// directory's remote.
pub(super) fn argv(sub: &[&str], org: &str, extra: &[&str]) -> Vec<String> {
    let tail = [
        "--org",
        org,
        "--detect",
        "false",
        "--only-show-errors",
        "-o",
        "json",
    ];
    strings(&[sub, extra, &tail].concat())
}

/// The organization `az devops configure` holds, as a URL; empty when unset.
#[derive(Clone, Default)]
pub(super) struct Defaults {
    pub(super) org_url: String,
}

pub(super) struct Discovery {
    locator: SharedLocator,
    runner: Arc<dyn Runner>,
    /// Per organization URL; empty is the default organization.
    orgs: Cache<Status>,
    /// The binary and extension, apart from any organization.
    tool: Cache<Status>,
    defaults: Cache<Result<Defaults, Box<Status>>>,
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
            orgs: Cache::new(clock.clone(), asymmetric(Status::ok)),
            tool: Cache::new(clock.clone(), asymmetric(Status::ok)),
            defaults: Cache::new(clock, |read: &Result<Defaults, Box<Status>>| match read {
                // A failed read is never reused.
                Err(_) => Duration::ZERO,
                Ok(d) if d.org_url.is_empty() => NOT_OK_TTL,
                Ok(_) => OK_TTL,
            }),
        }
    }

    /// Whether `az` can act on `org`; empty means the default organization.
    pub(super) fn status<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        org: &'a str,
    ) -> BoxFuture<'a, Status> {
        Box::pin(self.orgs.get(cancel, org, || self.probe(cancel, org)))
    }

    /// Drops the cached defaults and the probes that depend on them.
    pub(super) fn forget_defaults(&self) {
        self.orgs.forget(&[""]);
        if let Some(Ok(defaults)) = self.defaults.peek("") {
            self.orgs.forget(&[&defaults.org_url]);
        }
        self.defaults.clear();
        self.tool.clear();
    }

    async fn probe(&self, cancel: &CancellationToken, org: &str) -> Status {
        let tool = self.tool.get(cancel, "", || self.probe_az(cancel)).await;
        if !tool.ok() {
            return Status {
                site: org.to_owned(),
                ..tool
            };
        }
        let path = Path::new(&tool.path);
        if org.is_empty() {
            return match self.load_defaults(cancel, path).await {
                Err(failed) => *failed,
                Ok(d) if d.org_url.is_empty() => status("", Kind::Unauthenticated, REASON_DEFAULTS),
                Ok(d) => self.status(cancel, &d.org_url).await,
            };
        }
        let args = argv(&["devops", "project", "list"], org, &["--top", "1"]);
        if let Err(failed) = self.run(cancel, path, PROBE_TIMEOUT, &args).await {
            return Status {
                path: tool.path.clone(),
                ..classify(org, &failed, false)
            };
        }
        let account = self.account(cancel, path).await;
        Status {
            path: tool.path.clone(),
            version: tool.version.clone(),
            account,
            ..status(org, Kind::Ok, "")
        }
    }

    async fn probe_az(&self, cancel: &CancellationToken) -> Status {
        let located = self.locator.locate("");
        let Some(path) = located.path else {
            let reason = "Azure CLI is unavailable — install `az` to see Azure Repos pull requests";
            return Status {
                probed: located.probed,
                ..status("", Kind::NotFound, reason)
            };
        };
        let shown = path.to_string_lossy().into_owned();
        let args = strings(&["version", "--only-show-errors", "-o", "json"]);
        let found = match self.run(cancel, &path, VERSION_TIMEOUT, &args).await {
            Ok(out) => parse_version(&out),
            Err(failed) => {
                let mut found = classify("", &failed, false);
                if found.kind == Kind::Forbidden {
                    found.kind = Kind::NotFound;
                }
                return Status {
                    path: shown,
                    ..found
                };
            }
        };
        let (version, kind, reason) = match found {
            None => (String::new(), Kind::NotFound, "az did not report a version"),
            Some((version, None)) => (version, Kind::NotFound, REASON_EXTENSION),
            Some((version, Some(ext))) => (format!("{version} (azure-devops {ext})"), Kind::Ok, ""),
        };
        Status {
            path: shown,
            version,
            ..status("", kind, reason)
        }
    }

    async fn load_defaults(
        &self,
        cancel: &CancellationToken,
        path: &Path,
    ) -> Result<Defaults, Box<Status>> {
        self.defaults
            .get(cancel, "", || async {
                let args = strings(&["devops", "configure", "--list", "--only-show-errors"]);
                match self.run(cancel, path, DEFAULTS_TIMEOUT, &args).await {
                    Ok(out) => Ok(parse_defaults(&String::from_utf8_lossy(&out))),
                    Err(failed) => Err(Box::new(Status {
                        path: path.to_string_lossy().into_owned(),
                        ..classify("", &failed, false)
                    })),
                }
            })
            .await
    }

    /// The `az` login, best effort: a PAT sign-in has no `az` account.
    async fn account(&self, cancel: &CancellationToken, path: &Path) -> String {
        let args = strings(&[
            "account",
            "show",
            "--query",
            "user.name",
            "-o",
            "tsv",
            "--only-show-errors",
        ]);
        let out = self.run(cancel, path, ACCOUNT_TIMEOUT, &args).await;
        out.map_or_else(
            |_| String::new(),
            |out| String::from_utf8_lossy(&out).trim().to_owned(),
        )
    }

    async fn run(
        &self,
        cancel: &CancellationToken,
        path: &Path,
        limit: Duration,
        args: &[String],
    ) -> Result<Vec<u8>, Failed> {
        run_within(self.runner.as_ref(), cancel, path, limit, args).await
    }
}

/// The CLI version and that of the azure-devops extension, if installed.
pub(super) fn parse_version(out: &[u8]) -> Option<(String, Option<String>)> {
    #[derive(Deserialize)]
    struct Versions {
        #[serde(rename = "azure-cli")]
        cli: String,
        #[serde(default, deserialize_with = "crate::null_default")]
        extensions: BTreeMap<String, String>,
    }
    let mut found: Versions = serde_json::from_slice(out).ok()?;
    let extension = found.extensions.remove("azure-devops");
    (!found.cli.is_empty()).then_some((found.cli, extension))
}

/// The `[defaults]` section of `az devops configure --list`.
pub(super) fn parse_defaults(out: &str) -> Defaults {
    let mut found = Defaults::default();
    let mut in_defaults = false;
    for line in out.lines().map(str::trim) {
        if line.starts_with('[') {
            in_defaults = line == "[defaults]";
        } else if in_defaults
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "organization"
            && let Some(url) = normalize_org_url(value)
        {
            found.org_url = url;
        }
    }
    found
}
