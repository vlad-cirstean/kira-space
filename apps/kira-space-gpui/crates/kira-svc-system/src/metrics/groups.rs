//! Which process belongs to which group.

use std::collections::{HashMap, HashSet, VecDeque};

use kira_os::procs::Entry;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Groups {
    pub app: Vec<i32>,
    pub agents: Vec<i32>,
    pub scripts: Vec<i32>,
}

/// Agents before scripts before the app, each pid once, so a helper in an agent's tree counts as
/// the agent. The app is `own` with its descendants, and every process whose executable path holds
/// one of `runners`.
pub fn group(
    entries: &[Entry],
    own: i32,
    runners: &[String],
    agents: &[i32],
    scripts: &[i32],
) -> Groups {
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    let mut present = HashSet::new();
    for entry in entries {
        present.insert(entry.pid);
        children.entry(entry.parent).or_default().push(entry.pid);
    }
    // A visited set: a parent cycle from a reused pid must end.
    let mut claimed = HashSet::new();
    let mut walk = |roots: &[i32]| {
        let mut found = Vec::new();
        let mut queue: VecDeque<i32> = roots
            .iter()
            .copied()
            .filter(|pid| present.contains(pid) && claimed.insert(*pid))
            .collect();
        while let Some(pid) = queue.pop_front() {
            found.push(pid);
            let below = children.get(&pid).map_or(&[][..], Vec::as_slice);
            queue.extend(below.iter().copied().filter(|child| claimed.insert(*child)));
        }
        found
    };
    let agents = walk(agents);
    let scripts = walk(scripts);
    let mut app = walk(&[own]);
    let runner = |entry: &&Entry| {
        !entry.exe.is_empty()
            && runners
                .iter()
                .any(|path| !path.is_empty() && entry.exe.contains(path.as_str()))
    };
    for entry in entries.iter().filter(runner) {
        if claimed.insert(entry.pid) {
            app.push(entry.pid);
        }
    }
    Groups {
        app,
        agents,
        scripts,
    }
}
