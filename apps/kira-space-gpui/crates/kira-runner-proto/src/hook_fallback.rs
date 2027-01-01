//! The hook events that wait for the desktop, and what lets them go on without it. The daemon
//! answers it when no reply comes in time; a desktop with no answer replies with it at once.

use serde::Deserialize;

/// The answer that adds nothing: for a permission request the agent's normal prompt follows. The
/// desktop only ever answers allow, never deny.
pub const FALLBACK_BODY: &[u8] = b"{}";

const DECISION_EVENTS: [&str; 3] = ["Stop", "SessionStart", "PermissionRequest"];

pub fn is_decision_event(name: &str) -> bool {
    DECISION_EVENTS.contains(&name)
}

/// The `hook_event_name` of a hook body, empty when it names none. `None` when the body is
/// neither a JSON object nor `null`, or the name is no text.
pub fn event_name(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Head {
        hook_event_name: Option<String>,
    }

    // A derived struct would also take an array.
    if body.trim_ascii_start().starts_with(b"[") {
        return None;
    }
    let head: Option<Head> = serde_json::from_slice(body).ok()?;
    Some(
        head.and_then(|head| head.hook_event_name)
            .unwrap_or_default(),
    )
}

/// The body that lets a hook that waits for a decision proceed; `None` for any other hook body.
pub fn decision_fallback(body: &[u8]) -> Option<&'static [u8]> {
    is_decision_event(&event_name(body)?).then_some(FALLBACK_BODY)
}
