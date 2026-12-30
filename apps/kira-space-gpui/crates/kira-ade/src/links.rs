//! The task's links as category sections on the Main tab, and every change to them.

use kira_ui::controls::{Tone, icon_button, inked_of, note, sized_of, subtle, tint, toned_of};
use kira_ui::controls::{clipped_tip, measured};
use kira_ui::forms::{field_error, section_heading};
use kira_ui::mark::caps;
use kira_ui::scale::{
    HAIRLINE, Height, LINK_LINE_MIN_H, LINKS_FOOT, LINKS_GAP_X, Leading, Radius, Space, Width,
};
use kira_ui::{Side, column, row, ruled_row, sr_only};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    SharedString, Stateful, Styled as _, Subscription, Window, canvas, div, px,
};
use gpui_component::input::{InputEvent, InputState, Paste as PasteAction};
use kira_ade_state::links::{LinkItem, LinkSection, Origin, Tier, link_sections};
use kira_core::announce::announce;
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::external;
use kira_core::text::{filled, t};
use kira_core::view::confirm::ask_discard;
use kira_core::view::inline_edit::inline_edit;
use kira_core::view::query_state::{QueryVariant, query_failed, query_state};
use kira_i18n::Arg;
use kira_i18n::format::date_time;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, client::Keep, key::Key, key::Prefix, query::Query};
use kira_ui::controls::{BadgeVariant, InlineKind, badge, copy_button, inline_state, skeleton};
use kira_ui::controls::{DATA_FONT, LinkLook, Press, is_popup_key, link_words};
use kira_ui::forms::{InlineEdit, ToggleItem, ToggleSize, ToggleVariant, form_input, single_pick};
use kira_ui::list::{RowLook, list_row};
use kira_ui::overlay::float::Draft;
use kira_ui::overlay::nav::{Step, step};
use kira_ui::overlay::point_popover;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{
    AddLinkArgs, Artifact, ArtifactFound, ArtifactGap, ArtifactsResult, DismissFoundLinkArgs,
    EditLinkArgs, RemoveArtifactArgs, Task as TaskRecord, TaskArgs, TaskPatch, UpdateTaskArgs,
};
use kira_wire::bridge;

use crate::plan::{PlanView, watched};

const BOX_MAX: usize = 5;
const KINDS: [&str; 6] = [
    "issue",
    "changeRequest",
    "branch",
    "deployment",
    "doc",
    "link",
];

/// A section's rows in boxes of at most `BOX_MAX`, split evenly.
fn split_boxes(section: &LinkSection) -> impl Iterator<Item = (&'static str, Vec<&LinkItem>)> {
    let items: Vec<&LinkItem> = section.main.iter().chain(&section.related).collect();
    let size = items.len().div_ceil(items.len().div_ceil(BOX_MAX).max(1));
    let boxes: Vec<_> = items.chunks(size.max(1)).map(<[_]>::to_vec).collect();
    boxes.into_iter().map(|items| (section.id, items))
}

/// How many of `weights`, in order, each of `count` columns takes, for the lowest tallest column.
fn balanced(weights: &[usize], count: usize) -> Vec<usize> {
    let fill = |limit: usize| {
        let mut taken = Vec::new();
        let (mut held, mut height) = (0, 0);
        for weight in weights {
            if height + weight > limit && held > 0 {
                taken.push(held);
                (held, height) = (0, 0);
            }
            held += 1;
            height += weight;
        }
        taken.push(held);
        taken
    };
    // Weights are pixel heights: a search, not a step per pixel.
    let mut low = weights.iter().copied().max().unwrap_or(0);
    let mut high = weights.iter().sum::<usize>().max(low);
    while low < high {
        let middle = low + (high - low) / 2;
        if fill(middle).len() > count {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let mut taken = fill(low);
    taken.resize(count, 0);
    taken
}

struct AddLine {
    /// The task the line is for.
    task: String,
    input: Entity<InputState>,
    _events: Subscription,
}

#[derive(Default)]
pub(crate) struct Links {
    task: String,
    /// An archived task's links show, and take no change.
    archived: bool,
    query: Option<(Query<ArtifactsResult>, Subscription)>,
    sections: Vec<LinkSection>,
    gaps: Vec<ArtifactGap>,
    loading: bool,
    failed: Option<String>,
    /// The row whose card is open, and where.
    card: Option<(String, Point<Pixels>)>,
    editing: Option<Entity<InlineEdit>>,
    add: Option<AddLine>,
    /// The add button as last drawn: where its popover hangs.
    add_button: Rc<Cell<Bounds<Pixels>>>,
    /// A line typed and not filed yet, per task.
    drafts: HashMap<String, String>,
    /// The flow's last drawn width, which sets the column count.
    width: Rc<Cell<Pixels>>,
    known: bool,
    focus: HashMap<String, FocusHandle>,
    /// The row holding the strip's one tab stop.
    current: String,
    bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// The place and key of a row being removed: focus moves to whatever takes it.
    focus_after: Option<(usize, String)>,
}

/// One task's link writes, kept apart so that picking another task cancels none of them.
#[derive(Default)]
pub(crate) struct LinkWrites {
    adding: AsyncAction,
    writing: AsyncAction,
}

impl Links {
    /// Drops the card open on `task_id` without moving focus; another task's card stays.
    pub(crate) fn drop_card(&mut self, task_id: &str) {
        if self.task != task_id {
            return;
        }
        self.card = None;
        self.editing = None;
    }

    /// The stored links of `task_id`, while this strip reads them.
    pub(crate) fn artifacts(&self, task_id: &str, cx: &App) -> Vec<Artifact> {
        self.query
            .as_ref()
            .filter(|_| self.task == task_id)
            .and_then(|q| q.0.state(cx).data)
            .map_or_else(Vec::new, |d| d.artifacts.clone())
    }

    fn items(&self) -> impl Iterator<Item = &LinkItem> {
        self.sections
            .iter()
            .flat_map(|s| s.main.iter().chain(&s.related))
    }

    fn item(&self, key: &str) -> Option<LinkItem> {
        self.items().find(|item| item.key == key).cloned()
    }

    fn keys(&self) -> Vec<String> {
        self.items().map(|item| item.key.clone()).collect()
    }
}

fn editable(item: &LinkItem) -> bool {
    !matches!(item.origin, Origin::Detected | Origin::Found)
}

fn origin_name(origin: Origin) -> &'static str {
    match origin {
        Origin::Jira => "jira",
        Origin::Host => "host",
        Origin::Stored => "stored",
        Origin::Detected => "detected",
        Origin::Found => "found",
    }
}

fn category(id: &str) -> (Message, &'static str) {
    match id {
        "changeRequest" => (
            space::ADE_LINKS_CATEGORY_CHANGE_REQUEST_LABEL,
            "git-pull-request",
        ),
        "issue" => (space::ADE_LINKS_CATEGORY_ISSUE_LABEL, "issues"),
        "branch" => (common::MODULE_BRANCHES_LABEL, "git-branch"),
        "deployment" => (space::ADE_LINKS_CATEGORY_DEPLOYMENT_LABEL, "rocket"),
        "docs" => (space::ADE_LINKS_CATEGORY_DOCS_LABEL, "book"),
        "chat" => (space::ADE_LINKS_CATEGORY_CHAT_LABEL, "comment-discussion"),
        "design" => (space::ADE_LINKS_CATEGORY_DESIGN_LABEL, "symbol-color"),
        _ => (space::ADE_LINKS_CATEGORY_OTHER_LABEL, "link"),
    }
}

fn kind_glyph(kind: &str) -> &'static str {
    match kind {
        "changeRequest" => "git-pull-request",
        "issue" => "issues",
        "branch" => "git-branch",
        "deployment" => "rocket",
        "doc" => "file",
        _ => "link",
    }
}

