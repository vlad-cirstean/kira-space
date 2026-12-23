//! The Plan: day bands with their cards, spans, overflow and merge order.

use std::collections::{BTreeSet, HashMap, HashSet};

use kira_wire::adewire::{Board, Branch, HistoryEntry};
use kira_wire::model::AdeSettings;

use super::calendar::{Calendar, LATER, iso_to_days, iso_to_offset};
use super::graph::{BranchGraph, is_draft};
use super::order::{Entry, Sequence, is_work_kind, sequence};

pub const ITEM_LIMIT: usize = 10;
pub const WINDOW_DAYS: i64 = 7;

fn band_key(entry: &Entry) -> i64 {
    if entry.day >= WINDOW_DAYS {
        LATER
    } else {
        entry.day
    }
}

pub struct TimelineInput<'a> {
    pub board: &'a Board,
    /// Archived tasks, from the history query.
    pub history: &'a [HistoryEntry],
    pub settings: &'a AdeSettings,
    /// Local `YYYY-MM-DD`.
    pub today: &'a str,
    /// An epoch ms as its own local `YYYY-MM-DD`.
    pub local_day_of: &'a dyn Fn(i64) -> String,
    pub repo_label: &'a dyn Fn(&str) -> String,
    pub show_all: bool,
    pub show_history: bool,
}

/// A later day of a task that spans several.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub task_id: String,
    pub day_number: usize,
    pub day_count: usize,
    pub merges: bool,
    pub start_day: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryItem {
    pub task_id: String,
    pub title: String,
    pub day: i64,
    pub code_repo_ids: Vec<String>,
    pub merged_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// The day offset, [`LATER`] for the tail band.
    pub key: i64,
    /// The label names the month: the band starts another one than the band above.
    pub month_label: bool,
    /// Tenths.
    pub hours: f64,
    pub task_ids: Vec<String>,
    pub spans: Vec<Span>,
    pub history: Vec<HistoryItem>,
    pub today: bool,
    pub past: bool,
    pub weekend: bool,
    pub day_off: bool,
    pub monday: bool,
    pub overdue: Vec<String>,
    pub overflow: Vec<String>,
    pub overflow_hours: f64,
    /// The day the overflow moves to.
    pub overflow_to: i64,
}

/// A branch of one card, indented under the branch it stacks on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub depth: usize,
}

/// The branch of another task that a branch shares files with and merges after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct After {
    pub id: String,
    pub file: String,
}

pub struct Timeline<'a> {
    /// Planned tasks in plan order, before the first-10 cap and the repo filter.
    pub planned: Vec<Entry>,
    pub entries: HashMap<String, Entry>,
    pub shown: Vec<String>,
    pub hidden_count: usize,
    pub can_collapse: bool,
    /// Merge number among the planned tasks that have one, from 1.
    pub merge_order: HashMap<String, usize>,
    pub after: HashMap<String, After>,
    /// By task id.
    pub rows: HashMap<String, Vec<Row>>,
    pub bands: Vec<Band>,
    pub history: Vec<HistoryItem>,
    /// History rows within the configured window.
    pub history_count: usize,
    pub graph: BranchGraph<'a>,
    pub calendar: Calendar,
}

/// By repo label, temporary branches last, each branch under its stacking parent.
fn branch_rows(
    graph: &BranchGraph,
    task_id: &str,
    repo_label: &dyn Fn(&str) -> String,
) -> Vec<Row> {
    let Some(task) = graph.by_task.get(task_id) else {
        return Vec::new();
    };
    let temp = |id: &str| graph.by_branch.get(id).is_some_and(|b| b.temp);
    let in_task = |id: &str| {
        graph
            .by_branch
            .get(id)
            .is_some_and(|b| b.task_id == task_id)
    };
    let mut sorted: Vec<&str> = task.branch_ids.iter().map(String::as_str).collect();
    sorted.sort_by_cached_key(|id| {
        let repo = graph.by_branch.get(id).map_or("", |b| &b.code_repo_id);
        (repo_label(repo), temp(id))
    });
    let mut out = Vec::new();
    let mut emitted = HashSet::new();
    let roots = sorted.iter().filter(|id| {
        graph
            .parent_of
            .get(**id)
            .is_none_or(|parent| !in_task(parent))
    });
    // A base or queue cycle leaves no root: its rows follow at depth 0.
    for id in roots.chain(sorted.iter()) {
        let mut stack = vec![(*id, 0)];
        while let Some((id, depth)) = stack.pop() {
            if !emitted.insert(id) {
                continue;
            }
            out.push(Row {
                id: id.to_string(),
                depth,
            });
            let mut kids = graph.kids.get(id).cloned().unwrap_or_default();
            kids.sort_by_key(|kid| temp(kid));
            stack.extend(
                kids.into_iter()
                    .rev()
                    .filter(|kid| in_task(kid))
                    .map(|kid| (kid, depth + 1)),
            );
        }
    }
    out
}

