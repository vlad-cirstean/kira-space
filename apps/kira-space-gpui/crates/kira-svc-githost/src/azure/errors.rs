//! The one place an `az` exit or stderr line becomes a [`Status`].

use kira_process::probe::timeout_reason;

use super::remote::HOST;
use super::runner::Failed;
use crate::{Kind, Status};

pub(super) const REASON_EXTENSION: &str = "run `az extension add --name azure-devops`";
pub(super) const REASON_DEFAULTS: &str = "set a default organization: `az devops configure --defaults organization=https://dev.azure.com/<org>`";
const REASON_THROTTLED: &str = "Azure DevOps throttled the request — try again later";
const REASON_DENIED: &str = "your account lacks permission";
pub(super) const REASON_UNREADABLE: &str = "Azure DevOps returned an unreadable response";

pub(super) fn status(org: &str, kind: Kind, reason: impl Into<String>) -> Status {
    Status {
        site: org.to_owned(),
        ..Status::new(kind, HOST, reason)
    }
}

/// A repository Azure DevOps hides from the viewer.
fn gone(org: &str) -> Status {
    Status {
        gone: true,
        ..status(org, Kind::Forbidden, "not found, or you cannot see it")
    }
}

/// A bare HTTP status, not digits inside an id such as `TF401027`.
fn has_code(text: &str, code: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit() || c.is_ascii_lowercase());
    text.match_indices(code).any(|(at, _)| {
        !word(text[..at].chars().next_back()) && !word(text[at + code.len()..].chars().next())
    })
}

/// `write` marks a call that may have taken effect although no answer came.
pub(super) fn classify(org: &str, failed: &Failed, write: bool) -> Status {
    let (code, stderr) = match failed {
        Failed::Cancelled => return status(org, Kind::NotFound, "cancelled"),
        Failed::Timeout(after) if write => {
            let reason = format!(
                "az did not respond within {}s. The request may have been recorded; open the PR to check before trying again",
                after.as_secs()
            );
            return status(org, Kind::NotFound, reason);
        }
        Failed::Timeout(after) => {
            return status(org, Kind::NotFound, timeout_reason("az", *after));
        }
        Failed::TooLarge => {
            let reason = "Azure DevOps' response was too large to read";
            return status(org, Kind::Forbidden, reason);
        }
        Failed::Start(error) => {
            let reason = format!("az could not be started: {error}");
            return status(org, Kind::NotFound, reason);
        }
        Failed::Exit { code, stderr } => (*code, stderr.as_str()),
    };
    let line = stderr.trim();
    let line = line.strip_prefix("ERROR:").unwrap_or(line).trim();
    let lower = stderr.to_lowercase();
    let any = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let signed_out = [
        "before you can run azure devops commands",
        "please run 'az login'",
        "tf400813",
        "aadsts",
    ];
    if any(&signed_out) || has_code(&lower, "401") {
        let reason = format!(
            "Sign in with `az login`, or `az devops login --organization {org}` with a PAT"
        );
        status(org, Kind::Unauthenticated, reason)
    } else if any(&["'repos' is misspelled", "'devops' is misspelled"])
        || (lower.contains("extension") && lower.contains("not installed"))
    {
        status(org, Kind::NotFound, REASON_EXTENSION)
    } else if any(&["tf400733", "exceeding usage", "too many requests"]) || has_code(&lower, "429")
    {
        Status {
            rate_limited: true,
            ..status(org, Kind::Forbidden, REASON_THROTTLED)
        }
    } else if any(&[
        "tf401180",
        "tf401019",
        "tf200016",
        "does not exist",
        "could not be found",
    ]) || has_code(&lower, "404")
    {
        gone(org)
    } else if any(&["tf401027", "permission"]) || has_code(&lower, "403") {
        status(org, Kind::Forbidden, REASON_DENIED)
    } else if line.is_empty() {
        status(org, Kind::Forbidden, format!("az exited with code {code}"))
    } else {
        status(org, Kind::Forbidden, line)
    }
}
