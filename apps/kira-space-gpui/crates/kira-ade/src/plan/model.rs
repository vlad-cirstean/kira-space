//! What the Plan draws, built once per change of its queries.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use super::status::TaskTag;
use gpui::App;
use kira_ade_state::activity::{ActivityKind, activity_kind};
use kira_ade_state::board::calendar::{LATER, iso_to_days, offset_to_iso};
use kira_ade_state::board::fold::{FOLD_CAP, FoldRow, fold_rows, keep_shown};
use kira_ade_state::board::needs::{NeedsInput, NeedsItem, WaitKind, needs_you, status_kinds};
use kira_ade_state::board::order::Entry;
use kira_ade_state::board::order::is_work_kind;
use kira_ade_state::board::shelf::{Shelf, shelf_ids};
use kira_ade_state::board::tags::TagInput;
use kira_ade_state::board::timeline::{
    Band, HistoryItem, Timeline, TimelineInput, WINDOW_DAYS, build,
};
use kira_ade_state::task_sessions::{TaskSessions, last_said_of, task_sessions_of};
use kira_core::clock::Clock;
use kira_core::repos::CodeRepos;
use kira_core::settings::SettingsStore;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, format, space};
use kira_wire::adewire::{
    Board, ChangeRequest, ChangeRequestsResult, HistoryEntry, Plan, Repo, Session,
    Task as TaskRecord,
};

use kira_ui::controls::Hue;

use super::row::{BranchLine, LineInput};
use crate::text::{count, day_label, month_name};

/// The band hue of a task's stored colour slot.
pub(crate) fn task_hue(slot: i64) -> Hue {
    const HUES: [Hue; 10] = [
        Hue::Red,
        Hue::Teal,
        Hue::Amber,
        Hue::Violet,
        Hue::Blue,
        Hue::Orange,
        Hue::Magenta,
        Hue::Green,
        Hue::Lime,
        Hue::Sky,
    ];
    HUES[usize::try_from(slot.rem_euclid(10)).unwrap_or_default()]
}

/// Most wait chips a card shows; the rest fold into `+N`.
const MAX_CHIPS: usize = 3;

pub(crate) struct Card {
    pub(crate) task_id: String,
    pub(crate) title: String,
    /// The title a task with none of its own is shown under.
    pub(crate) default_title: String,
    /// The Jira key shown before the title, when the task has one.
    pub(super) key: String,
    pub(super) meta: String,
    pub(super) estimate: String,
    /// Working days the task spans.
    pub(crate) span: i64,
    pub(super) repos: Vec<String>,
    pub(super) notes: bool,
    /// The Docker host the task runs in; empty for this computer.
    pub(crate) host_id: String,
    pub(super) created: i64,
    pub(super) sessions: TaskSessions,
    /// The newest reply of the task's agents: the session state and the text.
    pub(super) last_said: Option<String>,
    /// The step the agent is on, empty when it named none.
    pub(super) step: String,
    pub(super) parked: bool,
    pub(crate) hue: Hue,
    pub(super) chips: Vec<WaitKind>,
    /// Every wait of the task, most urgent first.
    pub(super) waits: Vec<NeedsItem>,
    pub(super) waiting_on: String,
    pub(super) tag: Option<TaskTag>,
    pub(super) owner: String,
    pub(super) more_chips: usize,
    pub(crate) rows: Vec<BranchLine>,
    pub(super) hidden_rows: usize,
    /// Every branch of the task in stack order, folded ones included.
    pub(crate) row_ids: Vec<String>,
    pub(crate) parent: Option<ParentLine>,
    /// Live child tasks; a task with any is an orchestrator.
    pub(crate) children: Vec<ChildLine>,
    /// Archived child tasks: id and title.
    pub(crate) archived_children: Vec<(String, String)>,
}

pub(super) struct SpanLine {
    pub(super) task_id: String,
    pub(super) hue: Hue,
    pub(super) title: String,
    pub(super) day: usize,
    pub(super) days: usize,
    pub(super) merges: bool,
}

pub(super) struct HistoryLine {
    pub(super) task_id: String,
    pub(super) title: String,
    pub(super) merged: bool,
    pub(super) meta: String,
}

