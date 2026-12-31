//! The panel's Activity tab: notes, handovers and task events, newest first.

mod audit;
mod line;
mod origin;
mod proof;
mod steps;
pub(crate) use line::tool_label;

use kira_ui::controls::muted_sm;
use kira_ui::scale::{COMPOSER_H, ENTRY_CLAMP, IconSize, Space, TAG_CELL_W, TIME_COL_W};
use kira_ui::{column, row};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::input::Enter;
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::external;
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::collate::natural_cmp;
use kira_i18n::messages::catalog::common;
use kira_i18n::{Translator, format};
use kira_markdown::{Fit, Flavour, Markdown};
use kira_query::{client, client::Keep, key::Key, key::Prefix, query::Query};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, CardVariant, InlineKind, action_button, badge, card, clamped,
    error_alert, inline_state, tool_button,
};
use kira_ui::forms::{
    ToggleSize, ToggleSpec, ToggleVariant, section_heading, toggle_button, toggle_button_tipped,
};
use kira_ui::scroll::ThumbsOf as _;
use kira_ui::style::KiraStyle as _;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{
    AddNoteArgs, DbAuditArgs, DbAuditEntry, DbAuditResult, Handover, HandoversResult, TaskArgs,
    TaskProof, TaskProofsResult, TaskTimeline, TimelineEvent, UpdateHandoverArgs,
};
use kira_wire::bridge;

use crate::plan::{PlanView, watched};
use crate::text::{keyed, keyed_with};

const TIMELINE_KEY: &str = "kira.ade.details.timeline";
const SHOW_ALL_KEY: &str = "kira.ade.details.showAll";
const DB_AUDIT_KEY: &str = "kira.ade.details.dbAudit";
/// What "Show older" widens the trail by.
const AUDIT_PAGE: i64 = 200;
struct Draft {
    editor: Entity<Editor>,
    preview: Option<Entity<Markdown>>,
    _changes: Subscription,
}

struct Editing {
    id: String,
    draft: Draft,
    /// The row's time when the edit began: the backend refuses a save over a newer row.
    seen_at: i64,
}

#[derive(Default)]
pub(crate) struct Activity {
    task: String,
    handovers: Option<(Query<HandoversResult>, Subscription)>,
    timeline: Option<(Query<TaskTimeline>, Subscription)>,
    /// Open composers, kept while the app runs.
    composers: HashMap<String, Draft>,
    adding: AsyncAction,
    adding_task: String,
    editing: Option<Editing>,
    saving: AsyncAction,
    bodies: HashMap<String, Entity<Markdown>>,
    proofs: Option<(Query<TaskProofsResult>, Subscription)>,
    proof_steps: proof::ProofSteps,
    rail: steps::Rail,
    audit: Option<(Query<DbAuditResult>, Subscription)>,
    /// 0 asks for the backend's first page.
    audit_limit: i64,
    /// The trail last read, shown while a wider page loads.
    audit_shown: Option<Arc<DbAuditResult>>,
    expanded: HashSet<String>,
    scroll: HashMap<String, ScrollHandle>,
}

fn draft(label: String, value: &str, window: &mut Window, cx: &mut Context<PlanView>) -> Draft {
    let options = EditorOptions {
        language: EditorLanguage::Markdown,
        label: label.into(),
        wrap: kira_editor::Wrap::On,
        ..EditorOptions::default()
    };
    let editor = Editor::new(options, value.to_string(), window, cx);
    // The web's note editor is a prose box: no gutter.
    editor.update(cx, |editor, cx| editor.hide_line_numbers(window, cx));
    let changes = cx.subscribe(&editor, |_, _, event: &EditorEvent, cx| {
        if matches!(event, EditorEvent::Changed) {
            cx.notify();
        }
    });
    editor.update(cx, |editor, cx| editor.focus(window, cx));
    Draft {
        editor,
        preview: None,
        _changes: changes,
    }
}

/// What the timeline dates from the task itself.
struct TaskHistory {
    created_at: i64,
    /// Id, name and arrival of each branch.
    branches: Vec<(String, String, i64)>,
}

/// The time a handover is listed at.
fn at(h: &Handover) -> i64 {
    if h.state == "draft" {
        h.updated_at
    } else {
        h.created_at
    }
}

fn author(h: &Handover) -> &'static str {
    match h.source.as_str() {
        "user" => "user",
        "child" => "child",
        "orchestrator" => "orchestrator",
        "pass" => "pass",
        _ => "agent",
    }
}

fn author_face(author: &str, cx: &App) -> (&'static str, String) {
    let (icon, key) = match author {
        "user" => ("account", "common.picker.you.label"),
        "child" => (
            "type-hierarchy-sub",
            "space.ade.orchestrator.chain.child.label",
        ),
        "orchestrator" => ("organization", "space.ade.orchestrator.badge.label"),
        "pass" => ("run-all", "space.ade.orchestrator.chain.pass.label"),
        _ => ("hubot", "common.origin.agent.label"),
    };
    (icon, keyed(key, cx))
}

fn step_label(name: &str, id: &str, cx: &App) -> String {
    match name {
        "" if id == "done" => t(cx, common::DONE_STATUS, &[]),
        "" => id.to_string(),
        name => name.to_string(),
    }
}

