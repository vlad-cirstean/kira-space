//! The one place an HTTP status or a `gh` exit is interpreted.

use serde::Deserialize;
use serde_json::Value;

use super::runner::{MAX_STDOUT, RunError, RunOutput};
use crate::{Kind, Status};

/// `gh api`'s JSON error body; the HTTP status is only in stderr's `gh: <message> (HTTP <code>)`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ErrorBody {
    #[serde(deserialize_with = "crate::null_default")]
    message: String,
    #[serde(deserialize_with = "crate::null_default")]
    errors: Vec<Value>,
}

pub(super) const REASON_UNREADABLE: &str = "GitHub returned an unreadable response";
pub(super) const REASON_RATE_LIMITED: &str = "GitHub API rate limit exhausted — try again later";
pub(super) const REASON_NO_ANSWER: &str = "GitHub did not answer — try again later";
pub(super) const REASON_WRITE_TIMEOUT: &str = "GitHub did not respond within 30s. The request may have been recorded; open the PR to check before trying again";

fn too_large_reason() -> String {
    format!(
        "GitHub's response was over {} MiB, too large to read",
        MAX_STDOUT >> 20
    )
}

fn forbidden(host: &str, reason: impl Into<String>) -> Status {
    let mut status = Status::new(Kind::Forbidden, host, reason);
    status.rate_limited = status.reason.to_lowercase().contains("rate limit");
    status
}

/// The repository GitHub does not show to the viewer.
pub(super) fn gone(host: &str) -> Status {
    let mut status = forbidden(host, "not found, or you cannot see it");
    status.gone = true;
    status
}

fn http_status(stderr: &str) -> Option<u16> {
    let rest = &stderr[stderr.rfind("(HTTP ")? + "(HTTP ".len()..];
    rest[..rest.find(')')?].trim().parse().ok()
}

fn body(stdout: &[u8]) -> Option<ErrorBody> {
    serde_json::from_slice(stdout).ok()
}

/// A 422 body's first `errors` entry (text or an object's message), else the body's message.
fn validation_message(stdout: &[u8]) -> String {
    let Some(body) = body(stdout) else {
        return String::new();
    };
    let first = body.errors.first().and_then(|first| {
        first
            .as_str()
            .or_else(|| first.get("message").and_then(Value::as_str))
            .filter(|text| !text.is_empty())
    });
    first.map_or_else(|| body.message.clone(), str::to_owned)
}

fn or_default(message: String, fallback: &str) -> String {
    if message.is_empty() {
        fallback.to_owned()
    } else {
        message
    }
}

