//! `kira-terminal`'s `TerminalView` under a flood of output from the backend's event channel.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui::{App, BackgroundExecutor, Entity};
use kira_backend::fake::Fake;
use kira_core::terminals::{Launch, TerminalStore};
use kira_terminal::TerminalView;
use kira_wire::bridge::{
    TERMINAL_SERVICE_CLOSE, TERMINAL_SERVICE_DEFAULT_CWD, TERMINAL_SERVICE_OPEN,
    TERMINAL_SERVICE_RESIZE,
};
use kira_wire::channels::TERMINAL_DATA;
use kira_wire::terminal::{DefaultCwdResult, Event, OpenResult};

use crate::env::{self, Args};
use crate::sample::{self, Heartbeat, emit, ms};

const TAB: &str = "bench-terminal";
const TOTAL: usize = 50 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;
/// One chunk per this: about the 32 MB/s a shell printing a file reaches through the backend.
const PACE: Duration = Duration::from_millis(2);

/// Coloured lines of text, as one chunk.
fn chunk() -> String {
    let mut out = String::with_capacity(CHUNK + 128);
    let mut line = 0;
    while out.len() < CHUNK {
        out.push_str(&format!(
            "{line:>8} \x1b[32mINFO\x1b[0m request served in \x1b[1;33m{}ms\x1b[0m by worker {}\r\n",
            line % 97,
            line % 8,
        ));
        line += 1;
    }
    out
}

/// Sends `TOTAL` bytes and returns the stream's end offset.
fn flood(fake: &Arc<Fake>, clock: &BackgroundExecutor) -> Result<i64> {
    let chunk = chunk();
    let data = STANDARD.encode(&chunk);
    let mut end = 0;
    let mut next = clock.now();
    while (end as usize) < TOTAL {
        end += chunk.len() as i64;
        let event = Event {
            terminal_id: TAB.into(),
            data: data.clone(),
            end,
            ..Event::default()
        };
        fake.publish(TERMINAL_DATA, &event).context("an event")?;
        next += PACE;
        std::thread::sleep(next.saturating_duration_since(clock.now()));
    }
    Ok(end)
}

/// A backend that answers what a terminal asks before its first output.
pub(super) fn fake_shell(cx: &mut App) -> Arc<Fake> {
    let fake = env::fake_backend(cx);
    fake.on(TERMINAL_SERVICE_DEFAULT_CWD, |_| {
        Ok(DefaultCwdResult { path: "/".into() })
    });
    fake.on(TERMINAL_SERVICE_OPEN, |_| {
        Ok(OpenResult { shell: "sh".into() })
    });
    fake.on(TERMINAL_SERVICE_RESIZE, |_| Ok(()));
    fake.on(TERMINAL_SERVICE_CLOSE, |_| Ok(()));
    fake
}

/// The view of a new terminal tab.
pub(super) fn view(tab_id: &str, cx: &mut App) -> Entity<TerminalView> {
    let view = TerminalView::new(tab_id.to_owned(), cx);
    view.update(cx, |view, _| {
        view.set_launch(Launch {
            tab_id: tab_id.into(),
            code_repo_id: "bench".into(),
            cwd: "/".into(),
            window_key: "bench".into(),
            ..Launch::default()
        });
    });
    view
}

pub(super) fn run(args: Args) {
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let fake = cx.update(fake_shell);
        let window = env::open_window(cx, |_, cx| view(TAB, cx).into()).await?;
        if args.idle {
            return sample::idle("terminal", window, cx).await;
        }
        sample::settle(cx).await?;
        let before = sample::rss_mib();
        let store = cx.update(TerminalStore::shared);
        assert!(
            cx.update(|cx| store.read(cx).terminals.has_sink(TAB)),
            "the terminal did not attach"
        );

        let beat = Heartbeat::start(cx);
        let begun = sample::now(cx);
        let sent = {
            let fake = fake.clone();
            let clock = cx.background_executor().clone();
            cx.background_executor().spawn(async move {
                let end = flood(&fake, &clock);
                (end, clock.now())
            })
        };
        let (end, last_sent) = sent.await;
        let end = end?;
        while !cx.update(|cx| store.read(cx).terminals.routed_reached(TAB, end)) {
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
        }
        sample::next_frame(window, cx).await?;
        sample::next_frame(window, cx).await?;
        let case = "50 MB output";
        emit("terminal", case, "largest_gap_ms", ms(beat.worst()));
        emit(
            "terminal",
            case,
            "drain_after_end_ms",
            ms(last_sent.elapsed()),
        );
        emit("terminal", case, "total_ms", ms(begun.elapsed()));
        emit(
            "terminal",
            case,
            "rss_growth_mib",
            sample::rss_mib() - before,
        );
        emit("terminal", case, "rss_mib", sample::rss_mib());
        Ok(())
    });
}