fn titled(key: &str, name: &str, value: String, cx: &App) -> String {
    keyed_with(key, &[(name, kira_i18n::Arg::Text(value))], cx)
}

/// The label of a message's delivery state, and what happens next for one that waits.
fn mail_keys(state: &str) -> (&'static str, Option<&'static str>) {
    match state {
        "held" => (
            "space.ade.timeline.held.label",
            Some("space.ade.timeline.held.tooltip"),
        ),
        "sent" => ("common.reviewThread.state.sent.label", None),
        "unconfirmed" => (
            "space.ade.timeline.unconfirmed.label",
            Some("space.ade.timeline.unconfirmed.tooltip"),
        ),
        "delivered" => ("space.ade.timeline.delivered.label", None),
        _ => ("space.ade.timeline.queued.label", None),
    }
}

/// A note is a note; a draft or handed row names the stages it spans.
fn title(h: &Handover, cx: &App) -> String {
    let child = || {
        if h.from_task_title.is_empty() {
            keyed("space.ade.board.newTask.label", cx)
        } else {
            h.from_task_title.clone()
        }
    };
    match h.source.as_str() {
        "child" => titled(
            "space.ade.orchestrator.chain.child.title",
            "title",
            child(),
            cx,
        ),
        "orchestrator" => {
            let name = if h.from_task_title.is_empty() {
                h.from_step_name.clone()
            } else {
                h.from_task_title.clone()
            };
            titled(
                "space.ade.orchestrator.chain.brief.title",
                "title",
                name,
                cx,
            )
        }
        "pass" => keyed("space.ade.orchestrator.chain.pass.title", cx),
        _ if h.state == "note" => keyed("space.ade.notes.entry.note.title", cx),
        _ => {
            let from = step_label(&h.from_step_name, &h.from_step_id, cx);
            if h.state == "draft" {
                titled("space.ade.handover.draftFrom.label", "from", from, cx)
            } else {
                let to = step_label(&h.to_step_name, &h.to_step_id, cx);
                let args = [
                    ("from", kira_i18n::Arg::Text(from)),
                    ("to", kira_i18n::Arg::Text(to)),
                ];
                keyed_with("space.ade.handover.fromTo.label", &args, cx)
            }
        }
    }
}

enum Entry {
    Handover(Handover),
    Event(Event),
    Proof(TaskProof),
    Audit(DbAuditEntry),
}

struct Event {
    key: String,
    kind: String,
    at: i64,
    label: String,
    url: String,
    /// The agent session behind it; empty for the user.
    session_id: String,
    record: Option<Box<TimelineEvent>>,
}

impl Entry {
    fn order(&self) -> (i64, u8, String) {
        match self {
            Self::Handover(h) => (at(h), 1, format!("handover:{}", h.id)),
            Self::Proof(p) => {
                let drawn = p.steps.iter().any(|s| s.view == "markdown");
                let rank = if drawn { 0 } else { 2 };
                (p.closed_at, rank, format!("proof:{}", p.proof_id))
            }
            Self::Audit(a) => (a.started_at, 3, format!("audit:{}", a.id)),
            Self::Event(e) => {
                let rank = if e.kind == "created" { 5 } else { 4 };
                (e.at, rank, e.key.clone())
            }
        }
    }
}

/// Newest first. In one millisecond: a proof with drawn steps, a handover, another proof, a
/// Studio action, an event, task creation.
fn chain(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by(|a, b| {
        let (a, b) = (a.order(), b.order());
        b.0.cmp(&a.0)
            .then(a.1.cmp(&b.1))
            .then_with(|| natural_cmp(&a.2, &b.2))
    });
    entries
}

pub(crate) fn relative(at_ms: i64, cx: &App) -> String {
    let translator = Translator::new(Clock::locale(cx).clone());
    format::relative(&translator, at_ms, Clock::now(cx).as_millisecond())
}

/// A message to the user about a branch opens its review.
fn open_review_button(
    r: &TimelineEvent,
    pending: bool,
    view: WeakEntity<PlanView>,
    cx: &App,
) -> Option<AnyElement> {
    if r.kind != "message" || r.to != "user" || r.branch_id.is_empty() {
        return None;
    }
    let branch = r.branch_id.clone();
    let button = action_button("ade-timeline-open-review")
        .icon("comment-discussion")
        .label(keyed("space.ade.timeline.openReview.label", cx))
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::Kira)
        .pending(pending)
        .on_press(move |window, cx| {
            view.update(cx, |this, cx| this.open_review(&branch, window, cx))
                .ok();
        });
    // Every entry's button has the testid as its id, so each needs its own parent id.
    let own = SharedString::from(r.id.clone());
    Some(div().id(own).flex_none().child(button).into_any_element())
}

/// The body of one entry under a task, headed by `head`; the caller puts it in an inset card.
pub(super) fn entry_body(head: impl IntoElement) -> gpui::Div {
    column(Space::S2).min_w_0().child(head)
}

/// The two labels of a clamped text's toggle.
pub(super) fn more_less(cx: &App) -> (SharedString, SharedString) {
    (
        t(cx, common::ACTION_SHOW_MORE_LABEL, &[]).into(),
        t(cx, common::ACTION_SHOW_LESS_LABEL, &[]).into(),
    )
}

