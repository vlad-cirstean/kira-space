//! Device owner authentication, by the rules of the Go `localauth` package.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAPolicy};

pub const TIMEOUT: Duration = Duration::from_secs(120);

/// The codes are `LAError` values.
#[derive(Debug)]
pub enum Outcome {
    Granted,
    Cancelled(isize),
    Unavailable(isize),
    TimedOut,
}

fn context() -> Retained<LAContext> {
    // SAFETY: a plain `new`.
    unsafe { LAContext::new() }
}

/// Whether a prompt can be asked for at all. Starts none.
pub fn can_evaluate() -> Result<(), isize> {
    // SAFETY: the policy is one of the framework's own values.
    unsafe { context().canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthentication) }
        .map_err(|e| e.code())
}

/// Shows the system sheet and waits. Blocks, so call it off the main thread.
pub fn evaluate(reason: &str) -> Outcome {
    if let Err(code) = can_evaluate() {
        return Outcome::Unavailable(code);
    }
    let context = context();
    let (send, answer) = mpsc::channel();
    let reply = RcBlock::new(move |success: Bool, error: *mut NSError| {
        // SAFETY: the framework passes nil or a valid error.
        let code = unsafe { error.as_ref() }.map_or(0, |e| e.code());
        let _ = send.send((success.as_bool(), code));
    });
    // SAFETY: the reply block is sendable, it holds only a channel end.
    unsafe {
        context.evaluatePolicy_localizedReason_reply(
            LAPolicy::DeviceOwnerAuthentication,
            &NSString::from_str(reason),
            &reply,
        );
    }
    match answer.recv_timeout(TIMEOUT) {
        Ok((true, _)) => Outcome::Granted,
        Ok((false, code)) => Outcome::Cancelled(code),
        Err(_) => {
            // SAFETY: takes the sheet down; allowed at any time.
            unsafe { context.invalidate() };
            Outcome::TimedOut
        }
    }
}
