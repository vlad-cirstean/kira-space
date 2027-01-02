//! The tool that ends a run.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(crate) const DONE: &str = "done";
pub(crate) const FAILED: &str = "failed";
pub(crate) const NEEDS_INPUT: &str = "needs_input";
/// `step.finish` alone takes it: a step left out.
pub(crate) const SKIPPED: &str = "skipped";

/// The values `finish_step`'s status takes.
pub(crate) const STATUSES: [&str; 3] = [DONE, FAILED, NEEDS_INPUT];

const MAX_REASON_BYTES: usize = 1 << 10;

/// One finish of a run. A run row holds it in these field names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Finish {
    pub status: String,
    pub reason: String,
    /// The one-line result of a finished run.
    pub summary: String,
}

/// Takes the finish of the run `run_id`.
pub type OnFinish = Box<dyn Fn(&str, Finish) + Send + Sync>;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FinishArgs {
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) reason: String,
}

/// The finish of `args`, or why the agent must call again.
pub(crate) fn check(args: FinishArgs) -> Result<Finish, String> {
    let FinishArgs { status, reason } = args;
    if !STATUSES.contains(&status.as_str()) {
        return Err(format!("status must be one of: {}", STATUSES.join(", ")));
    }
    if status == NEEDS_INPUT && reason.trim().is_empty() {
        return Err(format!("reason is required when status is {status:?}."));
    }
    if reason.len() > MAX_REASON_BYTES {
        return Err(format!(
            "reason is too long: at most {MAX_REASON_BYTES} bytes"
        ));
    }
    let summary = if status == DONE {
        reason.trim().to_owned()
    } else {
        String::new()
    };
    Ok(Finish {
        status,
        reason,
        summary,
    })
}