fn kind_label(kind: &str, cx: &App) -> String {
    let key = match kind {
        "changeRequest" => common::GIT_HOST_CHANGE_REQUEST_LABEL,
        "issue" => space::ADE_TASK_TAB_ISSUE_LABEL,
        "branch" => common::FIELD_BRANCH_LABEL,
        "deployment" => space::ADE_ARTIFACTS_KIND_DEPLOYMENT_LABEL,
        "doc" => space::ADE_ARTIFACTS_KIND_DOC_LABEL,
        _ => space::ADE_ARTIFACTS_KIND_LINK_LABEL,
    };
    t(cx, key, &[])
}

/// The words and badge of an artifact status.
pub(crate) fn status_face(status: &str, cx: &App) -> (String, Tone) {
    let (label, tone) = match status {
        "open" => (common::ACTION_OPEN_LABEL, Tone::Info),
        "merged" => (common::MERGED_STATUS, Tone::Ok),
        "deployed" => (space::ADE_BRANCH_STATE_DEPLOYED_STATUS, Tone::Ok),
        "pushed" => (space::ADE_ARTIFACTS_STATUS_PUSHED_STATUS, Tone::Info),
        "closed" => (common::CLOSED_STATUS, Tone::Muted),
        "draft" => (common::DRAFT_STATUS, Tone::Muted),
        "local" => (space::ADE_ARTIFACTS_STATUS_LOCAL_STATUS, Tone::Muted),
        "stale" => (common::STALE_STATUS, Tone::Warn),
        _ => return (status.to_owned(), Tone::Muted),
    };
    (t(cx, label, &[]), tone)
}

fn source_label(source: &str, cx: &App) -> String {
    let message = match source {
        "task" => common::TASK_LABEL,
        "host" => common::GIT_HOST_LABEL,
        "jira" => common::PRODUCT_JIRA_LABEL,
        "git" => common::MODULE_GIT_LABEL,
        "agent" => common::ORIGIN_AGENT_LABEL,
        "user" => common::PICKER_YOU_LABEL,
        "notes" => space::ADE_LINKS_SOURCE_NOTES_LABEL,
        _ => return source.to_owned(),
    };
    t(cx, message, &[])
}

fn found_label(f: &ArtifactFound, cx: &App) -> String {
    let text = |value: &str| Arg::Text(value.to_owned());
    match (f.state.as_str(), f.from_task.is_empty()) {
        ("handed", _) => t(
            cx,
            space::ADE_LINKS_FOUND_HANDOVER_LABEL,
            &[("from", text(&f.from_step)), ("to", text(&f.to_step))],
        ),
        ("draft", _) => t(
            cx,
            space::ADE_LINKS_FOUND_DRAFT_LABEL,
            &[("step", text(&f.from_step))],
        ),
        (_, false) => t(
            cx,
            space::ADE_LINKS_FOUND_CHILD_LABEL,
            &[("task", text(&f.from_task))],
        ),
        _ => {
            let zone = Clock::zone(cx);
            let date = date_time(Clock::locale(cx), f.created_at, &zone).unwrap_or_default();
            t(
                cx,
                space::ADE_LINKS_FOUND_NOTE_LABEL,
                &[("date", Arg::Text(date))],
            )
        }
    }
}

