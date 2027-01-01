//! `list`: one line per running session of every running daemon under a home. Never starts one.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use jiff::SignedDuration;
use jiff::fmt::friendly::{Designator, Spacing, SpanPrinter};
use kira_base::clock::{Clock as _, SystemClock};
use kira_runner_client::{Conn, Launcher, Options, visit};
use kira_runner_proto::message::SessionInfo;
use tokio_util::sync::CancellationToken;

use crate::{FAILED, complain, home, say};

/// For the dial, and then for the answer.
pub(crate) const ANSWER: Duration = Duration::from_secs(5);

/// The daemons of `home`, or of the default one, and the options to call them with.
pub(crate) fn daemons(home: Option<PathBuf>) -> io::Result<(Launcher, Options)> {
    let home = match home {
        Some(home) => home,
        None => home::runner_home()?,
    };
    let options = Options {
        kira_version: "cli".to_owned(),
        ..Options::default()
    };
    // Only its folder listing is used: nothing is installed or started.
    let launcher = Launcher {
        home,
        version: String::new(),
        source: PathBuf::new(),
        options: options.clone(),
    };
    Ok((launcher, options))
}

pub(crate) async fn run(home: Option<PathBuf>) -> u8 {
    let (launcher, options) = match daemons(home) {
        Ok(found) => found,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            return FAILED;
        }
    };
    let running = match launcher.running() {
        Ok(running) => running,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            return FAILED;
        }
    };
    let cancel = CancellationToken::new();
    let mut code = 0;
    for daemon in running {
        let list = async |conn: Conn| conn.list().await;
        let options = options.clone();
        match visit(&cancel, &daemon.dir, options, ANSWER, ANSWER, list).await {
            Ok(sessions) => {
                let now = SystemClock.now().timestamp().as_millisecond();
                for session in sessions.iter().filter(|session| session.running) {
                    say(&mut io::stdout(), line(&daemon.version, session, now));
                }
            }
            Err(error) => {
                complain(format_args!("{}: {error}", daemon.version));
                code = FAILED;
            }
        }
    }
    code
}

/// `<version> <session> <kind|other> <owner> pid <pid> up <duration>`.
fn line(version: &str, session: &SessionInfo, now_ms: i64) -> String {
    let or = |text: &str, none: &'static str| match text {
        "" => none.to_owned(),
        text => text.to_owned(),
    };
    let seconds = match session.start_ms {
        started if started > 0 => (now_ms - started).max(0) / 1000,
        _ => 0,
    };
    let up = SpanPrinter::new()
        .spacing(Spacing::None)
        .designator(Designator::Compact)
        .duration_to_string(&SignedDuration::from_secs(seconds));
    format!(
        "{version} {} {} {} pid {} up {up}",
        session.session,
        or(&session.tag.kind, "other"),
        or(&session.tag.owner, "-"),
        session.pid,
    )
}
