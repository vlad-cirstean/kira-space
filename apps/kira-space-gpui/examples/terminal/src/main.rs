//! GPUI terminal spike: `alacritty_terminal` for the model, one custom element for the drawing.
//!
//! `terminal [--scrollback N] [--agent] [--cwd DIR] [--env K=V].. [--replay FILE] [-- PROG ARGS..]`

mod keys;
mod palette;
mod session;
mod source;
mod view;

use std::path::PathBuf;

use gpui::{App, AppContext as _};

use crate::source::{Command, Source};

/// Scrollback limits of the web renderer, `terminalRenderer.ts`.
const AGENT_SCROLLBACK: usize = 1_000;
const DEFAULT_SCROLLBACK: usize = 5_000;

struct Args {
    scrollback: usize,
    replay: Option<PathBuf>,
    command: Command,
}

fn usage(message: &str) -> ! {
    eprintln!("terminal: {message}");
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut args = Args {
        scrollback: DEFAULT_SCROLLBACK,
        replay: None,
        command: Command::default(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().unwrap_or_else(|| usage("missing value"));
        match arg.as_str() {
            "--scrollback" => {
                args.scrollback = value().parse().unwrap_or_else(|_| usage("bad scrollback"))
            }
            "--agent" => args.scrollback = AGENT_SCROLLBACK,
            "--cwd" => args.command.cwd = Some(value().into()),
            "--replay" => args.replay = Some(value().into()),
            "--env" => {
                let pair = value();
                let (k, v) = pair
                    .split_once('=')
                    .unwrap_or_else(|| usage("--env wants K=V"));
                args.command.env.insert(k.to_owned(), v.to_owned());
            }
            "--" => {
                args.command.program = it.next();
                args.command.args = it.by_ref().collect();
            }
            other => usage(&format!("unknown argument {other}")),
        }
    }
    args
}

fn main() {
    let args = parse_args();
    harness::run("kira terminal", move |window, cx: &mut App| {
        view::bind_keys(cx);
        let source = match &args.replay {
            Some(path) => Source::replay(path),
            None => Source::pty(args.command),
        }
        .unwrap_or_else(|e| usage(&format!("cannot start: {e:#}")));
        cx.new(|cx| view::TerminalView::new(source, args.scrollback, window, cx))
    });
}
