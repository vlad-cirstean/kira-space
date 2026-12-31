//! The task's links as category sections on the Main tab, and every change to them.

use kira_ui::controls::{Tone, icon_button, inked_of, muted_of, note, sized_of, subtle, toned_of};
use kira_ui::controls::{clipped, clipped_tip, measured};
use kira_ui::forms::{field_error, section_heading};
use kira_ui::overlay::{DelayedTooltip as _, tooltip_card, tooltip_of};
use kira_ui::scale::{Height, IconSize, Radius, Space, Width};
use kira_ui::{Side, column, row, ruled_row, sr_only};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    SharedString, Stateful, Styled as _, Subscription, Window, canvas, div,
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

use crate::panel::Panel;
use crate::plan::{PlanView, watched};

const KINDS: [&str; 6] = [
    "issue",
    "changeRequest",
    "branch",
    "deployment",
    "doc",
    "link",
];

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
    /// The flow's last drawn width, which decides how much a row says.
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

impl Panel {
    /// Keeps an open add line for its task's next opening.
    fn keep_link_draft(&mut self, cx: &App) {
        let Some(add) = self.links.add.take() else {
            return;
        };
        let line = add.input.read(cx).value().to_string();
        if line.is_empty() {
            self.link_drafts.remove(&add.task);
        } else {
            self.link_drafts.insert(add.task, line);
        }
    }

    /// Every replacement of the strip goes through here, so no typed line goes with it.
    pub(crate) fn reset_links(&mut self, next: Links, cx: &App) {
        self.keep_link_draft(cx);
        self.links = next;
    }
}

