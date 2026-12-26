//! The in-process GPUI host of the UI specs: a view in a test window, driven by JSON lines. The
//! protocol is in `docs/architecture/gpui-testing.md`.

mod app;
mod cx;
mod faults;
mod protocol;
#[cfg(target_os = "linux")]
mod real;
mod shaped;
mod tree;
mod views;

use std::io::{BufRead as _, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use gpui_kit_assets as _;
use gpui_platform as _;
use serde_json::Value;

use crate::app::ViewContext;
use crate::protocol::{Command, Error, ErrorKind, Reply};

struct Host {
    blank: bool,
    context: Option<ViewContext>,
}

impl Host {
    fn command(&mut self, command: Command, reply: &mut Reply) -> Result<(), Error> {
        let outcome = match command {
            Command::Open(open) => {
                if let Some(old) = self.context.take() {
                    old.close(&mut Reply::default());
                }
                let mut context = ViewContext::open(open, self.blank)?;
                let settled = context.settle();
                self.context = Some(context);
                settled
            }
            Command::Close => {
                let context = self.context.take().ok_or_else(no_context)?;
                reply.result = Some(context.close(reply));
                return Ok(());
            }
            command => {
                let context = self.context.as_mut().ok_or_else(no_context)?;
                context.take_redrawn();
                let began = Instant::now();
                let settled = context.run(command).and_then(|result| {
                    reply.result = result;
                    context.settle()
                });
                let busy = began.elapsed().saturating_sub(context.take_redrawn());
                reply.busy_ms = Some(busy.as_secs_f64() * 1e3);
                settled
            }
        };
        match self.context.as_mut() {
            Some(context) => outcome.and(context.report(reply)),
            None => outcome,
        }
    }

    fn answer(&mut self, line: &str) -> Reply {
        let mut reply = Reply::default();
        let outcome = match serde_json::from_str::<Value>(line) {
            Ok(request) => {
                reply.id = request["id"].clone();
                serde_json::from_value::<Command>(request)
                    .map_err(|error| Error::bad(error.to_string()))
            }
            Err(error) => Err(Error::bad(format!("bad JSON: {error}"))),
        };
        let outcome = outcome.and_then(|command| {
            catch_unwind(AssertUnwindSafe(|| self.command(command, &mut reply))).unwrap_or_else(
                |_| {
                    // Its state is unknown, and dropping it could panic again.
                    std::mem::forget(self.context.take());
                    Err(Error::new(ErrorKind::Panic, "the app panicked"))
                },
            )
        });
        reply.error = outcome.err();
        reply.errors.extend(faults::take());
        reply
    }
}

fn no_context() -> Error {
    Error::new(ErrorKind::Closed, "no view is open")
}

fn usage() -> ! {
    eprintln!("usage: kira-testhost [--blank | --window --backend PATH]");
    std::process::exit(2);
}

fn main() -> ExitCode {
    let mut blank = false;
    let mut window = false;
    let mut backend = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--blank") => blank = true,
            Some("--window") => window = true,
            Some("--backend") => backend = args.next().map(PathBuf::from),
            _ => usage(),
        }
    }
    if window {
        #[cfg(target_os = "linux")]
        match backend {
            Some(backend) if !blank => return real::run(backend),
            _ => usage(),
        }
        #[cfg(not(target_os = "linux"))]
        {
            eprintln!("kira-testhost: --window is X11 only");
            return ExitCode::from(2);
        }
    }
    // The `grid` example marks through the harness hook, which this turns on.
    // SAFETY: no other thread runs yet.
    unsafe { std::env::set_var("KIRA_POC_HOOK", "1") };
    faults::install();
    let mut host = Host {
        blank,
        context: None,
    };
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let reply = host.answer(&line);
        if let Err(error) = write_reply(&reply) {
            eprintln!("kira-testhost: {error}");
            break;
        }
    }
    // The context dies with the process; `close` is what checks it.
    std::mem::forget(host);
    ExitCode::SUCCESS
}

/// One reply, one line.
fn write_reply(reply: &Reply) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, reply)
        .map_err(std::io::Error::from)
        .and_then(|()| writeln!(out))
        .and_then(|()| out.flush())
}
