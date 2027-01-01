//! Device owner authentication: the Touch ID, watch or password sheet of macOS. Elsewhere there is
//! none. Both calls block, so never call them on the main thread.

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Granted,
    /// The person dismissed the sheet or failed it, or it failed for another reason.
    Cancelled,
    /// The system has nothing to ask with.
    Unavailable,
    TimedOut,
}

/// Whether the system can ask. Shows nothing.
pub fn available() -> bool {
    platform::available()
}

/// Shows the sheet with `reason` and waits for its answer, at most `limit`.
pub fn evaluate(reason: &str, limit: Duration) -> Answer {
    platform::evaluate(reason, limit)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{CString, c_char, c_double, c_int, c_long};
    use std::time::Duration;

    use super::Answer;

    unsafe extern "C" {
        fn kira_auth_available() -> c_int;
        fn kira_auth_evaluate(
            reason: *const c_char,
            limit_seconds: c_double,
            failed: *mut c_long,
        ) -> c_int;
    }

    pub(super) fn available() -> bool {
        // SAFETY: takes nothing and only reads.
        unsafe { kira_auth_available() != 0 }
    }

    pub(super) fn evaluate(reason: &str, limit: Duration) -> Answer {
        let Ok(reason) = CString::new(reason.replace('\0', " ")) else {
            return Answer::Unavailable;
        };
        let mut failed: c_long = 0;
        // SAFETY: the text is NUL-terminated, and it and `failed` live through the call, which
        // keeps no pointer.
        let answer =
            unsafe { kira_auth_evaluate(reason.as_ptr(), limit.as_secs_f64(), &raw mut failed) };
        if failed != 0 {
            tracing::info!(
                scope = "localauth",
                code = failed,
                "local authentication not granted"
            );
        }
        match answer {
            0 => Answer::Granted,
            1 => Answer::Cancelled,
            3 => Answer::TimedOut,
            _ => Answer::Unavailable,
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::time::Duration;

    use super::Answer;

    pub(super) fn available() -> bool {
        false
    }

    pub(super) fn evaluate(_: &str, _: Duration) -> Answer {
        Answer::Unavailable
    }
}
