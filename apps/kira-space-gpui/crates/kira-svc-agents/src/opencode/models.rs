//! The `provider/model` ids `opencode models` prints. They depend on the user's logins, so they
//! are listed, never written here.

use std::time::Duration;

/// How long a non-empty list is trusted.
pub(super) const TTL: Duration = Duration::from_secs(5 * 60);

/// Keeps the `provider/model` lines.
pub(super) fn parse_models(out: &str) -> Vec<String> {
    out.split('\n')
        .map(str::trim)
        .filter(|line| line.contains('/') && !line.contains([' ', '\t']))
        .map(str::to_owned)
        .collect()
}