fn is_live_mine(branch: &Branch) -> bool {
    branch.kind == "mine" && !is_draft(branch) && !branch.merged_into_main
}

/// Branches sharing files with an earlier-merging task in the same repo.
fn after_of(
    planned: &[Entry],
    rows: &HashMap<String, Vec<Row>>,
    graph: &BranchGraph,
) -> HashMap<String, After> {
    let order: Vec<&Branch> = planned
        .iter()
        .filter_map(|e| rows.get(&e.task_id))
        .flatten()
        .filter_map(|r| graph.by_branch.get(r.id.as_str()).copied())
        .collect();
    let mut out = HashMap::new();
    for (i, branch) in order.iter().enumerate() {
        if !is_live_mine(branch) || graph.parent_of.contains_key(branch.id.as_str()) {
            continue;
        }
        let earlier = order[..i].iter().rev().find_map(|a| {
            let same = is_live_mine(a)
                && a.code_repo_id == branch.code_repo_id
                && a.task_id != branch.task_id;
            let file = same.then(|| graph.shared(&a.id, &branch.id).first())??;
            Some(After {
                id: a.id.clone(),
                file: file.rsplit('/').next().unwrap_or(file).to_string(),
            })
        });
        if let Some(after) = earlier {
            out.insert(branch.id.clone(), after);
        }
    }
    out
}

struct Hours<'a> {
    on: HashMap<i64, f64>,
    of_task: HashMap<&'a str, f64>,
}

impl<'a> Hours<'a> {
    fn new(planned: &'a [Entry]) -> Self {
        let mut on: HashMap<i64, f64> = HashMap::new();
        let mut of_task = HashMap::new();
        for entry in planned {
            let Some(estimate) = entry.estimate else {
                continue;
            };
            if estimate.days > 1 && entry.day != LATER {
                let share = estimate.hours / estimate.days as f64;
                for day in &entry.days {
                    *on.entry(*day).or_default() += share;
                }
                of_task.insert(entry.task_id.as_str(), share);
            } else {
                *on.entry(entry.day).or_default() += estimate.hours;
                of_task.insert(entry.task_id.as_str(), estimate.hours);
            }
        }
        Self { on, of_task }
    }

    /// The last tasks starting on `day` that do not fit in `cap` hours.
    fn overflow(&self, planned: &[Entry], day: i64, cap: f64) -> Vec<String> {
        let mut over = self.on.get(&day).copied().unwrap_or_default() - cap;
        let mut out = Vec::new();
        if day == LATER {
            return out;
        }
        for entry in planned.iter().rev().filter(|e| e.day == day && !e.done) {
            if over <= 0.01 {
                break;
            }
            out.push(entry.task_id.clone());
            over -= self
                .of_task
                .get(entry.task_id.as_str())
                .copied()
                .unwrap_or_default();
        }
        out.reverse();
        out
    }
}

struct Bands<'a> {
    calendar: &'a Calendar,
    cap: f64,
    planned: &'a [Entry],
    entries: &'a HashMap<String, Entry>,
    shown: &'a [String],
    hours: Hours<'a>,
    history: &'a [HistoryItem],
    show_history: bool,
}

fn tenths(hours: f64) -> f64 {
    (hours * 10.0).round() / 10.0
}

impl Bands<'_> {
    fn spans(&self, day: i64) -> Vec<Span> {
        self.planned
            .iter()
            .filter(|e| e.days.len() > 1 && self.shown.contains(&e.task_id))
            .filter_map(|e| {
                let at = e.days.iter().position(|d| *d == day).filter(|at| *at > 0)?;
                Some(Span {
                    task_id: e.task_id.clone(),
                    day_number: at + 1,
                    day_count: e.days.len(),
                    merges: at == e.days.len() - 1,
                    start_day: e.day,
                })
            })
            .collect()
    }

    fn band(&self, day: i64, month_label: bool) -> Band {
        let calendar = self.calendar;
        let later = day == LATER;
        let mut raw = self.hours.on.get(&day).copied().unwrap_or_default();
        if later {
            raw += self
                .hours
                .on
                .iter()
                .filter(|(k, _)| **k >= WINDOW_DAYS && **k != LATER)
                .map(|(_, h)| h)
                .sum::<f64>();
        }
        let hours = tenths(raw);
        let past = day < 0 && !later;
        let weekend = !later && calendar.is_weekend(day) && !calendar.work_weekend.contains(&day);
        let day_off = !later && calendar.is_day_off(day);
        let overdue = if past {
            self.planned
                .iter()
                .filter(|e| e.day == day && e.end < 0 && !e.done)
                .map(|e| e.task_id.clone())
                .collect()
        } else {
            Vec::new()
        };
        let overflow = if past || weekend || day_off {
            Vec::new()
        } else {
            self.hours.overflow(self.planned, day, self.cap)
        };
        let overflow_hours = if overflow.is_empty() {
            0.0
        } else {
            tenths(hours - self.cap)
        };
        Band {
            key: day,
            month_label,
            hours,
            task_ids: self
                .shown
                .iter()
                .filter(|id| self.entries.get(*id).map(band_key) == Some(day))
                .cloned()
                .collect(),
            spans: self.spans(day),
            history: if self.show_history {
                self.history
                    .iter()
                    .filter(|h| h.day == day)
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            },
            today: day == 0,
            past,
            weekend,
            day_off,
            monday: !later && calendar.weekday(day) == 1,
            overdue,
            overflow,
            overflow_hours,
            overflow_to: if later {
                LATER
            } else {
                calendar.next_work(day)
            },
        }
    }
}

