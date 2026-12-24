//! `kira-bench <subject>`: mounts a shipped view in a real window over a fake backend, drives it
//! and prints one JSON line per figure. `scripts/bench-gpui.sh` runs it; never shipped.

// A measuring run: a broken invariant aborts it.
#![allow(clippy::expect_used)]

mod env;
mod sample;
mod subjects;

use std::process::ExitCode;

const USAGE: &str = "usage: kira-bench grid [--rows N] [--cols N] | editor-small | editor-large | \
diff-split | diff-unified | terminal | graph [--rows N] [--lanes repo|busy] | log [--rows N] | \
start --backend PATH";

fn main() -> ExitCode {
    let begun = std::time::Instant::now();
    let mut argv = std::env::args().skip(1);
    let Some(subject) = argv.next() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let mut args = match env::Args::parse(argv) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("kira-bench: {error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    args.begun = Some(begun);
    if !subjects::run(&subject, args) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