impl PlanView {
    /// Reads the task's links and keeps rows, focus and card in step with them.
    pub(crate) fn ensure_links(
        &mut self,
        task: &TaskRecord,
        archived: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panel.links.task != task.id || self.panel.links.archived != archived {
            let args = TaskArgs {
                task_id: task.id.clone(),
            };
            let query = watched!(bridge::ADE_TASK_SERVICE_ARTIFACTS, &(args,), cx);
            self.panel.links = Links {
                task: task.id.clone(),
                archived,
                query,
                ..Links::default()
            };
        }
        let state = self.panel.links.query.as_ref().map(|q| q.0.state(cx));
        let data = state.as_ref().and_then(|s| s.data.cloned());
        let failed = state
            .as_ref()
            .and_then(|s| s.error)
            .map(kira_query::error::error_text);
        let own = self.own_urls(task, cx);
        let artifacts = data.as_ref().map_or(&[][..], |d| &d.artifacts[..]);
        let sections = link_sections(task, artifacts, &own);
        let links = &mut self.panel.links;
        links.loading = data.is_none() && failed.is_none();
        links.failed = failed;
        links.gaps = data.as_ref().map_or_else(Vec::new, |d| d.gaps.clone());
        links.sections = sections;
        let keys = links.keys();
        links.focus.retain(|key, _| keys.contains(key));
        for key in &keys {
            links
                .focus
                .entry(key.clone())
                .or_insert_with(|| cx.focus_handle());
        }
        // The first row holds the tab stop until the person moves to another.
        let stop = Some(&links.current)
            .filter(|current| keys.contains(current))
            .or_else(|| keys.first())
            .cloned()
            .unwrap_or_default();
        for (key, handle) in &mut links.focus {
            *handle = handle.clone().tab_stop(*key == stop);
        }
        if links.card.as_ref().is_some_and(|c| !keys.contains(&c.0)) {
            links.card = None;
            links.editing = None;
        }
        // A refused removal moves no focus later.
        if self
            .panel
            .link_writes
            .get(&task.id)
            .is_some_and(|w| w.writing.error().is_some())
        {
            links.focus_after = None;
        }
        if let Some((at, removed)) = &links.focus_after
            && !keys.contains(removed)
        {
            if let Some(key) = keys.get(*at).or_else(|| keys.last()) {
                links.current.clone_from(key);
                if let Some(handle) = links.focus.get(key) {
                    handle.focus(window, cx);
                }
            }
            links.focus_after = None;
        }
    }

    /// Change request URLs of the task's own branches: stored rows with these are its own.
    fn own_urls(&self, task: &TaskRecord, cx: &Context<Self>) -> Vec<String> {
        let read = self
            .queries
            .as_ref()
            .and_then(|q| q.change_requests.shared(cx));
        task.branch_ids
            .iter()
            .filter_map(|id| read.as_ref()?.branches.get(id).map(|r| r.url.clone()))
            .filter(|url| !url.is_empty())
            .collect()
    }

    /// Hangs the card from its link's row, however it was asked for.
    fn open_card(&mut self, key: &str, cx: &mut Context<Self>) {
        let at = self
            .panel
            .links
            .bounds
            .borrow()
            .get(key)
            .map_or_else(Point::default, |b| b.bottom_left());
        self.panel.links.card = Some((key.to_owned(), at));
        self.panel.links.editing = None;
        cx.notify();
    }

    fn close_card(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((key, _)) = self.panel.links.card.take()
            && refocus
            && let Some(handle) = self.panel.links.focus.get(&key)
        {
            handle.focus(window, cx);
        }
        self.panel.links.editing = None;
        cx.notify();
    }

    /// Opens a link in the browser; one without a URL shows its card.
    fn open_link(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(item) = self.panel.links.item(key) else {
            return;
        };
        if item.url.is_empty() {
            self.open_card(key, cx);
        } else {
            external::open_url(&item.url, cx);
        }
    }

