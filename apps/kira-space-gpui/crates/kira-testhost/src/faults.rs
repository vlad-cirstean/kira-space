//! What went wrong in the app since the last reply: logged errors and panics.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Fault {
    pub(crate) kind: &'static str,
    pub(crate) message: String,
}

static FAULTS: Mutex<Vec<Fault>> = Mutex::new(Vec::new());

fn faults() -> MutexGuard<'static, Vec<Fault>> {
    FAULTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn take() -> Vec<Fault> {
    std::mem::take(&mut *faults())
}

/// Puts back faults taken aside over work that panics on purpose.
pub(crate) fn restore(taken: Vec<Fault>) {
    *faults() = taken;
}

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = format!("{}: {}", record.target(), record.args());
        eprintln!("{}: {message}", record.level());
        // The pictures' renderer probes GL beside Vulkan; a machine without it is no app fault.
        if record.level() == log::Level::Error && !record.target().starts_with("wgpu_hal::gles") {
            faults().push(Fault {
                kind: "log",
                message,
            });
        }
    }

    fn flush(&self) {}
}

/// Collects error logs and panic messages from now on.
pub(crate) fn install() {
    if log::set_logger(&Logger).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        print(info);
        faults().push(Fault {
            kind: "panic",
            message: info.to_string(),
        });
    }));
}