/// Tasks past the day's limit, and the move that clears them.
pub(super) struct Overflow {
    pub(super) ids: Vec<String>,
    pub(super) note: String,
    pub(super) label: String,
    pub(super) to: i64,
}

/// The task a card's task was split from.
pub(crate) struct ParentLine {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) archived: bool,
}

pub(crate) struct ChildLine {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) step: String,
    pub(crate) done: bool,
}

pub(super) struct BandModel {
    pub(super) key: i64,
    pub(super) monday: bool,
    /// Tasks planned here and not done, with the line saying how many.
    pub(super) overdue: Option<(Vec<String>, String)>,
    pub(super) overflow: Option<Overflow>,
    pub(super) over_limit: bool,
    pub(super) label: String,
    pub(super) hours: String,
    pub(super) today: bool,
    pub(super) weekend: bool,
    pub(super) past: bool,
    pub(super) day_off: bool,
    /// The work tasks that start on the day, what a day off would move.
    pub(super) starts: Vec<String>,
    pub(super) cards: Vec<Card>,
    pub(super) spans: Vec<SpanLine>,
    pub(super) history: Vec<HistoryLine>,
}

#[derive(Default)]
pub(crate) struct PlanModel {
    /// The stored plan and today's date, what a dropped card is written against.
    pub(super) plan: Plan,
    pub(super) today: String,
    /// Where a new task lands: today, or the next work day.
    pub(super) add_day: String,
    pub(super) bands: Vec<BandModel>,
    pub(super) later: Vec<Card>,
    pub(super) backlog: Vec<Card>,
    pub(super) hidden_count: usize,
    pub(super) can_collapse: bool,
    pub(super) history_count: usize,
    pub(super) history_days: i64,
    /// Repos whose facts are past the deadline.
    pub(super) updating: Vec<String>,
}

impl PlanModel {
    /// Every card the model holds: the bands, then Later and the backlog.
    pub(crate) fn cards(&self) -> impl Iterator<Item = &Card> {
        self.bands
            .iter()
            .flat_map(|band| &band.cards)
            .chain(&self.later)
            .chain(&self.backlog)
    }
}

pub(super) struct Inputs<'a> {
    pub(super) board: &'a Board,
    pub(super) sessions: &'a [Session],
    pub(super) history: &'a [HistoryEntry],
    pub(super) change_requests: &'a HashMap<String, ChangeRequest>,
    pub(super) requests: Option<&'a ChangeRequestsResult>,
    pub(super) approval_tasks: &'a HashSet<String>,
    pub(super) repos: &'a [Repo],
    pub(super) show_all: bool,
    pub(super) show_history: bool,
    /// Days of history loaded past the setting, for a jump to an older day.
    pub(super) history_reach: Option<i64>,
    /// The `{agent}` and `{product}` of a message.
    pub(super) names: &'a [(&'static str, Arg)],
}

/// The local ISO date of an epoch time.
pub(super) fn local_day(ms: i64, cx: &App) -> String {
    let now = Clock::now(cx);
    let at = SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(ms).unwrap_or_default());
    let mut stamp = now;
    if let Ok(converted) = at.try_into() {
        stamp = converted;
    }
    let date = Clock::zone(cx).to_datetime(stamp).date();
    format!("{}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub(super) fn repo_label(repos: &[Repo], code_repo_id: &str) -> String {
    kira_ade_state::repos::repo_label(repos, code_repo_id)
        .unwrap_or_else(|| code_repo_id.to_string())
}

fn hours_text(hours: f64, cx: &App) -> String {
    if hours == 0.0 {
        return String::new();
    }
    t(
        cx,
        format::RELATIVE_UNIT_HOUR,
        &[("count", Arg::Text(hours.to_string()))],
    )
}

/// The date past the window and the end of a span.
fn meta_of(timeline: &Timeline, entry: &Entry, cx: &App) -> String {
    let calendar = &timeline.calendar;
    let mut parts = Vec::new();
    if entry.day != LATER && entry.day >= WINDOW_DAYS {
        let month = month_name(calendar.date(entry.day).month, cx);
        parts.push(format!("{} {month}", day_label(calendar, entry.day, cx)));
    }
    if entry.days.len() > 1 {
        let end = day_label(calendar, entry.end, cx);
        parts.push(format!("{}d → {end}", entry.span));
    }
    parts.join(" · ")
}

