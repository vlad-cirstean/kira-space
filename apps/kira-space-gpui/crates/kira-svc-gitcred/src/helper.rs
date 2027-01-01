//! The askpass client git or ssh runs. Plain blocking code: no runtime, log or home.

use std::ffi::OsString;
use std::io::{self, Read as _, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use kira_base::clock::{Clock as _, SystemClock};
use zeroize::Zeroizing;

use crate::broker::DEFAULT_TIMEOUT;
use crate::wire::{self, Ask, Reply};

/// Runs the helper over `args` (git's prompt first) and answers the exit code. Every failure is a
/// silent 1; a success writes the answer to `out` and nothing else.
pub fn run_helper(
    args: &[OsString],
    var: impl Fn(&str) -> Option<OsString>,
    out: &mut dyn Write,
) -> u8 {
    // OpenSSH's `none` is a notice (a security key to touch), `confirm` a yes or no.
    let kind = var("SSH_ASKPASS_PROMPT");
    let confirm = match kind.as_ref().and_then(|kind| kind.to_str()) {
        Some("none") => return 0,
        Some("confirm") => true,
        _ => false,
    };
    let Some(prompt) = args.first() else { return 1 };
    let Some(reply) = exchange(&var, prompt.to_string_lossy().into_owned(), confirm) else {
        return 1;
    };
    // A confirm is answered by the exit code alone.
    if !confirm && writeln!(out, "{}", reply.as_str()).is_err() {
        return 1;
    }
    0
}

/// The answer; `None` for a refusal or any transport failure.
fn exchange(
    var: &impl Fn(&str) -> Option<OsString>,
    prompt: String,
    confirm: bool,
) -> Option<Zeroizing<String>> {
    let text = |name: &str| {
        var(name)?
            .into_string()
            .ok()
            .filter(|value| !value.is_empty())
    };
    let path = var(wire::SOCKET).filter(|path| !path.is_empty())?;
    let ask = Ask {
        token: text(wire::TOKEN)?,
        op_id: text(wire::OP_ID)?,
        prompt,
        confirm,
    };
    let timeout = text(wire::TIMEOUT_MS)
        .and_then(|ms| ms.parse().ok())
        .filter(|ms| *ms > 0)
        .map_or(DEFAULT_TIMEOUT, Duration::from_millis);
    let ends = SystemClock.instant().checked_add(timeout)?;

    let mut stream = UnixStream::connect(path).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    let mut request = serde_json::to_vec(&ask).ok()?;
    request.push(b'\n');
    stream.write_all(&request).ok()?;

    let line = read_line(&mut stream, ends)?;
    let reply: Reply<'_> = serde_json::from_slice(&line).ok()?;
    reply.ok.then(|| Zeroizing::new(reply.answer.into_owned()))
}

fn read_line(stream: &mut UnixStream, ends: Instant) -> Option<Zeroizing<Vec<u8>>> {
    let mut line = Zeroizing::new(Vec::with_capacity(4096));
    let mut chunk = Zeroizing::new([0u8; 4096]);
    while line.last() != Some(&b'\n') {
        let left = ends.checked_duration_since(SystemClock.instant())?;
        // A zero timeout is refused by the socket, which ends the wait too.
        stream.set_read_timeout(Some(left)).ok()?;
        match stream.read(&mut chunk[..]) {
            Ok(0) => return None,
            Ok(count) => line.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(line)
}