impl Links {
    /// Drops the card open on `task_id` without moving focus; another task's card stays, and so
    /// does one with a changed edit.
    pub(crate) fn drop_card(&mut self, task_id: &str, cx: &App) {
        let changed = self
            .editing
            .as_ref()
            .is_some_and(|edit| edit.read(cx).is_changed());
        if self.task != task_id || changed {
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

/// The category's name for one link of it.
fn category_one(id: &str) -> Message {
    match id {
        "changeRequest" => space::ADE_LINKS_ONE_CHANGE_REQUEST_LABEL,
        "issue" => space::ADE_LINKS_ONE_ISSUE_LABEL,
        "branch" => common::FIELD_BRANCH_LABEL,
        "deployment" => space::ADE_ARTIFACTS_KIND_DEPLOYMENT_LABEL,
        "docs" => space::ADE_LINKS_ONE_DOCS_LABEL,
        _ => category(id).0,
    }
}

/// A row's glyph, which says the category and main or related: a main link's is tinted with the
/// accent, a related one's is grey. The tooltip and the spoken text say both.
fn category_glyph(section: &str, tier: Tier, id: SharedString, cx: &App) -> AnyElement {
    let main = tier == Tier::Main;
    let name = [("category", Arg::Text(t(cx, category_one(section), &[])))];
    let said = if main {
        t(cx, space::ADE_LINKS_GLYPH_MAIN_LABEL, &name)
    } else {
        t(cx, space::ADE_LINKS_GLYPH_RELATED_LABEL, &name)
    };
    let ink = if main {
        colours::ACCENT
    } else {
        colours::FG_SUBTLE
    };
    let drawn = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(Space::S6.px())
        .child(
            icon(category(section).1)
                .sized(IconSize::Xs)
                .ink(ink.hsla()),
        );
    let glyph = div()
        .id(id)
        .flex_none()
        .delayed_tooltip(tooltip_of(tooltip_card(said.clone())))
        .child(drawn)
        .child(sr_only(said));
    mark("ade-links-row-glyph", glyph)
        .data("tier", if main { "main" } else { "related" })
        .data("ink", if main { "accent" } else { "muted" })
        .into_any_element()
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
            let links = Links {
                task: task.id.clone(),
                archived,
                query,
                ..Links::default()
            };
            self.panel.reset_links(links, cx);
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
        let held = self.panel.link_drafts.get(&task).cloned();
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
        let filed = lines.join(" ");
        if let Some(add) = &self.panel.links.add {
            let value = filed.clone();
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
                // Only the filed text goes: what was typed since stays.
                if this.panel.link_drafts.get(&task_id) == Some(&filed) {
                    this.panel.link_drafts.remove(&task_id);
                }
                if this.panel.links.task != task_id {
                    return;
                }
                this.panel.links.known = known;
                let Some(input) = this.panel.links.add.as_ref().map(|a| a.input.clone()) else {
                    return;
                };
                handle
                    .update(cx, |_, window, cx| {
                        input.update(cx, |input, cx| {
                            if input.value().as_ref() == filed {
                                input.set_value("", window, cx);
                            }
                        });
                    })
                    .ok();
            },
        );
        cx.notify();
    }

    /// Closes the add popover; its line waits for the task's next opening.
    fn close_link_add(&mut self, cx: &mut Context<Self>) {
        self.panel.keep_link_draft(cx);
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
        let count = links.items().count();
        let title = section_heading(title).flush();
        let title = if count > 0 { title.count(count) } else { title };
        let head = mark(
            "ade-links-title",
            heading
                .into_iter()
                .fold(title, |head, add| head.action(add)),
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

    /// One row per link, the categories one after another.
    fn flow(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let links = &self.panel.links;
        let wide = links.width.get() >= Width::W100.px();
        let sections: Vec<AnyElement> = links
            .sections
            .iter()
            .map(|section| {
                let rows: Vec<AnyElement> = section
                    .main
                    .iter()
                    .chain(&section.related)
                    .map(|item| self.link_row(section.id, item, wide, cx))
                    .collect();
                mark("ade-links-section", column(Space::S0).children(rows))
                    .data("category", section.id)
                    .into_any_element()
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
            .flex_col()
            // One category from the next; the rows of one sit together.
            .gap(Space::S4.px())
            .w_full()
            .capture_key_down(cx.listener(Self::link_key))
            .child(probe)
            .children(sections)
    }

    /// One line: the category's glyph, tinted for a main link, the link's name, and at the right
    /// end its state or host.
    /// `wide` has room for both; otherwise the row's tooltip says the host.
    fn link_row(
        &self,
        section: &str,
        item: &LinkItem,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let links = &self.panel.links;
        let main = item.tier == Tier::Main;
        let open = links.card.as_ref().is_some_and(|c| c.0 == item.key);
        let state = (main && !item.status.is_empty()).then(|| status_face(&item.status, cx));
        let host = if item.face.host_kind == "jira" {
            t(cx, common::PRODUCT_JIRA_LABEL, &[])
        } else {
            item.face.host.clone()
        };
        let host_shown = !host.is_empty() && (wide || state.is_none());
        let host_hidden = !host.is_empty() && !host_shown;
        let id = |part: &str| SharedString::from(format!("ade-link-{part}-{}", item.key));
        let glyph = category_glyph(section, item.tier, id("glyph"), cx);
        // A row that keeps the host to its tooltip names itself there whole.
        let primary = if host_hidden {
            clipped(item.face.primary.clone()).into_any_element()
        } else {
            clipped_tip(id("primary"), item.face.primary.clone()).into_any_element()
        };
        let primary = div()
            .flex_auto()
            .min_w(Width::W24.px())
            .when(item.face.mono, |el| el.font_family(DATA_FONT))
            .when(!main, |el| el.text_color(colours::FG_MUTED.hsla()))
            .child(primary);
        let primary = mark("ade-links-row-primary", primary);
        let secondary = (!item.face.secondary.is_empty()).then(|| {
            let words = muted_of(clipped_tip(id("secondary"), item.face.secondary.clone()))
                .flex_none()
                .max_w(Width::W24.px())
                .font_data();
            mark("ade-links-row-secondary", words)
        });
        let state =
            state.map(|(words, tone)| mark("ade-links-row-state", note(tone, words).flex_none()));
        let host_words = host_shown.then(|| {
            let mono = !matches!(item.face.host_kind.as_str(), "repo" | "jira");
            // The host takes what the name leaves, and gives way with it.
            let words = div()
                .min_w_0()
                .max_w(Width::W48.px())
                .when(mono, |el| el.font_data())
                .text_color(colours::FG_SUBTLE.hsla())
                .child(clipped_tip(id("host"), host.clone()));
            mark("ade-links-row-host", words).data("host-kind", item.face.host_kind.clone())
        });
        let mut line = row(Space::S3)
            .id(id("line"))
            .w_full()
            .text_scale(TextSize::Sm)
            .child(glyph)
            .child(primary)
            .children(secondary)
            .children(state)
            .children(host_words);
        if host_hidden {
            let card = tooltip_card(item.face.primary.clone())
                .titled()
                .hint(host.clone());
            line = line.delayed_tooltip(tooltip_of(card));
        }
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
        let row = list_row("ade-links-row", item.face.primary.clone())
            .focus_key(format!("ade-link:{}", item.key))
            .focus_handle(&handle)
            .height(Height::Control)
            .inset(Space::S2)
            .look(RowLook {
                focus: Some(colours::BG_ELEVATED.hsla()),
                radius: Some(Radius::Sm),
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
            .body(line)
            .data("tier", if main { "main" } else { "related" })
            .data("category", item.category.clone())
            .data("origin", origin_name(item.origin))
            .data("kind", item.kind.to_string())
            .data("mono", if item.face.mono { "true" } else { "false" })
            .data("url", item.url.clone())
            .data("key", item.key.clone())
            .data("host", host)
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
                let view = view.clone();
                let close = in_view(view, window, |this, window, cx| {
                    this.close_card(true, window, cx);
                });
                if edit.read(cx).is_changed() {
                    ask_discard(window, cx, close);
                } else {
                    close(cx);
                }
            }),
        }
    }

    /// Asks before `then` drops a changed link card edit; `false` when there is none to ask about.
    pub(crate) fn ask_link_edit(
        &self,
        then: fn(&mut Self, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let edit = self.panel.links.editing.as_ref();
        if !edit.is_some_and(|edit| edit.read(cx).is_changed()) {
            return false;
        }
        let discard = in_view(cx.entity(), window, move |this, window, cx| {
            this.close_card(true, window, cx);
            then(this, window, cx);
        });
        ask_discard(window, cx, discard);
        true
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

/// Runs `work` on the view after the current update, which may be the view's own.
fn in_view(
    view: Entity<PlanView>,
    window: &Window,
    work: impl FnOnce(&mut PlanView, &mut Window, &mut Context<PlanView>) + 'static,
) -> impl FnOnce(&mut App) + 'static {
    let handle = window.window_handle();
    move |cx: &mut App| {
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |this, cx| work(this, window, cx));
                })
                .ok();
        });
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