fn day_keys(input: &TimelineInput, planned: &[Entry], shown: &[String], hidden: usize) -> Vec<i64> {
    let shown_entries: Vec<&Entry> = planned
        .iter()
        .filter(|e| shown.contains(&e.task_id))
        .collect();
    let last_day = shown_entries
        .iter()
        .filter(|e| e.day != LATER)
        .map(|e| e.end)
        .max();
    let mut keys = BTreeSet::new();
    if input.show_history {
        keys.extend(-input.settings.history_days..0);
    }
    keys.extend(
        (0..WINDOW_DAYS)
            .filter(|k| input.show_all || hidden == 0 || last_day.is_some_and(|last| *k <= last)),
    );
    for entry in &shown_entries {
        keys.extend(entry.days.iter().filter(|d| **d < WINDOW_DAYS));
    }
    keys.extend(
        input
            .settings
            .off_days
            .iter()
            .map(|iso| iso_to_offset(input.today, iso))
            .filter(|k| (0..WINDOW_DAYS).contains(k)),
    );
    let mut keys: Vec<i64> = keys.into_iter().collect();
    if shown_entries.iter().any(|e| band_key(e) == LATER) {
        keys.push(LATER);
    }
    keys
}

fn history_items(input: &TimelineInput) -> Vec<HistoryItem> {
    let today = iso_to_days(input.today);
    input
        .history
        .iter()
        .map(|h| HistoryItem {
            task_id: h.task_id.clone(),
            title: h.title.clone(),
            day: iso_to_days(&(input.local_day_of)(h.archived_at)) - today,
            code_repo_ids: h.code_repo_ids.clone(),
            merged_at: h.merged_at,
        })
        .collect()
}

/// The bands whose label names the month: every one whose month differs from the previous one's.
fn month_labels(calendar: &Calendar, keys: &[i64]) -> Vec<bool> {
    let mut previous: Option<u32> = None;
    keys.iter()
        .map(|day| {
            if *day == LATER {
                return false;
            }
            let month = calendar.date(*day).month;
            let names = *day != 0 && previous.is_some_and(|p| p != month);
            previous = Some(month);
            names
        })
        .collect()
}

pub fn build<'a>(input: &TimelineInput<'a>) -> Timeline<'a> {
    let Sequence {
        planned,
        all,
        graph,
        calendar,
    } = sequence(input.board, input.settings, input.today);
    let entries: HashMap<String, Entry> = all.into_iter().map(|e| (e.task_id.clone(), e)).collect();
    let merge_order: HashMap<String, usize> = planned
        .iter()
        .filter(|e| is_work_kind(&e.kind))
        .enumerate()
        .map(|(i, e)| (e.task_id.clone(), i + 1))
        .collect();
    let rows: HashMap<String, Vec<Row>> = input
        .board
        .tasks
        .iter()
        .map(|t| (t.id.clone(), branch_rows(&graph, &t.id, input.repo_label)))
        .collect();
    let after = after_of(&planned, &rows, &graph);
    let shown: Vec<String> = planned
        .iter()
        .take(if input.show_all {
            usize::MAX
        } else {
            ITEM_LIMIT
        })
        .map(|e| e.task_id.clone())
        .collect();
    let hidden_count = planned.len() - shown.len();
    let history = history_items(input);
    let keys = day_keys(input, &planned, &shown, hidden_count);
    let months = month_labels(&calendar, &keys);
    let context = Bands {
        calendar: &calendar,
        cap: input.settings.workday_hours,
        planned: &planned,
        entries: &entries,
        shown: &shown,
        hours: Hours::new(&planned),
        history: &history,
        show_history: input.show_history,
    };
    let bands = keys
        .iter()
        .zip(months)
        .map(|(day, month)| context.band(*day, month))
        .collect();
    let history_count = history
        .iter()
        .filter(|h| h.day >= -input.settings.history_days)
        .count();
    Timeline {
        can_collapse: input.show_all && planned.len() > ITEM_LIMIT,
        planned,
        entries,
        shown,
        hidden_count,
        merge_order,
        after,
        rows,
        bands,
        history,
        history_count,
        graph,
        calendar,
    }
}
