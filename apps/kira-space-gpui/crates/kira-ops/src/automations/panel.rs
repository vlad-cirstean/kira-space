//! The panel's list: ungrouped scripts, unreadable run files, then the collections.

use std::collections::{HashMap, HashSet};

use gpui::App;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::{automations, common};
use kira_wire::scriptruns::{Run, Trigger};
use kira_wire::scripts::{Collection, CustomScript, FileProblem, Schedule};

use crate::matches_query;

pub enum PanelRow<'a> {
    Script {
        script: &'a CustomScript,
        /// The file has an error now; the last good version keeps running.
        problem: Option<&'a FileProblem>,
        depth: usize,
    },
    Broken(&'a FileProblem),
    Group {
        name: &'a str,
        /// Scripts the search leaves in the group.
        count: usize,
        open: bool,
    },
}

impl PanelRow<'_> {
    pub fn key(&self) -> String {
        match self {
            Self::Script { script, .. } => format!("script:{}", script.id),
            Self::Broken(problem) => format!("broken:{}", problem.file),
            Self::Group { name, .. } => format!("group:{name}"),
        }
    }

    pub fn depth(&self) -> usize {
        match self {
            Self::Script { depth, .. } => *depth,
            Self::Broken(_) | Self::Group { .. } => 0,
        }
    }
}

fn matches(script: &CustomScript, query: &str) -> bool {
    matches_query(&script.name, query) || matches_query(&script.command, query)
}

/// The visible rows in order. A search matches name or command, a collection whose name matches
/// keeps all its scripts, and every group is open while searching.
pub fn panel_rows<'a>(
    scripts: &'a [CustomScript],
    collections: &'a [Collection],
    problems: &'a [FileProblem],
    query: &str,
    collapsed: &[String],
) -> Vec<PanelRow<'a>> {
    let query = query.trim();
    let known: HashSet<&str> = collections.iter().map(|c| c.name.as_str()).collect();
    let by_id: HashMap<&str, &FileProblem> = problems.iter().map(|p| (p.id.as_str(), p)).collect();
    let script_row = |script: &'a CustomScript, depth| PanelRow::Script {
        script,
        problem: by_id.get(script.id.as_str()).copied(),
        depth,
    };

    let mut out: Vec<PanelRow<'a>> = scripts
        .iter()
        .filter(|s| {
            (s.collection.is_empty() || !known.contains(s.collection.as_str())) && matches(s, query)
        })
        .map(|s| script_row(s, 0))
        .collect();

    let ids: HashSet<&str> = scripts.iter().map(|s| s.id.as_str()).collect();
    out.extend(
        problems
            .iter()
            .filter(|p| !ids.contains(p.id.as_str()) && matches_query(&p.file, query))
            .map(PanelRow::Broken),
    );

    for collection in collections {
        let name_hit = !query.is_empty() && matches_query(&collection.name, query);
        let rows: Vec<&CustomScript> = scripts
            .iter()
            .filter(|s| s.collection == collection.name && (name_hit || matches(s, query)))
            .collect();
        if !query.is_empty() && !name_hit && rows.is_empty() {
            continue;
        }
        let open = !query.is_empty() || !collapsed.contains(&collection.name);
        out.push(PanelRow::Group {
            name: &collection.name,
            count: rows.len(),
            open,
        });
        if open {
            out.extend(rows.into_iter().map(|s| script_row(s, 1)));
        }
    }
    out
}

/// No script and no run file to fix, so the panel offers its start view.
pub fn panel_is_empty(scripts: &[CustomScript], problems: &[FileProblem]) -> bool {
    scripts.is_empty() && problems.is_empty()
}

/// The command's first line, marked when more follow.
pub fn command_summary(command: &str) -> String {
    match command.split_once('\n') {
        Some((first, _)) => format!("{first}\u{2026}"),
        None => command.to_owned(),
    }
}

/// A run file's name without its extension.
pub fn config_name(file: &str) -> &str {
    [".yaml", ".yml", ".md"]
        .iter()
        .find_map(|ext| file.strip_suffix(ext))
        .unwrap_or(file)
}

/// `base`, or the first of `base-2`, `base-3`, … no collection holds.
pub fn free_collection_name(base: &str, collections: &[Collection]) -> String {
    let taken: HashSet<&str> = collections.iter().map(|c| c.name.as_str()).collect();
    let mut name = base.to_owned();
    let mut n = 2;
    while taken.contains(name.as_str()) {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}

/// The recurring line: off, the next fire on the schedule's own clock, or nothing while unknown.
pub fn schedule_text(schedule: &Schedule, next_fire_ms: Option<i64>, cx: &App) -> String {
    if !schedule.enabled {
        return t(cx, common::OFF_STATUS, &[]);
    }
    let Some(at) = next_fire_ms else {
        return String::new();
    };
    let Some(full) = format::zoned_weekday_clock(Clock::locale(cx), at, &schedule.timezone) else {
        return String::new();
    };
    let clock = full
        .split_once(char::is_whitespace)
        .map_or(full.as_str(), |(_, clock)| clock);
    t(
        cx,
        automations::SCHEDULE_NEXT_LABEL,
        &[("times", clock.into())],
    )
}

/// `runs` newest first.
pub fn last_scheduled_run<'a>(runs: &'a [Run], script_id: &str) -> Option<&'a Run> {
    runs.iter()
        .find(|r| r.script_id == script_id && r.trigger == Trigger::SCHEDULED)
}