struct Cards<'a> {
    inputs: &'a Inputs<'a>,
    timeline: &'a Timeline<'a>,
    waits: HashMap<String, Vec<kira_ade_state::board::needs::NeedsItem>>,
    live: HashSet<&'a str>,
}

impl Cards<'_> {
    fn rows(&self, task_id: &str, cx: &App) -> (Vec<BranchLine>, usize) {
        let graph = &self.timeline.graph;
        let rows = self.timeline.rows.get(task_id).map(Vec::as_slice);
        let rows = rows.unwrap_or_default();
        let folds: Vec<FoldRow> = rows
            .iter()
            .map(|row| {
                let branch = graph.by_branch.get(row.id.as_str());
                FoldRow {
                    id: row.id.clone(),
                    depth: row.depth,
                    temp: branch.is_some_and(|b| b.temp),
                    keep: branch.is_some_and(|b| {
                        keep_shown(
                            b,
                            self.inputs.change_requests.contains_key(&b.id),
                            self.live.contains(b.id.as_str()),
                        )
                    }),
                }
            })
            .collect();
        let fold = fold_rows(&folds, FOLD_CAP);
        let repos = &self.inputs.board.repos;
        // A review task's branches stand alone; any other task's hang under its card.
        let under_card = usize::from(
            graph
                .by_task
                .get(task_id)
                .is_none_or(|task| task.kind != "review"),
        );
        let lines = rows
            .iter()
            .filter_map(|row| {
                let branch = *graph.by_branch.get(row.id.as_str())?;
                let main_name = repos
                    .iter()
                    .find(|r| r.code_repo_id == branch.code_repo_id)
                    .map_or("", |r| r.main_name.as_str());
                let tags = TagInput {
                    branch,
                    graph,
                    unpushed: self
                        .inputs
                        .board
                        .plan
                        .unpushed
                        .get(&branch.id)
                        .is_some_and(|u| *u),
                    after: &self.timeline.after,
                    main_name,
                };
                let input = LineInput {
                    tags,
                    repo: repo_label(self.inputs.repos, &branch.code_repo_id),
                    repo_hue: Shared::<CodeRepos>::try_get(cx).map_or_else(String::new, |r| {
                        r.read(cx).color_of(&branch.code_repo_id).to_string()
                    }),
                    hue: graph.by_task.get(task_id).map(|task| task_hue(task.color)),
                    request: self.inputs.change_requests.get(&branch.id),
                    depth: under_card * (row.depth + 1),
                    folded: !fold.shown.contains(&row.id),
                    branch_url: self
                        .inputs
                        .requests
                        .and_then(|r| r.branch_urls.get(&branch.id))
                        .cloned()
                        .unwrap_or_default(),
                    request_short: self.request_short(&branch.code_repo_id, cx),
                    title_of: &|task_id| self.title(task_id, cx),
                    targets: self
                        .inputs
                        .repos
                        .iter()
                        .find(|r| r.code_repo_id == branch.code_repo_id)
                        .map_or(&[], |r| r.integration_branches.as_slice()),
                    names: self.inputs.names,
                    had_session: self
                        .inputs
                        .sessions
                        .iter()
                        .any(|s| s.branch_id == branch.id),
                };
                Some(BranchLine::new(input, cx))
            })
            .collect();
        (lines, fold.hidden)
    }

    /// What the repo's host calls a change request.
    fn request_short(&self, code_repo_id: &str, cx: &App) -> String {
        self.inputs
            .requests
            .and_then(|r| r.repos.iter().find(|r| r.code_repo_id == code_repo_id))
            .and_then(|r| r.host.as_ref())
            .map_or_else(
                || t(cx, common::GIT_HOST_CHANGE_REQUEST_SHORT_LABEL, &[]),
                |host| host.change_request_short.clone(),
            )
    }

    fn title(&self, task_id: &str, cx: &App) -> String {
        match self.timeline.graph.by_task.get(task_id) {
            Some(task) if !task.title.is_empty() => task.title.clone(),
            _ => self.default_title(task_id, cx),
        }
    }

    fn default_title(&self, task_id: &str, cx: &App) -> String {
        let graph = &self.timeline.graph;
        let Some(task) = graph.by_task.get(task_id) else {
            return String::new();
        };
        let first = self
            .timeline
            .rows
            .get(task_id)
            .and_then(|rows| rows.first())
            .and_then(|row| graph.by_branch.get(row.id.as_str()));
        let request = first
            .and_then(|b| self.inputs.change_requests.get(&b.id))
            .map(|r| r.title.as_str());
        [
            task.jira.as_ref().map(|j| j.key.as_str()),
            request,
            first.map(|b| b.name.as_str()),
        ]
        .into_iter()
        .flatten()
        .find(|text| !text.is_empty())
        .map_or_else(
            || t(cx, space::ADE_BOARD_NEW_TASK_LABEL, &[]),
            str::to_string,
        )
    }

    fn card(&self, task_id: &str, cx: &App) -> Option<Card> {
        let entry = self.timeline.entries.get(task_id)?;
        let (rows, hidden_rows) = self.rows(task_id, cx);
        let row_ids = self
            .timeline
            .rows
            .get(task_id)
            .map_or_else(Vec::new, |rows| {
                rows.iter().map(|row| row.id.clone()).collect()
            });
        let waits = self.waits.get(task_id).map(Vec::as_slice);
        let (chips, more_chips) = status_kinds(waits.unwrap_or_default(), MAX_CHIPS);
        let task = self.timeline.graph.by_task.get(task_id);
        let mut repos: Vec<String> = Vec::new();
        for row in &rows {
            if !repos.contains(&row.repo) {
                repos.push(row.repo.clone());
            }
        }
        let own = || self.inputs.sessions.iter().filter(|s| s.task_id == task_id);
        let title = self.title(task_id, cx);
        // A title that already is the key needs no second copy.
        let key = self
            .timeline
            .graph
            .by_task
            .get(task_id)
            .and_then(|task| task.jira.as_ref())
            .map(|jira| jira.key.clone())
            .filter(|key| *key != title)
            .unwrap_or_default();
        Some(Card {
            parent: task.and_then(|task| self.parent_line(task, cx)),
            children: self.child_lines(task_id, cx),
            archived_children: self.archived_child_lines(task_id),
            sessions: task_sessions_of(own()),
            last_said: last_said_of(own()).map(|s| s.last_message.clone()),
            task_id: task_id.to_string(),
            title,
            default_title: self.default_title(task_id, cx),
            key,
            meta: meta_of(self.timeline, entry, cx),
            span: entry.span,
            repos,
            notes: task.is_some_and(|task| !task.notes.is_empty()),
            host_id: task.map_or_else(String::new, |task| task.host_id.clone()),
            created: task.map_or(0, |task| task.created_at),
            estimate: self
                .timeline
                .graph
                .by_task
                .get(task_id)
                .map_or_else(String::new, |task| task.est.clone()),
            step: task.map_or_else(String::new, |task| task.step.clone()),
            parked: task.is_some_and(|task| task.kind == "parked"),
            hue: task.map_or(Hue::Grey, |task| task_hue(task.color)),
            chips,
            more_chips,
            waits: waits.unwrap_or_default().to_vec(),
            waiting_on: task.map_or_else(String::new, |task| task.waiting_on.clone()),
            tag: task.and_then(|task| TaskTag::of(&task.kind, task.done)),
            owner: task.map_or_else(String::new, |task| task.owner.clone()),
            rows,
            hidden_rows,
            row_ids,
        })
    }

    /// A parent off the board is archived.
    fn parent_line(&self, task: &TaskRecord, cx: &App) -> Option<ParentLine> {
        if task.parent_id.is_empty() {
            return None;
        }
        if self
            .timeline
            .graph
            .by_task
            .contains_key(task.parent_id.as_str())
        {
            return Some(ParentLine {
                id: task.parent_id.clone(),
                title: self.title(&task.parent_id, cx),
                archived: false,
            });
        }
        let title = if task.parent_title.is_empty() {
            t(cx, space::ADE_BOARD_NEW_TASK_LABEL, &[])
        } else {
            task.parent_title.clone()
        };
        Some(ParentLine {
            id: task.parent_id.clone(),
            title,
            archived: task.parent_archived,
        })
    }

    /// Live children, in board order; a task with any is an orchestrator.
    fn child_lines(&self, task_id: &str, cx: &App) -> Vec<ChildLine> {
        let tasks = self.inputs.board.tasks.iter();
        tasks
            .filter(|task| task.parent_id == task_id)
            .map(|task| ChildLine {
                id: task.id.clone(),
                title: self.title(&task.id, cx),
                step: task.step.clone(),
                done: task.done,
            })
            .collect()
    }

    fn archived_child_lines(&self, task_id: &str) -> Vec<(String, String)> {
        let history = self.inputs.history.iter();
        history
            .filter(|entry| entry.parent_id == task_id)
            .map(|entry| (entry.task_id.clone(), entry.title.clone()))
            .collect()
    }

    fn shelf(&self, shelf: Shelf, cx: &App) -> Vec<Card> {
        shelf_ids(self.inputs.board, shelf)
            .iter()
            .filter_map(|id| self.card(id, cx))
            .collect()
    }

    /// `Merged and archived · app · api`.
    fn history_meta(&self, item: &HistoryItem, cx: &App) -> String {
        let state = if item.merged_at.is_some() {
            space::ADE_PLAN_VIEW_MERGED_ARCHIVED_STATUS
        } else {
            space::ADE_PANEL_ARCHIVED_LABEL
        };
        let repos: Vec<String> = item
            .code_repo_ids
            .iter()
            .map(|id| repo_label(self.inputs.repos, id))
            .collect();
        let mut meta = t(cx, state, &[]);
        if !repos.is_empty() {
            meta = format!("{meta} · {}", repos.join(" · "));
        }
        meta
    }

    fn overflow(&self, band: &Band, cx: &App) -> Overflow {
        let limit = SettingsStore::get(cx).ade.workday_hours;
        let note = t(
            cx,
            space::ADE_PLAN_VIEW_OVERFLOW_STATUS,
            &[
                ("hours", Arg::Text(band.overflow_hours.to_string())),
                ("limit", Arg::Text(limit.to_string())),
            ],
        );
        let day = (
            "day",
            Arg::Text(day_label(&self.timeline.calendar, band.overflow_to, cx)),
        );
        let label = match band.overflow.as_slice() {
            [only] => t(
                cx,
                space::ADE_PLAN_VIEW_OVERFLOW_ONE_LABEL,
                &[day, ("title", Arg::Text(self.title(only, cx)))],
            ),
            many => t(
                cx,
                space::ADE_PLAN_VIEW_OVERFLOW_MANY_LABEL,
                &[day, ("count", count(many.len()))],
            ),
        };
        Overflow {
            ids: band.overflow.clone(),
            note,
            label,
            to: band.overflow_to,
        }
    }

    fn band(&self, band: &Band, cx: &App) -> BandModel {
        let calendar = &self.timeline.calendar;
        let mut label = if band.key == LATER {
            t(cx, space::ADE_PLAN_BAND_FURTHER_LABEL, &[])
        } else {
            day_label(calendar, band.key, cx)
        };
        if band.month_label {
            label = format!("{label} {}", month_name(calendar.date(band.key).month, cx));
        }
        let overdue = (!band.overdue.is_empty()).then(|| {
            let args = [("count", count(band.overdue.len()))];
            let note = t(cx, space::ADE_PLAN_VIEW_OVERDUE_STATUS, &args);
            (band.overdue.clone(), note)
        });
        let greyed = band.weekend || band.day_off;
        let overflow = (!band.overflow.is_empty() && !greyed).then(|| self.overflow(band, cx));
        BandModel {
            key: band.key,
            monday: band.monday,
            overdue,
            overflow,
            over_limit: band.overflow_hours > 0.0 && band.key != LATER,
            label,
            hours: hours_text(band.hours, cx),
            today: band.today,
            weekend: band.weekend,
            past: band.past,
            day_off: band.day_off,
            starts: band
                .task_ids
                .iter()
                .filter(|id| {
                    let task = self.timeline.graph.by_task.get(id.as_str());
                    task.is_some_and(|task| is_work_kind(&task.kind))
                })
                .cloned()
                .collect(),
            cards: band
                .task_ids
                .iter()
                .filter_map(|id| self.card(id, cx))
                .collect(),
            spans: band
                .spans
                .iter()
                .map(|span| SpanLine {
                    task_id: span.task_id.clone(),
                    title: self.title(&span.task_id, cx),
                    hue: self
                        .timeline
                        .graph
                        .by_task
                        .get(span.task_id.as_str())
                        .map_or(Hue::Grey, |task| task_hue(task.color)),
                    day: span.day_number,
                    days: span.day_count,
                    merges: span.merges,
                })
                .collect(),
            history: band
                .history
                .iter()
                .map(|item| HistoryLine {
                    task_id: item.task_id.clone(),
                    title: item.title.clone(),
                    merged: item.merged_at.is_some(),
                    meta: self.history_meta(item, cx),
                })
                .collect(),
        }
    }
}

