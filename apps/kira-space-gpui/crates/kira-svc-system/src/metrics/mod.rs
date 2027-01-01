//! What the app, its agents and its scripts use. Three groups, each pid in one of them.

mod groups;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::time::Instant;

use kira_base::clock::Clock;
use kira_os::procs::{Entry, Reading};
use kira_wire::metrics::{Sample, Usage};

pub use groups::{Groups, group};

/// Where the figures come from; [`System`] in the app.
pub trait Probe: Send {
    fn list(&self) -> io::Result<Vec<Entry>>;
    fn sample(&self, pid: i32) -> Option<Reading>;
}

pub struct System;

impl Probe for System {
    fn list(&self) -> io::Result<Vec<Entry>> {
        kira_os::procs::list()
    }

    fn sample(&self, pid: i32) -> Option<Reading> {
        kira_os::procs::sample(pid)
    }
}

/// Above this the figures disagree with the number of processors.
const SANITY_PERCENT: f64 = 110.0;

/// Keeps the last reading of each pid, so the CPU figure is the use since the last call, over all
/// logical processors.
pub struct Sampler {
    probe: Box<dyn Probe>,
    clock: Arc<dyn Clock>,
    own: i32,
    /// Executables counted as the app wherever their parent is: the detached runner.
    runners: Vec<String>,
    processors: usize,
    last: HashMap<i32, Reading>,
    at: Option<Instant>,
}

impl Sampler {
    pub fn new(
        probe: Box<dyn Probe>,
        clock: Arc<dyn Clock>,
        own: i32,
        runners: Vec<String>,
    ) -> Self {
        Self {
            probe,
            clock,
            own,
            runners,
            processors: std::thread::available_parallelism().map_or(1, usize::from),
            last: HashMap::new(),
            at: None,
        }
    }

    /// The first call has no CPU figure; call it once at the start and drop the answer.
    pub fn sample(&mut self, agents: &[i32], scripts: &[i32]) -> io::Result<Sample> {
        let entries = self.probe.list()?;
        let groups = group(&entries, self.own, &self.runners, agents, scripts);
        let now = self.clock.instant();
        let elapsed = self.at.map_or(0.0, |at| (now - at).as_secs_f64());
        let mut readings = HashMap::new();
        let mut usage = |pids: &[i32]| {
            let mut sum = Usage::default();
            let mut of_group = HashMap::new();
            for &pid in pids {
                // A failed reading drops the pid from both figures: a zero would read next time as
                // the CPU time of its whole life.
                if let Some(reading) = self.probe.sample(pid) {
                    sum.memory_bytes += reading.memory_bytes;
                    sum.process_count += 1;
                    of_group.insert(pid, reading);
                }
            }
            sum.cpu_percent = percent(&self.last, &of_group, elapsed, self.processors);
            readings.extend(of_group);
            sum
        };
        let (app, agents, scripts) = (
            usage(&groups.app),
            usage(&groups.agents),
            usage(&groups.scripts),
        );
        self.last = readings;
        self.at = Some(now);
        Ok(Sample {
            cpu_percent: (app.cpu_percent + agents.cpu_percent + scripts.cpu_percent).min(100.0),
            memory_bytes: app.memory_bytes + agents.memory_bytes + scripts.memory_bytes,
            logical_cpus: i64::try_from(self.processors).unwrap_or(i64::MAX),
            process_count: app.process_count + agents.process_count + scripts.process_count,
            app,
            agents,
            scripts,
        })
    }
}

/// The share of all processors used between two readings, 0 to 100. A pid counts only when both
/// readings are of one process.
fn percent(
    last: &HashMap<i32, Reading>,
    now: &HashMap<i32, Reading>,
    elapsed: f64,
    processors: usize,
) -> f64 {
    if elapsed <= 0.0 || processors == 0 {
        return 0.0;
    }
    let mut used = 0.0;
    let mut contributors = Vec::new();
    for (pid, reading) in now {
        let Some(before) = last
            .get(pid)
            .filter(|before| before.started == reading.started)
        else {
            continue;
        };
        // A counter that ran backwards must not take from another pid's use.
        let delta = ((reading.cpu_seconds - before.cpu_seconds) / elapsed).max(0.0);
        if delta > 0.0 {
            used += delta;
            contributors.push(*pid);
        }
    }
    let percent = used * 100.0 / processors as f64;
    if percent > SANITY_PERCENT {
        tracing::warn!(
            scope = "metrics",
            percent,
            pids = ?contributors,
            "cpu sample exceeded sanity threshold, clamping"
        );
    }
    percent.clamp(0.0, 100.0)
}