    fn link_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let links = &self.panel.links;
        let keys = links.keys();
        let Some(at) = keys.iter().position(|key| {
            links
                .focus
                .get(key)
                .is_some_and(|handle| handle.is_focused(window))
        }) else {
            return;
        };
        if event.keystroke.key == "escape" && links.card.is_some() {
            cx.stop_propagation();
            self.close_card(true, window, cx);
            return;
        }
        let key = keys[at].clone();
        let Some(item) = links.item(&key) else {
            return;
        };
        let count = keys.len();
        let stroke = &event.keystroke;
        // An archived task's links take no change.
        let changes = !self.panel.links.archived;
        let target = match stroke.key.as_str() {
            _ if is_popup_key(stroke) => {
                self.open_card(&key, cx);
                None
            }
            key if Step::of_key(key).is_some() => {
                Step::of_key(key).and_then(|to| step(&vec![true; count], Some(at), to))
            }
            "enter" => {
                self.open_link(&key, cx);
                None
            }
            "space" => {
                self.open_card(&key, cx);
                None
            }
            "f2" if changes && editable(&item) => {
                self.open_card(&key, cx);
                self.edit_link(&item, window, cx);
                None
            }
            "delete" | "backspace" if changes && editable(&item) => {
                self.panel.links.focus_after = Some((at, key));
                self.commit_link(&item, String::new(), cx);
                None
            }
            "v" if changes && (stroke.modifiers.control || stroke.modifiers.platform) => {
                if let Some(pasted) = cx.read_from_clipboard().and_then(|c| c.text())
                    && !pasted.trim().is_empty()
                {
                    self.open_link_add(window, cx);
                    self.file_line(&pasted, window, cx);
                }
                None
            }
            _ if stroke.key_char.as_deref() == Some("+") => {
                self.open_link_add(window, cx);
                None
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(next) = target {
            let key = keys[next].clone();
            if let Some(handle) = self.panel.links.focus.get(&key) {
                handle.focus(window, cx);
            }
            self.panel.links.current = key;
            cx.notify();
        }
    }

    fn open_link_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.links.archived {
            return;
        }
        if self.panel.links.add.is_some() {
            return;
        }
        let placeholder = t(cx, space::ADE_DETAILS_ADD_LINE_PLACEHOLDER, &[]);
        let task = self.panel.links.task.clone();
        let held = self.panel.links.drafts.get(&task).cloned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(held.unwrap_or_default())
        });
        let events = cx.subscribe_in(
            &input,
            window,
            |this, input, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let line = input.read(cx).value().to_string();
                    this.file_line(&line, window, cx);
                }
                InputEvent::Change => {
                    if !input.read(cx).value().is_empty() {
                        this.panel.links.known = false;
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        // After the popover takes focus as it opens.
        let focused = input.clone();
        window.defer(cx, move |window, cx| {
            window.defer(cx, move |window, cx| {
                focused.update(cx, |input, cx| input.focus(window, cx));
            });
        });
        self.panel.links.known = false;
        if let Some(writes) = self.panel.link_writes.get_mut(&self.panel.links.task) {
            writes.adding.reset();
        }
        self.panel.links.add = Some(AddLine {
            task,
            input,
            _events: events,
        });
        cx.notify();
    }

    /// Files each line of `raw` in order; the input keeps the text until all are filed.
    fn file_line(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        let lines = filled(raw.lines());
        if self.panel.links.archived || lines.is_empty() {
            return;
        }
        let task_id = self.panel.links.task.clone();
        let writes = self.panel.link_writes.entry(task_id.clone()).or_default();
        if writes.adding.pending() {
            return;
        }
        if let Some(add) = &self.panel.links.add {
            let value = lines.join(" ");
            add.input
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        let handle = window.window_handle();
        let (key, sent) = (task_id.clone(), task_id.clone());
        writes.adding.run(
            cx,
            move |this: &mut Self| {
                &mut this
                    .panel
                    .link_writes
                    .entry(key.clone())
                    .or_default()
                    .adding
            },
            move |cx| {
                // One at a time: the server files them in the order the calls arrive.
                cx.spawn(async move |_, cx| {
                    let mut known = true;
                    for text in lines {
                        let args = AddLinkArgs {
                            task_id: sent.clone(),
                            text,
                        };
                        let call = cx.update(|cx| {
                            client::call(bridge::ADE_TASK_SERVICE_ADD_LINK, (args,), cx)
                        });
                        known &= call.await?.filed == "known";
                    }
                    Ok(known)
                })
            },
            move |known, this, cx| {
                refetch(cx);
                this.panel.links.drafts.remove(&task_id);
                if this.panel.links.task != task_id {
                    return;
                }
                this.panel.links.known = known;
                let Some(input) = this.panel.links.add.as_ref().map(|a| a.input.clone()) else {
                    return;
                };
                handle
                    .update(cx, |_, window, cx| {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                    })
                    .ok();
            },
        );
        cx.notify();
    }

    /// Closes the add popover; its line waits for the task's next opening.
    fn close_link_add(&mut self, cx: &mut Context<Self>) {
        if let Some(add) = self.panel.links.add.take() {
            let line = add.input.read(cx).value().to_string();
            if line.is_empty() {
                self.panel.links.drafts.remove(&add.task);
            } else {
                self.panel.links.drafts.insert(add.task, line);
            }
        }
        cx.notify();
    }

    /// Saves one link's edit; empty text removes it.
    fn commit_link(&mut self, item: &LinkItem, value: String, cx: &mut Context<Self>) {
        let task_id = self.panel.links.task.clone();
        let item = item.clone();
        self.write_links(cx, move |cx| write_link(task_id, &item, value, cx));
    }

    fn write_links<F>(&mut self, cx: &mut Context<Self>, work: impl FnOnce(&mut Context<Self>) -> F)
    where
        F: Future<Output = Result<(), kira_query::client::CallError>> + 'static,
    {
        if self.panel.links.archived {
            return;
        }
        let key = self.panel.links.task.clone();
        let writes = self.panel.link_writes.entry(key.clone()).or_default();
        writes.writing.run(
            cx,
            move |this: &mut Self| {
                &mut this
                    .panel
                    .link_writes
                    .entry(key.clone())
                    .or_default()
                    .writing
            },
            work,
            |(), _, cx| refetch(cx),
        );
        cx.notify();
    }

    fn edit_link(&mut self, item: &LinkItem, window: &mut Window, cx: &mut Context<Self>) {
        let label = t(cx, space::ADE_DETAILS_LINK_ARIA, &[]);
        let task_id = self.panel.links.task.clone();
        let committed = item.clone();
        let view = cx.weak_entity();
        let edit = inline_edit(
            ("ade-links-edit-input", label),
            &item.edit_text,
            move |value, cx| {
                let call = write_link(task_id.clone(), &committed, value, cx);
                let view = view.clone();
                cx.spawn(async move |cx| {
                    call.await.map_err(|error| {
                        SharedString::from(kira_query::error::error_text(&error))
                    })?;
                    view.update(cx, |this, cx| {
                        refetch(cx);
                        this.panel.links.editing = None;
                        cx.notify();
                    })
                    .ok();
                    Ok(())
                })
            },
            |this: &mut Self, window, cx| {
                // Back to the row, whose Escape closes the card.
                if let Some((key, _)) = &this.panel.links.card
                    && let Some(handle) = this.panel.links.focus.get(key)
                {
                    handle.focus(window, cx);
                }
                this.panel.links.editing = None;
                cx.notify();
            },
            |field| field.allow_empty(true).commits_on_blur(false),
            window,
            cx,
        );
        let focused = edit.clone();
        window.defer(cx, move |window, cx| {
            window.defer(cx, move |window, cx| {
                focused.update(cx, |edit, cx| edit.focus(window, cx));
            });
        });
        self.panel.links.editing = Some(edit);
        cx.notify();
    }

    fn set_kind(&mut self, item: &LinkItem, kind: &'static str, cx: &mut Context<Self>) {
        let Some(id) = item.artifact_id.clone() else {
            return;
        };
        if kind == item.kind {
            return;
        }
        let args = EditLinkArgs {
            task_id: self.panel.links.task.clone(),
            slot: "stored".to_owned(),
            id,
            text: String::new(),
            kind: kind.to_owned(),
        };
        self.write_links(cx, move |cx| {
            let call = client::call(bridge::ADE_TASK_SERVICE_EDIT_LINK, (args,), cx);
            async move { call.await.map(drop) }
        });
    }

    /// Files a found link as a main link, as a paste would.
    fn promote(&mut self, item: &LinkItem, cx: &mut Context<Self>) {
        let text = if item.title.is_empty() || item.title == item.url {
            item.url.clone()
        } else {
            format!("{} {}", item.title, item.url)
        };
        let args = AddLinkArgs {
            task_id: self.panel.links.task.clone(),
            text,
        };
        self.write_links(cx, move |cx| {
            let call = client::call(bridge::ADE_TASK_SERVICE_ADD_LINK, (args,), cx);
            async move { call.await.map(drop) }
        });
    }

    fn dismiss(&mut self, item: &LinkItem, cx: &mut Context<Self>) {
        let args = DismissFoundLinkArgs {
            task_id: self.panel.links.task.clone(),
            url: item.url.clone(),
        };
        self.write_links(cx, move |cx| {
            let call = client::call(bridge::ADE_TASK_SERVICE_DISMISS_FOUND_LINK, (args,), cx);
            async move { call.await }
        });
    }

    pub(crate) fn link_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let links = &self.panel.links;
        let view = cx.entity();
        let title = t(cx, space::ADE_DETAILS_LINKS_TITLE, &[]);
        let add_button = links.add_button.clone();
        let open = view.clone();
        let label = t(cx, space::ADE_DETAILS_ADD_LINE_ARIA, &[]);
        let add = icon_button("ade-links-add", "add", label)
            .on_press(move |window, cx| open.update(cx, |this, cx| this.open_link_add(window, cx)));
        let heading = (!links.archived).then(|| measured(add_button, add));
        let head = mark(
            "ade-links-title",
            heading
                .into_iter()
                .fold(section_heading(title).flush(), |head, add| head.action(add)),
        );
        let gaps = (!links.gaps.is_empty()).then(|| {
            let lines = links.gaps.iter().map(|gap| {
                let source = ("source", Arg::Text(gap.source.clone()));
                let words = if gap.repo.is_empty() {
                    t(cx, space::ADE_ARTIFACTS_GAP_NO_REPO_BODY, &[source])
                } else {
                    let repo = ("repo", Arg::Text(gap.repo.clone()));
                    t(cx, space::ADE_ARTIFACTS_GAP_BODY, &[source, repo])
                };
                mark("ade-links-gap", div().child(text(words)))
            });
            mark(
                "ade-links-gaps",
                toned_of(Tone::Warn, div().children(lines)),
            )
        });
        let writes = self.panel.link_writes.get(&links.task);
        let failed = writes.and_then(|w| w.writing.error()).map(|error| {
            mark(
                "ade-links-error",
                div().child(inline_state(InlineKind::Error).child(text(error.to_string()))),
            )
        });
        let hint = (!links.sections.is_empty()).then(|| {
            let words = t(cx, space::ADE_LINKS_ROW_HINT, &[]);
            mark("ade-links-hint", sr_only(words))
        });
        let flow = self.flow(cx);
        let pending = links.loading.then(|| {
            mark(
                "ade-links-loading",
                div().child(mark(
                    "ade-links-skeleton",
                    div().child(skeleton(Width::W24.px(), Space::S6.px())),
                )),
            )
        });
        let query_error = links
            .query
            .as_ref()
            .and_then(|q| q.0.state(cx).error)
            .map(|error| {
                let failed = query_failed(error, |_, cx| {
                    let read = Prefix::method(bridge::ADE_TASK_SERVICE_ARTIFACTS);
                    client::invalidate(&read, cx);
                });
                query_state(QueryVariant::Inline, failed, cx).element()
            });
        let empty =
            (!links.loading && links.failed.is_none() && links.sections.is_empty()).then(|| {
                let words = format!(
                    "{} {}",
                    t(cx, space::ADE_DETAILS_EMPTY_BODY, &[]),
                    t(cx, space::ADE_LINKS_EMPTY_HINT, &[])
                );
                mark(
                    "ade-links-empty",
                    div().child(inline_state(InlineKind::Empty).child(text(words))),
                )
            });
        mark(
            "ade-links",
            column(Space::S1)
                .child(head)
                .children(gaps)
                .children(failed)
                .children(hint)
                .child(mark("ade-links-flow", flow.mt(Space::S2.px())))
                .children(pending)
                .children(query_error)
                .children(empty)
                .children(self.link_add_popover(cx))
                .children(self.card_popover(cx)),
        )
        .data("mode", if links.archived { "view" } else { "edit" })
        .into_any_element()
    }

    /// The sections in columns of at least `W50`, filled in order and balanced by height.
    fn flow(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let links = &self.panel.links;
        let measured = links.width.get();
        let gap = LINKS_GAP_X;
        let count = ((f32::from(measured) + gap) / (f32::from(Width::W50.px()) + gap))
            .floor()
            .max(1.0) as usize;
        // Drawn heights, as the web balances: a tier's block adds its pad, so two tiers of one row
        // stand taller than two rows of one tier.
        let line = f32::from(Leading::L18.px()) + LINK_LINE_MIN_H + 2.0 * f32::from(Space::S1.px());
        let block = 2.0 * f32::from(Space::S3.px()) + 2.0 * HAIRLINE;
        let head = f32::from(Height::Control.px()) + f32::from(Space::S2.px()) + LINKS_FOOT;
        // Columns break between boxes, as the web's, so a long section's boxes stand side by side.
        let boxes: Vec<(&'static str, Vec<&LinkItem>)> =
            links.sections.iter().flat_map(split_boxes).collect();
        let weights: Vec<usize> = boxes
            .iter()
            .map(|(_, items)| {
                let main = items.iter().any(|item| item.tier == Tier::Main);
                let related = items.iter().any(|item| item.tier == Tier::Related);
                let tiers = usize::from(main) + usize::from(related);
                (line * items.len() as f32 + block * tiers as f32 + head).ceil() as usize
            })
            .collect();
        // A definite width: a flex pass would cut the words at a width that is never drawn.
        let each = (f32::from(measured) - gap * (count - 1) as f32) / count as f32;
        let mut boxes = boxes.iter();
        let columns: Vec<Div> = balanced(&weights, count)
            .into_iter()
            .map(|taken| {
                let held: Vec<_> = boxes.by_ref().take(taken).collect();
                let sections = held.chunk_by(|a, b| a.0 == b.0).map(|run| {
                    let drawn: Vec<AnyElement> = run
                        .iter()
                        .map(|(id, items)| self.link_box(id, items, cx))
                        .collect();
                    mark("ade-links-section", column(Space::S0).children(drawn))
                        .data("category", run[0].0)
                        .into_any_element()
                });
                let column = column(Space::S0).children(sections.collect::<Vec<_>>());
                if each > 0.0 {
                    column.w(px(each)).flex_none()
                } else {
                    column.flex_1().min_w_0()
                }
            })
            .collect();
        let width = links.width.clone();
        let view = cx.entity_id();
        let probe = canvas(
            move |bounds, _, cx| {
                if width.replace(bounds.size.width) != bounds.size.width {
                    cx.defer(move |cx| cx.notify(view));
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .id("ade-links-keys")
            .relative()
            .flex()
            .w_full()
            .items_start()
            .gap_x(px(gap))
            .capture_key_down(cx.listener(Self::link_key))
            .child(probe)
            .children(columns)
    }

    /// One box of a section, under the section's header.
    fn link_box(&self, id: &str, items: &[&LinkItem], cx: &mut Context<Self>) -> AnyElement {
        let (title, glyph) = category(id);
        let title = t(cx, title, &[]);
        let head = row(Space::S3)
            .mb(Space::S2.px())
            .whitespace_nowrap()
            .text_scale(TextSize::Sm)
            .line_height(Leading::L18.px())
            .text_color(colours::FG_SUBTLE.hsla())
            .child(icon(glyph).ink(colours::FG_MUTED.hsla()))
            .child(div().min_w_0().truncate().child(caps(title)));
        let blocks = [Tier::Main, Tier::Related].into_iter().filter_map(|tier| {
            let rows: Vec<AnyElement> = items
                .iter()
                .filter(|item| item.tier == tier)
                .map(|item| self.link_row(item, cx))
                .collect();
            if rows.is_empty() {
                return None;
            }
            let block = kira_ui::column(Space::S0).pad(Space::S3).framed();
            Some(if tier == Tier::Main {
                mark(
                    "ade-links-main",
                    block
                        .round(Radius::Md)
                        .border_color(colours::BORDER.hsla())
                        .children(rows),
                )
                .into_any_element()
            } else {
                mark(
                    "ade-links-related",
                    block.border_color(tint(colours::BG, 0.0)).children(rows),
                )
                .into_any_element()
            })
        });
        mark(
            "ade-links-box",
            kira_ui::column(Space::S0)
                .pb(px(LINKS_FOOT))
                .child(mark("ade-links-section-title", head))
                .children(blocks),
        )
        .into_any_element()
    }

    fn link_row(&self, item: &LinkItem, cx: &mut Context<Self>) -> AnyElement {
        let links = &self.panel.links;
        let main = item.tier == Tier::Main;
        let open = links.card.as_ref().is_some_and(|c| c.0 == item.key);
        let state = (main && !item.status.is_empty()).then(|| status_face(&item.status, cx));
        let host = if item.face.host_kind == "jira" {
            t(cx, common::PRODUCT_JIRA_LABEL, &[])
        } else {
            item.face.host.clone()
        };
        let line = |left: AnyElement, right: Option<AnyElement>| {
            div()
                .flex()
                .justify_between()
                .gap_by(Space::S4)
                .child(left)
                .children(right)
        };
        let primary = div()
            .min_w_0()
            .line_height(Leading::L18.px())
            .when(item.face.mono, |el| el.font_family(DATA_FONT))
            .child(clipped_tip(
                format!("ade-links-primary-{}", item.key),
                item.face.primary.clone(),
            ));
        let primary = mark("ade-links-row-primary", primary).into_any_element();
        let state = state.map(|(words, tone)| {
            let words = note(tone, words).flex_none();
            mark("ade-links-row-state", words).into_any_element()
        });
        let mono_host = !matches!(item.face.host_kind.as_str(), "repo" | "jira");
        let host = div()
            .min_w_0()
            .when(mono_host, |el| el.font_data())
            .child(clipped_tip(format!("ade-links-host-{}", item.key), host));
        let host = mark("ade-links-row-host", host)
            .data("host-kind", item.face.host_kind.clone())
            .into_any_element();
        let secondary = (!item.face.secondary.is_empty()).then(|| {
            let words = kira_ui::controls::data_text(item.face.secondary.clone()).flex_none();
            mark("ade-links-row-secondary", words).into_any_element()
        });
        let bounds = links.bounds.clone();
        let key = item.key.clone();
        let anchor = canvas(
            move |at, _, _| {
                bounds.borrow_mut().insert(key, at);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let handle = links
            .focus
            .get(&item.key)
            .cloned()
            .unwrap_or_else(|| cx.focus_handle());
        let view = cx.weak_entity();
        let click = item.key.clone();
        let menu_view = cx.weak_entity();
        let menu = item.key.clone();
        let mut lines = div().flex().flex_col().child(line(primary, state)).child(
            line(host, secondary)
                .min_h(px(LINK_LINE_MIN_H))
                .text_scale(TextSize::Sm)
                .line_height(Leading::L16H.px())
                .text_color(colours::FG_SUBTLE.hsla()),
        );
        if !main {
            lines = lines.text_color(colours::FG_MUTED.hsla());
        }
        let row = list_row("ade-links-row", item.face.primary.clone())
            .focus_key(format!("ade-link:{}", item.key))
            .focus_handle(&handle)
            .look(RowLook {
                hover: Some(colours::BG_ELEVATED.hsla()),
                focus: Some(colours::BG_ELEVATED.hsla()),
                radius: Some(Radius::Sm),
                pad_y: Some(Space::S2),
                ..RowLook::default()
            })
            .expanded(open)
            .row_menu(move |_, _, cx| {
                menu_view
                    .update(cx, |this, cx| this.open_card(&menu, cx))
                    .ok();
            })
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.panel.links.current.clone_from(&click);
                    this.open_link(&click, cx);
                })
                .ok();
            })
            // The card popover hangs from the row's own box, not its padded content.
            .leading(kira_ui::ring_over(open, anchor))
            .body(lines)
            .data("tier", if main { "main" } else { "related" })
            .data("category", item.category.clone())
            .data("origin", origin_name(item.origin))
            .data("kind", item.kind.to_string())
            .data("mono", if item.face.mono { "true" } else { "false" })
            .data("url", item.url.clone())
            .data("key", item.key.clone())
            .data("describedby", "ade-links-hint");
        row.into_any_element()
    }

    fn link_add_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let links = &self.panel.links;
        let add = links.add.as_ref()?;
        let view = cx.entity();
        let paste = cx.entity();
        let known = links.known.then(|| {
            let words = t(cx, space::ADE_DETAILS_ADD_LINE_KNOWN_BODY, &[]);
            mark("ade-links-paste-known", subtle(words))
        });
        let writes = self.panel.link_writes.get(&links.task);
        let error = writes
            .and_then(|w| w.adding.error())
            .map(|error| field_error("ade-links-paste-error", error.to_string()));
        let input = add.input.clone();
        let body = column(Space::S2)
            .capture_action(move |_: &PasteAction, window, cx| {
                if !input.read(cx).value().is_empty() {
                    return;
                }
                let Some(pasted) = cx.read_from_clipboard().and_then(|c| c.text()) else {
                    return;
                };
                cx.stop_propagation();
                paste.update(cx, |this, cx| this.file_line(&pasted, window, cx));
            })
            .child(form_input("ade-links-paste", &add.input))
            .children(known)
            .children(error);
        let opener = links.add_button.clone();
        Some(
            point_popover("ade-links-add-popover", opener.get().bottom_left())
                .draft(Draft::Kept)
                .toggle(opener)
                .on_close(move |_, cx| view.update(cx, |this, cx| this.close_link_add(cx)))
                .child(body)
                .into_any_element(),
        )
    }

    fn card_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (key, at) = self.panel.links.card.as_ref()?;
        let item = self.panel.links.item(key)?;
        let view = cx.entity();
        let mut popover = point_popover("ade-links-card", *at)
            .width(f32::from(Width::W80.px()))
            .draft(self.card_draft(cx))
            .on_close(move |window, cx| {
                view.update(cx, |this, cx| this.close_card(true, window, cx));
            })
            .child(mark("ade-links-card-body", self.card_body(&item, cx)));
        // A row without a URL opens its card: pressing it again closes it.
        let drawn = self.panel.links.bounds.borrow().get(key).copied();
        if let Some(row) = drawn.filter(|_| item.url.is_empty()) {
            popover = popover.toggle(Rc::new(Cell::new(row)));
        }
        Some(popover.into_any_element())
    }

    /// A changed field is asked about before the card drops it.
    fn card_draft(&self, cx: &mut Context<Self>) -> Draft {
        let Some(edit) = self.panel.links.editing.clone() else {
            return Draft::None;
        };
        let view = cx.entity();
        Draft::Asks {
            // Read when the dismissal comes: typing redraws the field, not this view.
            dirty: true,
            on_discard: Rc::new(move |window, cx| {
                let close = {
                    let (view, handle) = (view.clone(), window.window_handle());
                    move |cx: &mut App| {
                        cx.defer(move |cx| {
                            handle
                                .update(cx, |_, window, cx| {
                                    view.update(cx, |this, cx| this.close_card(true, window, cx));
                                })
                                .ok();
                        });
                    }
                };
                if edit.read(cx).is_changed() {
                    ask_discard(window, cx, close);
                } else {
                    close(cx);
                }
            }),
        }
    }

    fn card_body(&self, item: &LinkItem, cx: &mut Context<Self>) -> gpui::Div {
        let body = column(Space::S3);
        if let Some(edit) = &self.panel.links.editing {
            return body.child(edit.clone());
        }
        let title = if item.title.is_empty() {
            item.label.clone()
        } else {
            item.title.clone()
        };
        let url = item.url.clone();
        let heading = if url.is_empty() {
            div()
                .flex_1()
                .min_w_0()
                .clamp_lines(2)
                .child(text(title))
                .into_any_element()
        } else {
            let key = format!("ade-links-card-title:{url}");
            let focus = self.stop(key.clone(), cx);
            let opened = url.clone();
            let view = cx.entity();
            let open: Press = Rc::new(move |window, cx| {
                external::open_url(&opened, cx);
                view.update(cx, |this, cx| this.close_card(true, window, cx));
            });
            let look = LinkLook::Heading;
            link_words("ade-links-card-open", key, title, look, &focus, open).into_any_element()
        };
        let status = (!item.status.is_empty()).then(|| {
            let (words, tone) = status_face(&item.status, cx);
            badge("ade-links-card-status")
                .variant(BadgeVariant::from(tone))
                .label(words)
        });
        let facts = div()
            .flex()
            .gap_by(Space::S4)
            .children(
                (!item.repo.is_empty())
                    .then(|| mark("ade-links-card-repo", div().child(text(item.repo.clone())))),
            )
            .children((!item.source.is_empty()).then(|| {
                let words = source_label(&item.source, cx);
                mark("ade-links-card-source", div().child(text(words)))
            }));
        let found = (item.origin == Origin::Found).then(|| {
            let title = t(cx, space::ADE_LINKS_FOUND_TITLE, &[]);
            let lines = item.found_in.iter().enumerate().map(|(at, f)| {
                let words = found_label(f, cx);
                let line = div().truncate().child(text(words.clone()));
                mark(format!("ade-links-card-source-{at}"), line).role(gpui::Role::ListItem, words)
            });
            mark(
                "ade-links-card-found",
                kira_ui::column(Space::S0)
                    .child(kira_ui::controls::subtle(title))
                    .children(lines.collect::<Vec<_>>()),
            )
        });
        let changes = !self.panel.links.archived;
        let kinds = (changes && editable(item) && item.origin == Origin::Stored).then(|| {
            let items: Vec<_> = KINDS
                .into_iter()
                .map(|kind| ToggleItem {
                    value: kind.into(),
                    label: kind_label(kind, cx).into(),
                    icon: Some(kind_glyph(kind).into()),
                })
                .collect();
            let view = cx.entity();
            let picked = item.clone();
            let id = "ade-links-card-kind";
            single_pick(id, items, item.kind.clone(), move |value, _, cx| {
                if let Some(kind) = KINDS.into_iter().find(|k| value == *k) {
                    view.update(cx, |this, cx| this.set_kind(&picked, kind, cx));
                }
            })
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::Kira)
            .icon_only()
        });
        let origin = self.origin_session(
            &format!("link-{}", item.key),
            &self.panel.links.task.clone(),
            &item.session_id,
            cx,
        );
        let facts = facts.child(kira_ui::spacer()).children(origin);
        let mut title_mark = mark("ade-links-card-title", heading);
        // The heading that opens a link says where it leads.
        if !url.is_empty() {
            title_mark = title_mark.data("href", url.clone());
        }
        body.child(
            div()
                .flex()
                .gap_by(Space::S4)
                .child(title_mark)
                .children(status),
        )
        .children((!url.is_empty()).then(|| {
            let url = clipped_tip(format!("ade-links-url-{}", item.key), url);
            let url = toned_of(Tone::Muted, url)
                .text_scale(TextSize::Sm)
                .font_data();
            mark("ade-links-card-url", url.min_w_0())
        }))
        .child(sized_of(TextSize::Sm, inked_of(colours::FG_MUTED, facts)))
        .children(found)
        .children(kinds.map(|kinds| row(Space::S0).child(kinds)))
        .child(self.card_actions(item, cx))
    }

    fn card_actions(&self, item: &LinkItem, cx: &mut Context<Self>) -> gpui::Div {
        let button = |testid: &'static str, glyph: &'static str, label: String| {
            icon_button(testid, glyph, label)
        };
        let act = |run: fn(&mut Self, &LinkItem, &mut Window, &mut Context<Self>),
                   cx: &mut Context<Self>| {
            let view = cx.entity();
            let item = item.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| run(this, &item, window, cx));
            }
        };
        let mut row = ruled_row(Side::Top, Space::S2, None).pt(Space::S2.px());
        if !item.url.is_empty() {
            let open = item.url.clone();
            let label = t(cx, common::ACTION_OPEN_LABEL, &[]);
            let view = cx.entity();
            row = row.child(button("ade-details-open", "link-external", label).on_press(
                move |window, cx| {
                    external::open_url(&open, cx);
                    view.update(cx, |this, cx| this.close_card(true, window, cx));
                },
            ));
            let name = ("label", Arg::Text(item.label.clone()));
            let label = t(cx, space::ADE_LINK_COPY_TOOLTIP, &[name]);
            let url = item.url.clone();
            let copy = copy_button("ade-links-card-copy", label, move |_| url.clone())
                .on_copied(|_, cx| announce(t(cx, common::COPY_COPIED_ANNOUNCE, &[]), cx));
            // Its own id per link, so one link's check mark never shows on another.
            let own = SharedString::from(item.key.clone());
            row = row.child(div().id(own).flex_none().child(copy));
        }
        let changes = !self.panel.links.archived;
        if changes && item.origin == Origin::Found {
            let label = t(cx, space::ADE_LINKS_FOUND_PROMOTE_TOOLTIP, &[]);
            row = row.child(
                button("ade-links-card-promote", "add", label)
                    .on_press(act(|this, item, _, cx| this.promote(item, cx), cx)),
            );
            let label = t(cx, common::ACTION_DISMISS_LABEL, &[]);
            row = row.child(
                button("ade-links-card-dismiss", "eye-closed", label)
                    .on_press(act(|this, item, _, cx| this.dismiss(item, cx), cx)),
            );
        }
        if changes && editable(item) {
            let label = t(cx, common::ACTION_EDIT_LABEL, &[]);
            row = row.child(button("ade-links-card-edit", "edit", label).on_press(act(
                |this, item, window, cx| this.edit_link(item, window, cx),
                cx,
            )));
            let label = t(cx, common::ACTION_REMOVE_LABEL, &[]);
            row = row.child(
                button("ade-links-card-remove", "close", label).on_press(act(
                    |this, item, _, cx| this.commit_link(item, String::new(), cx),
                    cx,
                )),
            );
        }
        row
    }
}