impl PlanModel {
    /// The card of a task and the day it is drawn on, [`LATER`] for a shelved one.
    pub(crate) fn card(&self, task_id: &str) -> Option<(i64, &Card)> {
        let banded = self
            .bands
            .iter()
            .flat_map(|b| b.cards.iter().map(|c| (b.key, c)));
        let shelved = self.later.iter().chain(&self.backlog).map(|c| (LATER, c));
        banded.chain(shelved).find(|(_, c)| c.task_id == task_id)
    }

    /// The card holding a branch row, and the row.
    pub(crate) fn row(&self, branch_id: &str) -> Option<(&Card, &BranchLine)> {
        self.bands
            .iter()
            .flat_map(|b| b.cards.iter())
            .find_map(|card| {
                let row = card.rows.iter().find(|r| r.id == branch_id)?;
                Some((card, row))
            })
    }

    pub(super) fn build(inputs: &Inputs, cx: &App) -> Self {
        let mut settings = SettingsStore::get(cx).ade;
        if let Some(reach) = inputs.history_reach {
            settings.history_days = reach;
        }
        let today = local_day(Clock::now(cx).as_millisecond(), cx);
        // A date that does not parse would put every task decades out.
        debug_assert!(iso_to_days(&today) > 0);
        let local_day_of = |ms| local_day(ms, cx);
        let label_of = |id: &str| repo_label(inputs.repos, id);
        let timeline = build(&TimelineInput {
            board: inputs.board,
            history: inputs.history,
            settings: &settings,
            today: &today,
            local_day_of: &local_day_of,
            repo_label: &label_of,
            show_all: inputs.show_all,
            show_history: inputs.show_history,
        });
        let mut waits: HashMap<String, Vec<_>> = HashMap::new();
        for item in needs_you(&NeedsInput {
            board: inputs.board,
            sessions: inputs.sessions,
            change_requests: inputs.change_requests,
            approval_tasks: inputs.approval_tasks,
            now_ms: Clock::now(cx).as_millisecond(),
        }) {
            waits.entry(item.task_id.clone()).or_default().push(item);
        }
        let live = inputs
            .sessions
            .iter()
            .filter(|s| activity_kind(s) != ActivityKind::Stopped && s.state == "running")
            .map(|s| s.branch_id.as_str())
            .collect();
        let cards = Cards {
            inputs,
            timeline: &timeline,
            waits,
            live,
        };
        Self {
            plan: inputs.board.plan.clone(),
            add_day: offset_to_iso(&today, timeline.calendar.first_work(0)),
            today: today.clone(),
            bands: timeline.bands.iter().map(|b| cards.band(b, cx)).collect(),
            later: cards.shelf(Shelf::Later, cx),
            backlog: cards.shelf(Shelf::Backlog, cx),
            hidden_count: timeline.hidden_count,
            can_collapse: timeline.can_collapse,
            history_count: timeline.history_count,
            history_days: settings.history_days,
            updating: inputs
                .board
                .repos
                .iter()
                .filter(|r| r.updating)
                .map(|r| repo_label(inputs.repos, &r.code_repo_id))
                .collect(),
        }
    }
}

pub(super) fn more_label(n: usize, cx: &App) -> String {
    t(cx, common::MORE_LABEL, &[("count", count(n))])
}
