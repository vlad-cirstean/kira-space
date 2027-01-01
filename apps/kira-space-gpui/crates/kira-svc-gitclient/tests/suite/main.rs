//! The runner, the gate, the readers and the recorder against real git and scripted processes.

// Clippy allows `expect` in test code, which a helper is only when marked.
#[cfg(test)]
mod support;

mod catfile;
mod logsession;
mod recording;
mod repo;
mod run;
#[cfg(test)]
mod watch;