/// Reads the links again after a write.
fn refetch(cx: &mut App) {
    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_ARTIFACTS), cx);
}

/// The write an edit of `item` to `value` makes; empty text removes the link.
fn write_link(
    task_id: String,
    item: &LinkItem,
    value: String,
    cx: &mut App,
) -> impl Future<Output = Result<(), kira_query::client::CallError>> + use<> {
    let value = value.trim().to_owned();
    let patch = |patch: TaskPatch| UpdateTaskArgs {
        task_id: task_id.clone(),
        patch,
    };
    let mut update = None;
    let mut remove = None;
    let mut edit = None;
    match item.origin {
        Origin::Jira if value.is_empty() => {
            update = Some(patch(TaskPatch {
                clear_jira: true,
                ..TaskPatch::default()
            }));
        }
        Origin::Host if value.is_empty() => {
            update = Some(patch(TaskPatch {
                host_url: Some(String::new()),
                ..TaskPatch::default()
            }));
        }
        _ if value.is_empty() => {
            remove = item.artifact_id.clone().map(|id| RemoveArtifactArgs {
                task_id: task_id.clone(),
                id,
            });
        }
        Origin::Detected | Origin::Found => {}
        origin => {
            edit = Some(EditLinkArgs {
                task_id: task_id.clone(),
                slot: origin_name(origin).to_owned(),
                id: item.artifact_id.clone().unwrap_or_default(),
                text: value,
                kind: String::new(),
            });
        }
    }
    let update = update.map(|args| client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx));
    let remove =
        remove.map(|args| client::call(bridge::ADE_TASK_SERVICE_REMOVE_ARTIFACT, (args,), cx));
    let edit = edit.map(|args| client::call(bridge::ADE_TASK_SERVICE_EDIT_LINK, (args,), cx));
    async move {
        if let Some(call) = update {
            call.await?;
        }
        if let Some(call) = remove {
            call.await?;
        }
        if let Some(call) = edit {
            call.await?;
        }
        Ok(())
    }
}
