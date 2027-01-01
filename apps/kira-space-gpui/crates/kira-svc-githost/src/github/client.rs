//! Every `gh api` call: the sign-in gate, the argv, and the decoding of an answer.

use std::path::Path;
use std::time::Duration;

use crate::cli::Cli;
use kira_service::Ctx;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::discovery::Discovery;
use super::errors::{self, REASON_NO_ANSWER, REASON_RATE_LIMITED, REASON_UNREADABLE};
use super::runner::{RunError, RunOutput, Runner};
use crate::{Answer, Kind, Repo, Status, links};

/// Pins one REST version, so a default bump cannot change field shapes.
const API_VERSION: &str = "2022-11-28";
pub(super) const API_TIMEOUT: Duration = Duration::from_secs(10);
/// One `gh api graphql` call, and one write: POSTs are slow on large pull requests.
pub(super) const SLOW_TIMEOUT: Duration = Duration::from_secs(30);

/// `owner/name` of a REST path.
pub(super) fn repo_path(repo: &Repo) -> String {
    let (owner, name) = (
        links::path_escape(&repo.owner),
        links::path_escape(&repo.name),
    );
    format!("{owner}/{name}")
}

pub(super) fn argv(host: &str, method: &str, path: &str) -> Vec<String> {
    let version = format!("X-GitHub-Api-Version: {API_VERSION}");
    [
        "api",
        "--hostname",
        host,
        "--method",
        method,
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        &version,
        path,
    ]
    .map(str::to_owned)
    .into()
}

/// One query variable: a string goes with `-f` (`-F` reads `@` values from files), an integer with
/// `-F`.
pub(super) enum Var<'a> {
    Str(&'static str, &'a str),
    Int(&'static str, i64),
}

pub(super) fn graphql_argv(host: &str, query: &str, vars: &[Var<'_>]) -> Vec<String> {
    let mut args: Vec<String> = ["api", "graphql", "--hostname", host, "-f"]
        .map(str::to_owned)
        .into();
    args.push(format!("query={query}"));
    push_vars(&mut args, vars);
    args
}

fn push_vars(args: &mut Vec<String>, vars: &[Var<'_>]) {
    for var in vars {
        let (flag, value) = match var {
            Var::Str(name, value) => ("-f", format!("{name}={value}")),
            Var::Int(name, value) => ("-F", format!("{name}={value}")),
        };
        args.extend([flag.to_owned(), value]);
    }
}

#[derive(Deserialize)]
struct GraphqlError {
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    data: Value,
    #[serde(default, deserialize_with = "crate::null_default")]
    errors: Vec<GraphqlError>,
}

pub(super) type Client = Cli<Discovery, dyn Runner>;

impl Client {
    /// One start of `gh` for a signed in host; nothing starts when the host's state is not ok.
    pub(super) async fn spawn(
        &self,
        ctx: &Ctx,
        host: &str,
        args: Vec<String>,
        timeout: Duration,
    ) -> Answer<Result<RunOutput, RunError>> {
        let (_child, cancel) = ctx.cancellable();
        let signed_in = self.discovery.status(&cancel, host).await;
        if !signed_in.ok() {
            return Err(Box::new(signed_in));
        }
        let path = Path::new(&signed_in.path);
        Ok(self.runner.run(&cancel, path, &args, timeout).await)
    }

    async fn call(
        &self,
        ctx: &Ctx,
        host: &str,
        args: Vec<String>,
        timeout: Duration,
        write: bool,
    ) -> Answer<RunOutput> {
        let run = self.spawn(ctx, host, args, timeout).await?;
        let status = errors::classify(host, run.as_ref(), ctx.is_cancelled());
        match run {
            Ok(out) if status.ok() => Ok(out),
            // A write that timed out may still have landed, so its reason invites no duplicate.
            Err(RunError::Timeout) if write && !ctx.is_cancelled() => Err(Box::new(Status {
                reason: errors::REASON_WRITE_TIMEOUT.into(),
                ..status
            })),
            _ => Err(Box::new(status)),
        }
    }

    /// A REST read, decoded.
    pub(super) async fn get<T: DeserializeOwned>(
        &self,
        ctx: &Ctx,
        host: &str,
        path: &str,
    ) -> Answer<T> {
        let args = argv(host, "GET", path);
        let out = self.call(ctx, host, args, API_TIMEOUT, false).await?;
        decode(host, &out.stdout)
    }

    /// A POST of `fields`; a typed field sends a JSON integer (`-F` reads `@` values from files, so
    /// only integers use it). A write is never retried.
    pub(super) async fn post(
        &self,
        ctx: &Ctx,
        host: &str,
        path: &str,
        fields: &[Var<'_>],
    ) -> Answer<()> {
        let mut args = argv(host, "POST", path);
        push_vars(&mut args, fields);
        self.call(ctx, host, args, SLOW_TIMEOUT, true)
            .await
            .map(drop)
    }

    /// One query. A partial answer (data beside errors) is an answer.
    pub(super) async fn graphql<T: DeserializeOwned>(
        &self,
        ctx: &Ctx,
        host: &str,
        query: &str,
        vars: &[Var<'_>],
    ) -> Result<T, GraphqlFailure> {
        let args = graphql_argv(host, query, vars);
        let run = self.spawn(ctx, host, args, SLOW_TIMEOUT).await?;
        let out = match run {
            Ok(out) if !ctx.is_cancelled() => out,
            run => {
                let status = errors::classify(host, run.as_ref(), ctx.is_cancelled());
                return Err(Box::new(status).into());
            }
        };
        let envelope: Option<Envelope> = serde_json::from_slice(&out.stdout).ok();
        match &envelope {
            Some(envelope) if !envelope.errors.is_empty() => {
                if envelope.data.is_null() {
                    let mut reason = envelope.errors[0].message.clone();
                    if reason.to_lowercase().contains("rate limit") {
                        reason = REASON_RATE_LIMITED.into();
                    } else if reason.is_empty() {
                        reason = REASON_NO_ANSWER.into();
                    }
                    let mut status = Status::new(Kind::Forbidden, host, reason);
                    status.rate_limited = status.reason == REASON_RATE_LIMITED;
                    return Err(Box::new(status).into());
                }
            }
            _ => {
                let status = errors::classify(host, Ok(&out), false);
                if !status.ok() {
                    return Err(Box::new(status).into());
                }
            }
        }
        let Some(envelope) = envelope else {
            return Err(unreadable(host).into());
        };
        serde_json::from_value(envelope.data).map_err(|_| unreadable(host).into())
    }
}

/// Why a query has no answer.
pub(super) struct GraphqlFailure(pub(super) Box<Status>);

impl From<Box<Status>> for GraphqlFailure {
    fn from(status: Box<Status>) -> Self {
        Self(status)
    }
}

fn unreadable(host: &str) -> Box<Status> {
    Box::new(Status::new(Kind::Forbidden, host, REASON_UNREADABLE))
}

pub(super) fn decode<T: DeserializeOwned>(host: &str, stdout: &[u8]) -> Answer<T> {
    serde_json::from_slice(stdout).map_err(|_| unreadable(host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_or_name_cannot_reshape_the_path() {
        let repo = Repo {
            host: "github.com".into(),
            owner: "owner".into(),
            name: "repo?evil=1".into(),
        };
        assert_eq!(repo_path(&repo), "owner/repo%3Fevil=1");
    }
}