fn reload_handovers(cx: &mut App) {
    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_HANDOVERS), cx);
}

impl PlanView {
    /// Reads the task's chain and keeps the drawn bodies in step with it.
    pub(crate) fn ensure_activity(
        &mut self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panel.activity.task != task_id {
            let args = TaskArgs {
                task_id: task_id.to_string(),
            };
            let handovers = watched!(bridge::ADE_TASK_SERVICE_HANDOVERS, &(args.clone(),), cx);
            let timeline = watched!(bridge::ADE_TASK_SERVICE_TIMELINE, &(args.clone(),), cx);
            let proofs = watched!(bridge::ADE_TASK_SERVICE_TASK_PROOFS, &(args,), cx);
            let activity = &mut self.panel.activity;
            activity.task = task_id.to_string();
            activity.handovers = handovers;
            activity.timeline = timeline;
            activity.proofs = proofs;
            activity.proof_steps.clear();
            activity.audit = None;
            activity.audit_limit = 0;
            activity.audit_shown = None;
            activity.editing = None;
            activity.saving.reset();
            activity.bodies.clear();
        }
        if self.panel.activity.audit.is_none() {
            self.read_audit(cx);
        }
        let audit = self.panel.activity.audit.as_ref();
        if let Some(read) = audit.and_then(|q| q.0.shared(cx)) {
            self.panel.activity.audit_shown = Some(read);
        }
        let open: Vec<TaskProof> = self
            .proofs(cx)
            .into_iter()
            .filter(|p| self.panel.activity.expanded.contains(&proof::expand_key(p)))
            .collect();
        self.panel.activity.proof_steps.ensure(&open, window, cx);
        let read = self.handovers(cx);
        for h in read.iter().flat_map(|d| &d.handovers) {
            let body = if author(h) == "user" {
                h.body.clone()
            } else {
                kira_markdown::hard_breaks(&h.body)
            };
            let view = self
                .panel
                .activity
                .bodies
                .entry(h.id.clone())
                .or_insert_with(|| {
                    let prefix = format!("ade-handover-body-{}", h.id);
                    cx.new(|_| Markdown::new(prefix, "", Flavour::Note, Fit::Content).flush())
                })
                .clone();
            view.update(cx, |view, cx| view.set_text(body, window, cx));
        }
        let drafts = self.panel.activity.composers.get(task_id);
        let editing = self.panel.activity.editing.as_ref().map(|e| &e.draft);
        for draft in drafts.into_iter().chain(editing) {
            if let Some(preview) = draft.preview.clone() {
                let value = draft.editor.read(cx).text(cx);
                preview.update(cx, |view, cx| view.set_text(value, window, cx));
            }
        }
    }

    fn read_audit(&mut self, cx: &mut Context<Self>) {
        let args = DbAuditArgs {
            task_id: self.panel.activity.task.clone(),
            limit: self.panel.activity.audit_limit,
        };
        self.panel.activity.audit = watched!(bridge::ADE_TASK_SERVICE_DB_AUDIT, &(args,), cx);
    }

    fn proofs(&self, cx: &App) -> Vec<TaskProof> {
        self.panel
            .activity
            .proofs
            .as_ref()
            .and_then(|q| q.0.state(cx).data)
            .map_or_else(Vec::new, |d| d.proofs.clone())
    }

    /// The task's handovers, shared with the cache.
    fn handovers(&self, cx: &App) -> Option<Arc<HandoversResult>> {
        self.panel.activity.handovers.as_ref()?.0.shared(cx)
    }

    /// When the task was made, and its branches' id, name and arrival; the board's, or the
    /// archive's once it left it.
    fn history_of(&self, task_id: &str, cx: &Context<Self>) -> Option<TaskHistory> {
        if let Some(archived) = self.archived_task(task_id, cx) {
            let branches = self.archived_branches(task_id, cx);
            let branches = branches.into_iter().map(|b| (b.id, b.name, b.added_at));
            return Some(TaskHistory {
                created_at: archived.task.created_at,
                branches: branches.collect(),
            });
        }
        let board = self.board(cx)?;
        let created_at = board.tasks.iter().find(|t| t.id == task_id)?.created_at;
        let branches = board.branches.iter().filter(|b| b.task_id == task_id);
        let branches = branches.map(|b| (b.id.clone(), b.name.clone(), b.added_at));
        Some(TaskHistory {
            created_at,
            branches: branches.collect(),
        })
    }

