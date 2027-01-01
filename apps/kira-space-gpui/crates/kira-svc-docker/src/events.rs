//! What an engine event means for the app.

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::Value;

/// Changes go out this long after the first event of a burst.
pub const WINDOW: Duration = Duration::from_millis(250);

pub const KINDS: [&str; 4] = ["container", "image", "network", "volume"];

/// Fire constantly while a terminal or log view is open, changing nothing listed.
fn noisy(action: &str) -> bool {
    action.starts_with("exec_")
        || matches!(
            action,
            "attach" | "detach" | "resize" | "top" | "copy" | "export"
        )
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: &'static str,
    /// A container started, died or was removed, which restore tracks.
    pub kicks_restore: bool,
}

/// `None` for a noisy action and for a type no list shows.
pub fn change_of(event: &Value) -> Option<Change> {
    let kind = event.get("Type")?.as_str()?;
    let kind = KINDS.into_iter().find(|known| *known == kind)?;
    let action = event
        .get("Action")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if noisy(action) {
        return None;
    }
    Some(Change {
        kind,
        kicks_restore: kind == "container" && matches!(action, "start" | "die" | "destroy"),
    })
}

/// The kinds changed since the last emit, sorted.
#[derive(Debug, Default)]
pub struct Pending(BTreeSet<&'static str>);

impl Pending {
    /// True for the first change of a window, which starts the clock.
    pub fn add(&mut self, kind: &'static str) -> bool {
        let first = self.0.is_empty();
        self.0.insert(kind);
        first
    }

    pub fn take(&mut self) -> Option<Vec<String>> {
        let kinds = std::mem::take(&mut self.0);
        (!kinds.is_empty()).then(|| kinds.into_iter().map(str::to_owned).collect())
    }
}