/// `cancelled` goes first: a cancel is no GitHub failure.
pub(super) fn classify(host: &str, run: Result<&RunOutput, &RunError>, cancelled: bool) -> Status {
    let not_found = |reason: String| Status::new(Kind::NotFound, host, reason);
    if cancelled {
        return not_found("cancelled".into());
    }
    let out = match run {
        Ok(out) => out,
        Err(RunError::Timeout) => return not_found("gh api did not respond within 10s".into()),
        Err(RunError::Cancelled) => return not_found("cancelled".into()),
        Err(RunError::Start(error)) => {
            return not_found(format!("gh could not be started: {error}"));
        }
    };
    if out.truncated {
        return forbidden(host, too_large_reason());
    }
    if out.exit_code == 0 {
        return Status::new(Kind::Ok, host, "");
    }

    let stderr = String::from_utf8_lossy(&out.stderr);
    let lower = stderr.to_lowercase();
    let message = || body(&out.stdout).map(|b| b.message).unwrap_or_default();
    match http_status(&stderr) {
        Some(401) => Status::new(
            Kind::Unauthenticated,
            host,
            "GitHub rejected the request — run `gh auth login`",
        ),
        Some(403) if lower.contains("rate limit") => forbidden(host, REASON_RATE_LIMITED),
        Some(403) if lower.contains("saml") || lower.contains("sso") => forbidden(
            host,
            "this organization requires SSO authorization for your token",
        ),
        Some(403) => forbidden(
            host,
            or_default(message(), "your token lacks the required scope"),
        ),
        Some(429) => forbidden(host, REASON_RATE_LIMITED),
        Some(404) => gone(host),
        Some(422) => forbidden(
            host,
            or_default(
                validation_message(&out.stdout),
                "GitHub refused the request",
            ),
        ),
        Some(500..) => forbidden(host, REASON_NO_ANSWER),
        _ => forbidden(host, or_default(message(), REASON_NO_ANSWER)),
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    fn exit(stdout: &str, stderr: &str) -> RunOutput {
        RunOutput {
            stdout: stdout.into(),
            stderr: stderr.into(),
            exit_code: 1,
            truncated: false,
        }
    }

    #[test]
    fn each_row_of_the_status_table() {
        let answered = [
            (
                exit("", "gh: Bad credentials (HTTP 401)"),
                Kind::Unauthenticated,
                "gh auth login",
            ),
            (
                exit("", "gh: API rate limit exceeded for user ID 1. (HTTP 403)"),
                Kind::Forbidden,
                "rate limit",
            ),
            (
                exit(
                    r#"{"message":"Unprocessable Entity","errors":["Can not approve your own pull request"]}"#,
                    "gh: Unprocessable Entity (HTTP 422)",
                ),
                Kind::Forbidden,
                "Can not approve your own pull request",
            ),
            (
                exit(
                    "",
                    "gh: Resource protected by organization SAML enforcement. (HTTP 403)",
                ),
                Kind::Forbidden,
                "SSO",
            ),
            (
                exit(
                    r#"{"message":"Must have admin rights."}"#,
                    "gh: Must have admin rights. (HTTP 403)",
                ),
                Kind::Forbidden,
                "admin rights",
            ),
            (exit("", "gh: (HTTP 429)"), Kind::Forbidden, "rate limit"),
            (
                exit("", "gh: Not Found (HTTP 404)"),
                Kind::Forbidden,
                "not found",
            ),
            (
                exit("", "gh: Internal Server Error (HTTP 502)"),
                Kind::Forbidden,
                "did not answer",
            ),
            (exit("", "gh: something went sideways"), Kind::Forbidden, ""),
            (
                RunOutput {
                    stdout: b"[]".to_vec(),
                    ..RunOutput::default()
                },
                Kind::Ok,
                "",
            ),
        ];
        for (out, kind, reason) in answered {
            let status = classify("github.com", Ok(&out), false);
            assert_eq!(status.kind, kind, "{status:?}");
            assert!(
                status
                    .reason
                    .to_lowercase()
                    .contains(&reason.to_lowercase()),
                "{status:?}"
            );
        }
        let failed = [
            (
                RunError::Start(io::Error::other("permission denied")),
                "could not be started",
            ),
            (RunError::Timeout, "did not respond"),
        ];
        for (error, reason) in failed {
            let status = classify("github.com", Err(&error), false);
            assert_eq!(status.kind, Kind::NotFound);
            assert!(status.reason.contains(reason), "{status:?}");
        }
        let status = classify("github.com", Err(&RunError::Cancelled), true);
        assert_eq!(status.kind, Kind::NotFound);
    }

    #[test]
    fn only_a_rate_limit_arms_the_breaker() {
        let limited = classify("h", Ok(&exit("", "gh: (HTTP 429)")), false);
        assert!(limited.rate_limited);
        assert!(!gone("h").rate_limited && gone("h").gone);
        let unauthenticated = classify("h", Ok(&exit("", "gh: rate limit (HTTP 401)")), false);
        assert!(!unauthenticated.rate_limited);
    }

    #[test]
    fn the_http_status_comes_from_the_trailer() {
        assert_eq!(http_status("gh: Bad credentials (HTTP 401)"), Some(401));
        assert_eq!(http_status("no status here"), None);
    }
}