    fn task_events(&self, task_id: &str, cx: &Context<Self>) -> Vec<Entry> {
        let mut out = Vec::new();
        let mut push = |key: String, kind: &str, at, label, url: String, session: &str, record| {
            out.push(Entry::Event(Event {
                session_id: session.to_string(),
                key,
                kind: kind.to_string(),
                at,
                label,
                url,
                record,
            }));
        };
        let Some(history) = self.history_of(task_id, cx) else {
            return out;
        };
        let created = keyed("space.ade.details.timeline.created.label", cx);
        push(
            "created".into(),
            "created",
            history.created_at,
            created,
            String::new(),
            "",
            None,
        );
        if Persisted::read::<bool>(SHOW_ALL_KEY, cx).unwrap_or(false) {
            for (id, name, added_at) in history.branches {
                let name = if name.is_empty() {
                    t(cx, common::FIELD_BRANCH_LABEL, &[])
                } else {
                    name
                };
                let label = titled("space.ade.details.timeline.branch.label", "name", name, cx);
                let key = format!("branch:{id}");
                push(key, "branch", added_at, label, String::new(), "", None);
            }
        }
        for a in self.panel.links.artifacts(task_id, cx) {
            if a.id.is_empty() {
                continue;
            }
            let shown = [&a.title, &a.r#ref, &a.url]
                .into_iter()
                .find(|s| !s.is_empty())
                .cloned()
                .unwrap_or_default();
            let label = titled(
                "space.ade.details.timeline.artifact.label",
                "title",
                shown,
                cx,
            );
            let key = format!("artifact:{}", a.id);
            push(
                key,
                "artifact",
                a.created_at,
                label,
                a.url.clone(),
                &a.session_id,
                None,
            );
        }
        let records = self
            .panel
            .activity
            .timeline
            .as_ref()
            .and_then(|q| q.0.state(cx).data);
        for r in records.iter().flat_map(|d| &d.events) {
            let key = format!("record:{}", r.id);
            let label = line::event(r, cx);
            push(
                key,
                &r.kind,
                r.at,
                label,
                String::new(),
                &r.actor.session_id,
                Some(Box::new(r.clone())),
            );
        }
        out
    }

    pub(crate) fn activity_tab(
        &self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shows_timeline = Persisted::read::<bool>(TIMELINE_KEY, cx).unwrap_or(false);
        let mut entries: Vec<Entry> = self
            .handovers(cx)
            .iter()
            .flat_map(|d| d.handovers.iter().cloned())
            .map(Entry::Handover)
            .collect();
        entries.extend(self.proofs(cx).into_iter().map(Entry::Proof));
        let has_chain = !entries.is_empty();
        if shows_timeline {
            entries.extend(self.task_events(task_id, cx));
        }
        let shows_audit = Persisted::read::<bool>(DB_AUDIT_KEY, cx).unwrap_or(true);
        let audit = self.panel.activity.audit_shown.clone().unwrap_or_default();
        let (shown, total) = (audit.entries.len() as i64, audit.total);
        if shows_audit {
            entries.extend(audit.entries.iter().cloned().map(Entry::Audit));
        }
        let readonly = self.archived_task(task_id, cx).is_some();
        let composing = !readonly && self.panel.activity.composers.contains_key(task_id);
        let heading = self.chain_heading(task_id, shows_timeline, composing, window, cx);
        let mut body = column(Space::S2);
        if readonly {
            // No Main tab, so the links show here.
            body = body.child(div().pb(Space::S4.px()).child(self.link_strip(cx)));
        }
        body = body.child(heading);
        if composing {
            body = body.children(self.composer(task_id, cx));
        }
        if !has_chain && !composing {
            let id = task_id.to_string();
            let view = cx.weak_entity();
            let add = action_button("ade-note-add-empty")
                .icon("add")
                .label(keyed("space.ade.notes.add.label", cx))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .on_press(move |window, cx| compose(&view, id.clone(), window, cx));
            let empty = inline_state(InlineKind::Empty)
                .child(
                    div()
                        .min_w_0()
                        .child(text(keyed("space.ade.notes.empty.body", cx))),
                )
                .children((!readonly).then_some(add));
            body = body.child(mark("ade-notes-empty", empty));
        }
        for entry in chain(entries) {
            body = body.child(match entry {
                Entry::Handover(h) => self.handover_entry(&h, cx),
                Entry::Event(e) => self.event_entry(&e, task_id, cx),
                Entry::Proof(p) => self.proof_entry(&p, task_id, cx),
                Entry::Audit(a) => self.audit_entry(&a, task_id, cx),
            });
        }
        if shows_audit && total > shown {
            body = body.child(self.older_audit(shown, total, cx));
        }
        let scroll = self
            .panel
            .activity
            .scroll
            .get(task_id)
            .cloned()
            .unwrap_or_default();
        mark(
            "ade-activity-tab",
            div()
                .id(SharedString::from(format!("ade-activity-{task_id}")))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .pad_x(Space::S5)
                .pad_y(Space::S4)
                .child(mark("ade-task-chain", body))
                .thumbs_of(&scroll),
        )
        .scroll(&scroll)
        .into_any_element()
    }

    fn older_audit(&self, shown: i64, total: i64, cx: &mut Context<Self>) -> AnyElement {
        let args = [
            ("shown", kira_i18n::Arg::Count(shown)),
            ("total", kira_i18n::Arg::Count(total)),
        ];
        let label = keyed_with("space.ade.details.dbAudit.older.label", &args, cx);
        let view = cx.weak_entity();
        let older = action_button("ade-dbaudit-older")
            .icon("history")
            .label(label)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.panel.activity.audit_limit = shown + AUDIT_PAGE;
                    this.read_audit(cx);
                    cx.notify();
                })
                .ok();
            });
        div().flex().child(older).into_any_element()
    }

    /// The scroll each task's Activity tab keeps.
    pub(crate) fn keep_activity_scroll(&mut self, task_id: &str) {
        self.panel
            .activity
            .scroll
            .entry(task_id.to_string())
            .or_default();
    }

    fn chain_heading(
        &self,
        task_id: &str,
        shows_timeline: bool,
        composing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut toggle = |testid: &'static str,
                          key: &'static str,
                          glyph: &'static str,
                          label: String,
                          pressed: bool,
                          tip: Option<String>,
                          cx: &mut Context<Self>| {
            let view = cx.weak_entity();
            let spec = ToggleSpec {
                testid: testid.into(),
                label: label.into(),
                glyph: Some(glyph.into()),
                pressed,
                variant: ToggleVariant::default(),
                size: ToggleSize::Kira,
                on_press: Some(std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                    if let Err(error) = Persisted::write(key, &!pressed, cx) {
                        kira_core::log::error("persisted", "cannot store a toggle", Some(&error));
                    }
                    view.update(cx, |_, cx| cx.notify()).ok();
                })),
            };
            match tip {
                Some(tip) => toggle_button_tipped(spec, tip, window, cx).into_any_element(),
                None => toggle_button(spec, window, cx).into_any_element(),
            }
        };
        let label = t(cx, common::TIMELINE_LABEL, &[]);
        let tip = keyed("space.ade.details.timeline.toggle.tooltip", cx);
        let timeline = toggle(
            "ade-details-timeline-toggle",
            TIMELINE_KEY,
            "history",
            label,
            shows_timeline,
            Some(tip),
            cx,
        );
        let has_branches = self
            .history_of(task_id, cx)
            .is_some_and(|history| !history.branches.is_empty());
        let show_all = (shows_timeline && has_branches).then(|| {
            let pressed = Persisted::read::<bool>(SHOW_ALL_KEY, cx).unwrap_or(false);
            let label = keyed("common.action.showAll.label", cx);
            toggle(
                "ade-details-showall-toggle",
                SHOW_ALL_KEY,
                "eye",
                label,
                pressed,
                None,
                cx,
            )
        });
        let total = self
            .panel
            .activity
            .audit_shown
            .as_ref()
            .map_or(0, |a| a.total);
        let audit = (total > 0).then(|| {
            let pressed = Persisted::read::<bool>(DB_AUDIT_KEY, cx).unwrap_or(true);
            let args = [("count", kira_i18n::Arg::Count(total))];
            let label = keyed_with("space.ade.details.dbAudit.toggle.label", &args, cx);
            let tip = keyed("space.ade.details.dbAudit.toggle.tooltip", cx);
            toggle(
                "ade-details-dbaudit-toggle",
                DB_AUDIT_KEY,
                "database",
                label,
                pressed,
                Some(tip),
                cx,
            )
        });
        let add = (!composing && self.archived_task(task_id, cx).is_none()).then(|| {
            let id = task_id.to_string();
            let view = cx.weak_entity();
            let label = keyed("space.ade.notes.add.tooltip", cx);
            tool_button("ade-note-add", "add", label)
                .on_press(move |window, cx| compose(&view, id.clone(), window, cx))
        });
        let actions = row(Space::S2)
            .flex_wrap()
            .child(timeline)
            .children(show_all)
            .children(audit)
            .children(add);
        section_heading(keyed("space.ade.proof.chain.title", cx))
            .flush()
            .wrapping()
            .action(actions)
    }

    /// The editor, its preview and the two buttons of a note being written.
    fn editor_box(
        &self,
        draft: &Draft,
        testid: &'static str,
        task_id: &str,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let view = cx.weak_entity();
        let id = task_id.to_string();
        let enter_view = view.clone();
        let enter_id = id.clone();
        let input = div()
            .h(px(COMPOSER_H))
            .capture_action(move |enter: &Enter, _, cx| {
                if enter.secondary {
                    cx.stop_propagation();
                    submit(&enter_view, enter_id.clone(), editing, cx);
                }
            })
            .child(
                mark("rich-editor", div().size_full().child(draft.editor.clone()))
                    .role(Role::MultilineTextInput, SharedString::default()),
            );
        let preview = draft
            .preview
            .clone()
            .map(|preview| mark("ade-note-preview-body", div().child(preview)).into_any_element());
        let shown = draft.preview.is_some();
        let toggle = action_button(SharedString::from(format!("{testid}-preview")))
            .label(keyed("common.tab.preview.label", cx))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .pressed(shown)
            .on_press({
                let (view, id) = (view.clone(), id.clone());
                move |_, cx| {
                    view.update(cx, |this, cx| this.toggle_preview(&id, editing, cx))
                        .ok();
                }
            });
        let mut out = vec![mark(testid, input).into_any_element()];
        out.extend(preview);
        out.push(div().flex().child(toggle).into_any_element());
        out
    }

    fn toggle_preview(&mut self, task_id: &str, editing: bool, cx: &mut Context<Self>) {
        let activity = &mut self.panel.activity;
        let draft = if editing {
            activity.editing.as_mut().map(|e| &mut e.draft)
        } else {
            activity.composers.get_mut(task_id)
        };
        if let Some(draft) = draft {
            draft.preview =
                match draft.preview {
                    Some(_) => None,
                    None => Some(cx.new(|_| {
                        Markdown::new("ade-note-preview", "", Flavour::Note, Fit::Content)
                    })),
                };
            cx.notify();
        }
    }

    fn composer(&self, task_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.panel.activity.composers.get(task_id)?;
        let mine = self.panel.activity.adding_task == task_id;
        let pending = mine && self.panel.activity.adding.pending();
        let empty = draft.editor.read(cx).text(cx).trim().is_empty();
        let mut body = card(CardVariant::Inset);
        for part in self.editor_box(draft, "ade-note-composer-text", task_id, false, cx) {
            body = body.child(part);
        }
        let error = self.panel.activity.adding.error().filter(|_| mine);
        body = body.children(error_alert("ade-note-error", error.map(|e| e.to_string())));
        let view = cx.weak_entity();
        let id = task_id.to_string();
        let cancel = action_button("ade-note-cancel")
            .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::Kira)
            .on_press({
                let (view, id) = (view.clone(), id.clone());
                move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.panel.activity.composers.remove(&id);
                        cx.notify();
                    })
                    .ok();
                }
            });
        let save = action_button("ade-note-save")
            .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::Kira)
            .pending(pending)
            .disabled(empty)
            .on_press(move |_, cx| submit(&view, id.clone(), false, cx));
        body = body.child(
            kira_ui::row(Space::S4)
                .justify_end()
                .child(cancel)
                .child(save),
        );
        Some(mark("ade-note-composer", div().child(body)).into_any_element())
    }

    fn add_note(&mut self, task_id: String, cx: &mut Context<Self>) {
        let Some(draft) = self.panel.activity.composers.get(&task_id) else {
            return;
        };
        let body = draft.editor.read(cx).text(cx).to_string();
        if body.trim().is_empty() {
            return;
        }
        self.panel.activity.adding_task.clone_from(&task_id);
        let args = AddNoteArgs {
            task_id: task_id.clone(),
            body,
        };
        self.panel.activity.adding.run(
            cx,
            |this: &mut Self| &mut this.panel.activity.adding,
            |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ADD_NOTE, (args,), cx);
                async move { call.await }
            },
            move |_, this, cx| {
                this.panel.activity.composers.remove(&task_id);
                reload_handovers(cx);
            },
        );
    }

    fn save_note(&mut self, cx: &mut Context<Self>) {
        let rows = self.handovers(cx);
        let Some(editing) = &mut self.panel.activity.editing else {
            return;
        };
        let Some(row) = rows
            .iter()
            .flat_map(|d| &d.handovers)
            .find(|h| h.id == editing.id)
        else {
            return;
        };
        let body = editing.draft.editor.read(cx).text(cx).to_string();
        if body == row.body {
            self.panel.activity.editing = None;
            cx.notify();
            return;
        }
        // A refusal reloaded the row; the next save overwrites it.
        if self.panel.activity.saving.error().is_some() {
            editing.seen_at = row.updated_at;
        }
        let args = UpdateHandoverArgs {
            id: editing.id.clone(),
            body,
            updated_at: editing.seen_at,
        };
        self.panel.activity.saving.run(
            cx,
            |this: &mut Self| &mut this.panel.activity.saving,
            |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_HANDOVER, (args,), cx);
                cx.spawn(async move |_, cx| {
                    let saved = call.await;
                    cx.update(reload_handovers);
                    saved
                })
            },
            |(), this, _| this.panel.activity.editing = None,
        );
    }

    fn handover_entry(&self, h: &Handover, cx: &mut Context<Self>) -> AnyElement {
        let activity = &self.panel.activity;
        let editing = activity.editing.as_ref().filter(|e| e.id == h.id);
        let who = author(h);
        let (glyph, who_label) = author_face(who, cx);
        let chip = |id: &str, label: String| {
            badge(SharedString::from(format!("ade-note-{id}-{}", h.id))).child(text(label))
        };
        let mut head = row(Space::S4).flex_wrap().child(mark(
            "ade-note-author",
            kira_ui::row(Space::S2)
                .child(icon(glyph).sized(IconSize::Xs))
                .child(chip("author", who_label)),
        ));
        let name = title(h, cx);
        head = if h.source == "child" && !h.from_task_id.is_empty() {
            let child = h.from_task_id.clone();
            let view = cx.weak_entity();
            let link = action_button(SharedString::from(format!("ade-child-{}", h.id)))
                .label(name)
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.selected = Some(child.clone());
                        cx.notify();
                    })
                    .ok();
                });
            head.child(mark("ade-handover-child-link", div().child(link)))
        } else {
            head.child(mark("ade-handover-title", div().child(text(name))))
        };
        if h.state == "note" && !(h.from_step_name.is_empty() && h.from_step_id.is_empty()) {
            let stage = step_label(&h.from_step_name, &h.from_step_id, cx);
            let label = titled("space.ade.notes.entry.during.label", "stage", stage, cx);
            head = head.child(mark("ade-note-stage", muted_sm(label)));
        }
        if h.source == "run" {
            head = head.child(chip("run", keyed("common.action.run.label", cx)));
        }
        if h.state == "draft" {
            head = head.child(chip("draft", t(cx, common::DRAFT_STATUS, &[])));
            if h.finished {
                let label = keyed("space.ade.handover.finished.status", cx);
                head = head.child(chip("finished", label));
            }
        }
        if h.edited && h.state != "note" {
            head = head.child(chip("edited", keyed("common.state.edited.status", cx)));
        }
        head = head
            .child(kira_ui::spacer())
            .child(muted_sm(relative(at(h), cx)));
        head = head.children(self.origin_session(
            &format!("handover-{}", h.id),
            &h.task_id,
            &h.session_id,
            cx,
        ));
        if editing.is_none() && !h.body.trim().is_empty() {
            let label = keyed("space.ade.handover.copy.tooltip", cx);
            let body = h.body.clone();
            let copy = action_button(SharedString::from(format!("ade-handover-copy-{}", h.id)))
                .icon("copy")
                .name(label.clone())
                .tooltip(kira_ui::overlay::tooltip_card(label))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |_, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(body.clone()));
                });
            head = head.child(mark("ade-handover-copy", div().child(copy)));
        }
        let readonly = self.archived_task(&h.task_id, cx).is_some();
        if editing.is_none() && !readonly && h.source == "user" {
            let label = keyed("space.ade.handover.edit.tooltip", cx);
            let id = h.id.clone();
            let view = cx.weak_entity();
            let edit = action_button(SharedString::from(format!("ade-handover-edit-{}", h.id)))
                .icon("edit")
                .name(label.clone())
                .tooltip(kira_ui::overlay::tooltip_card(label))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |window, cx| edit_note(&view, &id, window, cx));
            head = head.child(mark("ade-handover-edit", div().child(edit)));
        }
        let mut body = column(Space::S3).min_w_0().child(head);
        if let Some(editing) = editing {
            for part in self.editor_box(&editing.draft, "ade-handover-text", &h.task_id, true, cx) {
                body = body.child(part);
            }
            body = body.children(error_alert(
                "ade-handover-error",
                activity.saving.error().map(|e| e.to_string()),
            ));
            let view = cx.weak_entity();
            let cancel = action_button("ade-handover-cancel")
                .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::Kira)
                .on_press({
                    let view = view.clone();
                    move |_, cx| {
                        view.update(cx, |this, cx| {
                            this.panel.activity.editing = None;
                            cx.notify();
                        })
                        .ok();
                    }
                });
            let id = h.task_id.clone();
            let save = action_button("ade-handover-save")
                .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::Kira)
                .pending(activity.saving.pending())
                .on_press(move |_, cx| submit(&view, id.clone(), true, cx));
            body = body.child(
                kira_ui::row(Space::S4)
                    .justify_end()
                    .child(cancel)
                    .child(save),
            );
        } else if h.source == "child" && h.body.trim().is_empty() {
            let label = keyed("space.ade.notes.childFinishedEmpty.label", cx);
            body = body.child(mark("ade-handover-child-empty", muted_sm(label)));
        } else if let Some(markdown) = activity.bodies.get(&h.id) {
            let id = h.id.clone();
            let expanded = activity.expanded.contains(&h.id);
            let view = cx.weak_entity();
            let labels = more_less(cx);
            let shown = clamped(
                "ade-handover-more",
                SharedString::from(format!("ade-handover-clamp-{}", h.id)),
                ENTRY_CLAMP,
                expanded,
                labels,
                mark("ade-handover-body", div().child(markdown.clone())),
                move |_, cx| {
                    view.update(cx, |this, cx| {
                        let expanded = &mut this.panel.activity.expanded;
                        if !expanded.remove(&id) {
                            expanded.insert(id.clone());
                        }
                        cx.notify();
                    })
                    .ok();
                },
            );
            body = body.child(mark("ade-handover-clamp", div().child(shown)));
        }
        let testid = match h.state.as_str() {
            "draft" => "ade-handover-draft",
            "note" => "ade-note-row",
            _ => "ade-handover-row",
        };
        card(CardVariant::Inset)
            .testid(testid)
            .child(body)
            .data("kind", "handover")
            .data("author", who)
            .data("source", h.source.clone())
            .into_any_element()
    }

    fn event_entry(&self, e: &Event, task_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let record = e.record.as_deref();
        let line_text: SharedString = e.label.clone().into();
        let mut content = row(Space::S3).flex_1().min_w_0();
        // A message's chip and sender task take a second line before they squeeze its text away.
        if record.is_some_and(|r| r.kind == "message") {
            content = content.flex_wrap();
        }
        content = if e.url.is_empty() {
            content.child(div().truncate().child(text(line_text)))
        } else {
            let url = e.url.clone();
            content.child(
                action_button(SharedString::from(format!("ade-timeline-link-{}", e.key)))
                    .label(line_text)
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Inline)
                    .on_press(move |_, cx| {
                        external::open_url(&url, cx);
                    }),
            )
        };
        if e.kind == "artifact" && !e.url.is_empty() {
            let url = e.url.clone();
            let label = keyed("space.ade.details.openExternal.tooltip", cx);
            let button = action_button("ade-details-open")
                .icon("link-external")
                .name(label.clone())
                .tooltip(kira_ui::overlay::tooltip_card(label))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::IconSm)
                .on_press(move |_, cx| {
                    external::open_url(&url, cx);
                });
            // Every entry's button has the testid as its id, so each needs its own parent id.
            let own = SharedString::from(e.key.clone());
            content = content.child(div().id(own).flex_none().child(button));
        }
        if let Some(r) = record {
            content = content.child(muted_sm(line::actor(&r.actor, cx)));
            if !r.from_title.is_empty() {
                let from = titled(
                    "space.ade.timeline.fromTask.label",
                    "title",
                    r.from_title.clone(),
                    cx,
                );
                content = content.child(muted_sm(from).truncate());
            }
            if !r.reason.is_empty() || r.off_route {
                let reason = if r.reason.is_empty() {
                    keyed("space.ade.timeline.noReason.label", cx)
                } else {
                    r.reason.clone()
                };
                content = content.child(muted_sm(reason).truncate());
            }
            if r.off_route {
                let label = keyed("space.ade.timeline.offRoute.label", cx);
                let chip = badge(SharedString::from(format!("ade-off-route-{}", r.id)))
                    .variant(kira_ui::controls::BadgeVariant::Warn)
                    .tip(keyed("space.ade.timeline.offRoute.tooltip", cx))
                    .child(text(label));
                let chip = div().flex_none().child(chip);
                content = content.child(mark("ade-timeline-off-route", chip));
            }
            if r.kind == "message" {
                let (key, hint) = mail_keys(&r.mail_state);
                let mut chip = badge(SharedString::from(format!("ade-delivery-{}", r.id)))
                    .child(text(keyed(key, cx)));
                if let Some(hint) = hint {
                    chip = chip
                        .variant(kira_ui::controls::BadgeVariant::Warn)
                        .tip(keyed(hint, cx));
                }
                content = content.child(mark("ade-timeline-delivery", div().child(chip)));
            }
        }
        let row = row(Space::S2)
            .min_w_0()
            .child(
                div()
                    .w(px(TAG_CELL_W))
                    .child(icon(line::icon(&e.kind, record)).sized(IconSize::Sm)),
            )
            .child(
                div()
                    .w(px(TIME_COL_W))
                    .child(muted_sm(relative(e.at, cx)).truncate()),
            )
            .child(content)
            .children(record.and_then(|r| {
                let pending = self
                    .reviewing
                    .get(&r.branch_id)
                    .is_some_and(AsyncAction::pending);
                open_review_button(r, pending, cx.weak_entity(), cx)
            }))
            .children(record.and_then(|r| self.undo_child(r, cx)))
            .children(self.origin_session(&e.key, task_id, &e.session_id, cx));
        let mut entry = mark("ade-details-timeline-entry", row)
            .data("kind", "event")
            .data("event", e.kind.clone());
        if let Some(r) = record {
            if r.off_route {
                entry = entry.data("off-route", "true");
            }
            let status = if r.status.is_empty() {
                &r.ended
            } else {
                &r.status
            };
            if !status.is_empty() {
                entry = entry.data("status", status.clone());
            }
        }
        entry.into_any_element()
    }

    /// Undo of a sub-task made without approval archives it, while it is still on the board.
    fn undo_child(&self, r: &TimelineEvent, cx: &mut Context<Self>) -> Option<AnyElement> {
        if r.kind != "auto.accept"
            || r.child_id.is_empty()
            || self.archived_task(&r.task_id, cx).is_some()
        {
            return None;
        }
        let board = self.board(cx)?;
        let child = board.tasks.iter().find(|t| t.id == r.child_id)?;
        let (id, name) = (child.id.clone(), child.title.clone());
        let view = cx.weak_entity();
        let undo = action_button(SharedString::from(format!("ade-timeline-undo-{}", r.id)))
            .icon("discard")
            .label(keyed("space.ade.timeline.undo.label", cx))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| {
                    this.request_archive(id.clone(), name.clone(), true, window, cx);
                })
                .ok();
            });
        Some(mark("ade-timeline-undo", div().child(undo)).into_any_element())
    }
}

