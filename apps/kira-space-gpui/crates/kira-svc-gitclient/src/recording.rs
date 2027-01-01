//! What the operation log records of a git run: a step of the operation it is part of, else a
//! record of its own.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::sync::Arc;

use kira_service::{BoxFuture, Ctx};
use kira_svc_oplog::{Log, Meta, Op, StepRef, redact_argv, render_command, status, stderr_tail};

use crate::errors::{ErrorKind, RunError};
use crate::run::{Call, End, Input, Output, Process, Runner, Spec};

/// `inner` with every run in the operation log. A process that takes input is not recorded: a
/// `cat-file` pair serves many requests and would read "running" for hours.
pub struct RecordingRunner {
    inner: Arc<dyn Runner>,
    log: Log,
}

impl RecordingRunner {
    pub fn new(inner: Arc<dyn Runner>, log: Log) -> Self {
        Self { inner, log }
    }

    fn open(&self, call: &Call, spec: &Spec) -> Entry {
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let argv = redact_argv(&args);
        let step = call
            .op
            .clone()
            .and_then(|op| op.begin_step_shared(&argv, spec.read_only));
        let kind = match step {
            Some(step) => Kind::Step(step),
            None => Kind::Own(self.start_record(call, spec, &argv)),
        };
        Entry {
            streaming: false,
            ctx: call.ctx.clone(),
            ok_exits: spec.ok_exits.clone(),
            kind: Some(kind),
        }
    }

    fn start_record(&self, call: &Call, spec: &Spec, argv: &[String]) -> Op {
        let origin = call.origin.clone().unwrap_or_default();
        let dir = spec.dir.as_deref();
        let text = |path: Option<&OsStr>| {
            path.map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let op = self.log.start(
            &origin,
            Meta {
                kind: subcommand(&spec.args),
                repo_root: text(dir.map(Path::as_os_str)),
                repo_name: text(dir.and_then(Path::file_name)),
                background: origin.background || spec.read_only,
                ..Meta::default()
            },
        );
        op.set_command(&render_command(argv));
        op
    }
}

/// The git subcommand: the first argument that is no option or option value.
fn subcommand(args: &[OsString]) -> String {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        if matches!(&*arg, "-c" | "-C" | "--git-dir" | "--work-tree") {
            args.next();
        } else if !arg.starts_with('-') {
            return arg.into_owned();
        }
    }
    "git".to_owned()
}

enum Kind {
    Step(StepRef),
    Own(Op),
}

/// One open record. It ends once. Dropped open, it was cancelled, unless it streams: a reader may
/// stop early.
struct Entry {
    streaming: bool,
    ctx: Ctx,
    ok_exits: Vec<i32>,
    kind: Option<Kind>,
}

impl Entry {
    /// A run that never answered: it did not start, or could not be waited.
    fn failed(&mut self, error: &RunError) {
        let outcome = if self.ctx.is_cancelled() || error.kind == ErrorKind::Cancelled {
            status::CANCELLED
        } else {
            status::ERROR
        };
        let text = error
            .cause
            .as_ref()
            .map_or_else(|| error.to_string(), ToString::to_string);
        match self.kind.take() {
            Some(Kind::Step(step)) => step.end(outcome, None, &text),
            Some(Kind::Own(op)) => op.finish(outcome, &text),
            None => {}
        }
    }

    fn settle(&mut self, result: &Result<Output, RunError>) {
        let output = match result {
            Ok(output) => output,
            Err(error) => return self.failed(error),
        };
        let stderr = String::from_utf8_lossy(&output.stderr);
        let (outcome, stderr) = if self.ctx.is_cancelled() {
            (status::CANCELLED, "")
        } else if output.code == 0 || self.ok_exits.contains(&output.code) {
            (status::OK, "")
        } else {
            (status::ERROR, &*stderr)
        };
        self.end(outcome, Some(i64::from(output.code)), stderr);
    }

    /// A streaming reader stopped early.
    fn closed(&mut self) {
        let outcome = if self.ctx.is_cancelled() {
            status::CANCELLED
        } else {
            status::OK
        };
        self.end(outcome, None, "");
    }

    fn end(&mut self, outcome: &str, code: Option<i64>, stderr: &str) {
        match self.kind.take() {
            Some(Kind::Step(step)) => step.end(outcome, code, stderr),
            Some(Kind::Own(op)) => {
                let mut text = String::new();
                if outcome == status::ERROR {
                    if let Some(code) = code {
                        text = format!("exit {code}");
                    }
                    let stderr = stderr.trim();
                    if !stderr.is_empty() {
                        if !text.is_empty() {
                            text.push_str("\n\n");
                        }
                        text.push_str(&stderr_tail(stderr));
                    }
                }
                op.finish(outcome, &text);
            }
            None => {}
        }
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if self.streaming {
            self.closed();
        } else {
            self.end(status::CANCELLED, None, "");
        }
    }
}

struct Recorded {
    end: Box<dyn End>,
    entry: Entry,
}

impl End for Recorded {
    fn wait(&mut self) -> BoxFuture<'_, Result<Output, RunError>> {
        Box::pin(async {
            let result = self.end.wait().await;
            self.entry.settle(&result);
            result
        })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async {
            self.end.close().await;
            self.entry.closed();
        })
    }
}

impl Runner for RecordingRunner {
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        Box::pin(async move {
            let mut entry = self.open(call, &spec);
            let result = self.inner.run(call, git, spec).await;
            entry.settle(&result);
            result
        })
    }

    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        if input == Input::Piped {
            return self.inner.start(call, git, spec, input);
        }
        Box::pin(async move {
            let mut entry = self.open(call, &spec);
            match self.inner.start(call, git, spec, input).await {
                Ok(process) => {
                    entry.streaming = true;
                    Ok(process.map_end(|end| Box::new(Recorded { end, entry })))
                }
                Err(error) => {
                    entry.failed(&error);
                    Err(error)
                }
            }
        })
    }
}