fn compose(view: &WeakEntity<PlanView>, task_id: String, window: &mut Window, cx: &mut App) {
    view.update(cx, |this, cx| {
        let label = keyed("space.ade.notes.add.label", cx);
        let new = draft(label, "", window, cx);
        this.panel.activity.adding.reset();
        this.panel.activity.composers.insert(task_id, new);
        cx.notify();
    })
    .ok();
}

fn edit_note(view: &WeakEntity<PlanView>, id: &str, window: &mut Window, cx: &mut App) {
    view.update(cx, |this, cx| {
        let read = this.handovers(cx);
        let Some(row) = read.iter().flat_map(|d| &d.handovers).find(|h| h.id == id) else {
            return;
        };
        let label = keyed("space.ade.handover.edit.tooltip", cx);
        this.panel.activity.saving.reset();
        this.panel.activity.editing = Some(Editing {
            id: row.id.clone(),
            draft: draft(label, &row.body, window, cx),
            seen_at: row.updated_at,
        });
        cx.notify();
    })
    .ok();
}

fn submit(view: &WeakEntity<PlanView>, task_id: String, editing: bool, cx: &mut App) {
    view.update(cx, |this, cx| {
        if editing {
            this.save_note(cx);
        } else {
            this.add_note(task_id, cx);
        }
    })
    .ok();
}
