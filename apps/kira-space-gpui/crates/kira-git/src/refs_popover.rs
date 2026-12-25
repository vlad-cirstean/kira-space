//! The branch picker: branches, tags, stashes and worktrees under one filter.

use gpui_component::input::MoveDown;
use kira_ui::ThumbsOf as _;
use kira_ui::forms::section_heading;
use kira_ui::overlay::DelayedTooltip as _;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Render, Role, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::query::Needle;
use kira_core::clock::Clock;
use kira_core::text::{short_sha, t};
use kira_core::view::overlays;
use kira_git_state::notice::{is_auto_stash, origin_label, stash_label, stash_ref};
use kira_git_state::ops::CheckoutMode;
use kira_git_state::session::GitSession;
use kira_git_state::worktree::{order_worktrees, worktree_label};
use kira_i18n::collate::natural_cmp;
use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git, workbench};
use kira_i18n::{Arg, Translator};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, DATA_FONT, Tone, action_button, alert,
    badge, status_dot,
};
use kira_ui::forms::{InlineEdit, search_field, sync_placeholder};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::{tooltip_card, tooltip_of};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitpreflight::WorktreeRemovePreflight;
use kira_wire::gitsession::WorktreeEntry;
use kira_wire::porcelain::{RefRow, StashEntry};

use crate::ICON;
use crate::badges::change_request_state;
use crate::ref_menu::{RefMenu, Target, WorktreeSeed};

/// Rows a section draws before it offers the next ones.
const SECTION_CAP: usize = 50;

pub(crate) struct Close;

/// What a row asks of the view that holds the picker.
pub(crate) enum PickerAsk {
    /// Rename in place; the view reopens the picker when the menu closed it.
    Rename(String),
    OpenChangeRequest(i64),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Tab {
    Branches,
    Tags,
    Stashes,
    Worktrees,
}

const TABS: [(Tab, &str, &str, Message, Message); 4] = [
    (
        Tab::Branches,
        "branches",
        "git-branch",
        common::MODULE_BRANCHES_LABEL,
        git::PICKER_FILTER_BRANCHES_PLACEHOLDER,
    ),
    (
        Tab::Tags,
        "tags",
        "tag",
        git::TAG_LIST_LABEL,
        git::PICKER_FILTER_TAGS_PLACEHOLDER,
    ),
    (
        Tab::Stashes,
        "stashes",
        "archive",
        git::STASH_LIST_LABEL,
        git::PICKER_FILTER_STASHES_PLACEHOLDER,
    ),
    (
        Tab::Worktrees,
        "worktrees",
        "multiple-windows",
        common::MODULE_WORKTREES_LABEL,
        git::PICKER_FILTER_WORKTREES_PLACEHOLDER,
    ),
];

/// What a row does when it is opened.
#[derive(Clone)]
enum Open {
    Checkout(String),
    Stash(String),
    /// A worktree is only listed here; switching to it opens another repository.
    Nothing,
}

struct Lists {
    local: Vec<RefRow>,
    remote: Vec<RefRow>,
    tags: Vec<RefRow>,
    stashes: Vec<StashEntry>,
    worktrees: Vec<WorktreeEntry>,
}

impl Lists {
    fn count(&self, tab: Tab) -> usize {
        match tab {
            Tab::Branches => self.local.len() + self.remote.len(),
            Tab::Tags => self.tags.len(),
            Tab::Stashes => self.stashes.len(),
            Tab::Worktrees => self.worktrees.len(),
        }
    }
}

pub(crate) fn track_text(track: &serde_json::Value) -> Option<String> {
    if track.as_str() == Some("gone") {
        return Some("gone".into());
    }
    let count = |key: &str| track.get(key).and_then(serde_json::Value::as_i64);
    let parts: Vec<String> = [("ahead", '\u{2191}'), ("behind", '\u{2193}')]
        .into_iter()
        .filter_map(|(key, arrow)| count(key).filter(|n| *n > 0).map(|n| format!("{arrow}{n}")))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The local branch a remote one checks out as.
pub(crate) fn local_name(remote: &str) -> &str {
    remote.split_once('/').map_or(remote, |(_, name)| name)
}

/// Where a row was drawn, filled by its paint.
type DrawnAt = Rc<Cell<Point<Pixels>>>;

pub(crate) struct RefsPopover {
    session: Entity<GitSession>,
    menu: RefMenu,
    filter: Entity<InputState>,
    tab: Tab,
    scroll: ScrollHandle,
    /// How many times a section was asked for more.
    more: HashMap<&'static str, usize>,
    rows: HashMap<String, FocusHandle>,
    /// The drawn rows' ids in order, for the arrow keys.
    order: Vec<String>,
    /// The row holding the keys at the last draw.
    focused: Option<String>,
    /// Each drawn row's menu target and where it was drawn, for the menu key.
    targets: HashMap<String, (Target, DrawnAt)>,
    /// The filtered and sorted lists, until the refs or the filter change.
    listed: Option<Rc<Lists>>,
    /// Why the last asked worktree removal did not run.
    refused: Option<(String, WorktreeRemovePreflight)>,
    /// The branch being renamed in place, and its field.
    renaming: Option<(String, Entity<InlineEdit>)>,
    translator: Translator,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Close> for RefsPopover {}
impl EventEmitter<PickerAsk> for RefsPopover {}

/// One list of the open tab.
struct Section {
    id: &'static str,
    label: Message,
    empty: Message,
}

impl RefsPopover {
    pub(crate) fn new(mut menu: RefMenu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let me = cx.weak_entity();
        menu.rename = Some(Rc::new(move |name: &str, cx: &mut App| {
            let name = name.to_owned();
            me.update(cx, |_, cx| cx.emit(PickerAsk::Rename(name))).ok();
        }));
        let filter = cx.new(|cx| InputState::new(window, cx));
        let session = menu.session.clone();
        let (refs, stashes, worktrees, requests) = {
            let session = session.read(cx);
            (
                session.refs.clone(),
                session.stashes.clone(),
                session.worktrees.clone(),
                session.change_requests.clone(),
            )
        };
        let subscriptions = vec![
            cx.observe(&requests, |_, _, cx| cx.notify()),
            cx.subscribe(&filter, |this: &mut Self, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.more.clear();
                    this.listed = None;
                    cx.notify();
                }
            }),
            cx.observe(&refs, |this: &mut Self, _, cx| {
                this.listed = None;
                cx.notify();
            }),
            cx.observe(&stashes, |this: &mut Self, _, cx| {
                this.listed = None;
                cx.notify();
            }),
            cx.observe(&worktrees, |this: &mut Self, worktrees, cx| {
                // A refusal of a row that left the list says nothing any more.
                let listed = worktrees.read(cx).entries();
                if let Some((path, _)) = &this.refused
                    && !listed.iter().any(|e| &e.path == path)
                {
                    this.refused = None;
                }
                this.listed = None;
                cx.notify();
            }),
        ];
        Self {
            session,
            menu,
            filter,
            tab: Tab::Branches,
            scroll: ScrollHandle::new(),
            more: HashMap::new(),
            rows: HashMap::new(),
            order: Vec::new(),
            focused: None,
            targets: HashMap::new(),
            listed: None,
            refused: None,
            renaming: None,
            translator: Translator::new(Clock::locale(cx).clone()),
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Closing forgets the filter; the tab stays.
    pub(crate) fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.more.clear();
        self.listed = None;
        self.renaming = None;
    }

    /// Turns the branch's row into a field over its name.
    pub(crate) fn start_rename(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = t(cx, git::DIALOG_RENAME_TITLE, &[]);
        let (commits, cancels) = (cx.weak_entity(), cx.weak_entity());
        let ops = self.session.read(cx).ops.clone();
        let from = name.clone();
        let field = cx.new(|cx| {
            InlineEdit::new(
                "branch-rename-input",
                label,
                &name,
                move |to, _, cx| {
                    let (from, to) = (from.clone(), to.to_owned());
                    drop(ops.update(cx, |ops, cx| ops.branch_rename(from, to, cx)));
                    end_rename(&commits, cx);
                    gpui::Task::ready(Ok(()))
                },
                move |_, cx| end_rename(&cancels, cx),
                window,
                cx,
            )
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        self.renaming = Some((name, field));
        cx.notify();
    }

    /// Head first, then checked out branches, then newest; tags by name; stashes by index.
    fn lists(&self, cx: &App) -> Lists {
        let session = self.session.read(cx);
        let needle = Needle::new(&self.filter.read(cx).value());
        let has = |value: &str| needle.matches(value);
        let listed = session.refs.read(cx).listed();
        let kept = |rows: &[RefRow]| -> Vec<RefRow> {
            rows.iter()
                .filter(|row| has(&row.short_name))
                .cloned()
                .collect()
        };
        let newest = |a: &RefRow, b: &RefRow| {
            b.committer_date
                .cmp(&a.committer_date)
                .then_with(|| natural_cmp(&a.short_name, &b.short_name))
        };
        let mut local = kept(&listed.branches);
        local.sort_by(|a, b| {
            let pinned = |r: &RefRow| r.is_head || r.checked_out_in.is_some();
            match (pinned(a), pinned(b)) {
                (true, true) => b
                    .is_head
                    .cmp(&a.is_head)
                    .then_with(|| natural_cmp(&a.short_name, &b.short_name)),
                (false, false) => newest(a, b),
                (left, right) => right.cmp(&left),
            }
        });
        let mut remote = kept(&listed.remote_branches);
        remote.sort_by(newest);
        let mut tags = kept(&listed.tags);
        tags.sort_by(|a, b| natural_cmp(&a.short_name, &b.short_name));
        let mut stashes: Vec<StashEntry> = session
            .stashes
            .read(cx)
            .entries()
            .iter()
            .filter(|e| has(stash_label(e)) || e.branch.as_deref().is_some_and(has))
            .cloned()
            .collect();
        stashes.sort_by_key(|e| e.index);
        let mut worktrees: Vec<WorktreeEntry> = session
            .worktrees
            .read(cx)
            .entries()
            .iter()
            .filter(|w| has(&worktree_label(w)) || has(&w.path))
            .cloned()
            .collect();
        order_worktrees(&mut worktrees);
        Lists {
            local,
            remote,
            tags,
            stashes,
            worktrees,
        }
    }

    fn open_row(&mut self, open: &Open, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        match open {
            Open::Checkout(target) => {
                let ops = session.ops.clone();
                let target = target.clone();
                // The outcome is read off the store: a failure reaches the banner.
                drop(ops.update(cx, |ops, cx| {
                    ops.run_checkout(target, CheckoutMode::Switch, cx)
                }));
            }
            Open::Stash(sha) => {
                let stashes = session.stashes.clone();
                let sha = sha.clone();
                stashes.update(cx, |stashes, cx| stashes.select(Some(sha), cx));
            }
            Open::Nothing => return,
        }
        cx.emit(Close);
    }

    fn focus_row(&self, at: usize, window: &mut Window, cx: &mut App) {
        if let Some(handle) = self.order.get(at).and_then(|id| self.rows.get(id)) {
            window.focus(handle, cx);
        }
    }

    /// Down from the filter enters the rows; up from the first returns to it.
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.order.iter().position(|id| {
            self.rows
                .get(id)
                .is_some_and(|handle| handle.is_focused(window))
        });
        let in_filter = self
            .filter
            .read(cx)
            .presentation()
            .focus_handle()
            .is_focused(window);
        match event.keystroke.key.as_str() {
            "down" if in_filter => self.focus_row(0, window, cx),
            "down" => match at {
                Some(at) => self.focus_row(at + 1, window, cx),
                None => return,
            },
            "home" if at.is_some() => self.focus_row(0, window, cx),
            "end" if at.is_some() => self.focus_row(self.order.len() - 1, window, cx),
            key if key == "menu" || (key == "f10" && event.keystroke.modifiers.shift) => {
                let target = at.and_then(|at| self.targets.get(&self.order[at]));
                let Some((target, at)) = target.cloned() else {
                    return;
                };
                self.open_menu(target, at.get(), window, cx);
            }
            "up" => match at {
                Some(0) => self.opened(window, cx),
                Some(at) => self.focus_row(at - 1, window, cx),
                None => return,
            },
            _ => return,
        }
        cx.stop_propagation();
    }

    fn open_menu(
        &mut self,
        target: Target,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.menu.items(target, window, cx);
        overlays::open_menu(window, at, items, cx);
    }

    fn row(
        &mut self,
        id: String,
        open: Open,
        content: Vec<AnyElement>,
        target: Option<Target>,
        parts: RowParts,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let handle = self
            .rows
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle())
            .clone();
        self.order.push(id.clone());
        let drawn_at = Rc::new(Cell::new(Point::default()));
        if let Some(target) = &target {
            self.targets
                .insert(id.clone(), (target.clone(), drawn_at.clone()));
        }
        let pressed = open.clone();
        let main = div()
            .id(gpui::ElementId::Name(format!("ref-row-{id}").into()))
            .role(Role::Button)
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .h(px(lengths::CONTROL_H))
            .px(px(lengths::S_3))
            .cursor_pointer()
            .hover(|s| s.bg(colours::BG_ELEVATED.hsla()))
            .on_click(cx.listener(move |this, _, _, cx| this.open_row(&open, cx)))
            .children(content);
        let row = div()
            .id(gpui::ElementId::Name(format!("ref-{id}").into()))
            .track_focus(&handle)
            .focus(|s| s.bg(colours::SELECT.hsla()))
            .relative()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .px(px(lengths::S_2))
            .child(
                canvas(
                    move |row, _, _| drawn_at.set(row.bottom_left()),
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let on_row = this.rows.values().any(|handle| handle.is_focused(window));
                if on_row && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    this.open_row(&pressed, cx);
                    cx.stop_propagation();
                }
            }))
            .child(mark("branch-row-main", main))
            .children(parts.control);
        let row = match &parts.tip {
            Some(tip) => row.delayed_tooltip(tooltip_of(tooltip_card(tip.clone()))),
            None => row,
        };
        let row = match target {
            None => row,
            Some(target) => {
                let this = cx.entity().downgrade();
                let pressed = target.clone();
                let focus = handle.clone();
                let row_id = id.clone();
                let label = t(cx, common::MORE_ACTIONS_TOOLTIP, &[]);
                row.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.focus(&focus, cx);
                        this.focused = Some(row_id.clone());
                        this.open_menu(target.clone(), event.position, window, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(
                    action_button("row-actions")
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::KiraIcon)
                        .icon("ellipsis")
                        .name(label.clone())
                        .tooltip(tooltip_card(label))
                        .on_press(move |window, cx| {
                            let target = pressed.clone();
                            this.update(cx, |this, cx| {
                                this.open_menu(target, window.mouse_position(), window, cx)
                            })
                            .ok();
                        }),
                )
            }
        };
        let tab = if self.focused.as_ref() == Some(&id) {
            "0"
        } else {
            "-1"
        };
        let row = mark("branch-row", row)
            .data("row-id", id)
            .data("tabindex", tab)
            .focus(&handle);
        match parts.tip {
            Some(tip) => row.data("kira-tip", tip).into_any_element(),
            None => row.into_any_element(),
        }
    }

    /// The capped rows of one section, its empty line and the button for the rest.
    fn section<T>(
        &mut self,
        Section { id, label, empty }: Section,
        rows: &[T],
        cx: &mut Context<Self>,
        mut draw: impl FnMut(&mut Self, &T, &mut Context<Self>) -> AnyElement,
    ) -> AnyElement {
        let title = t(cx, label, &[]);
        let shown = SECTION_CAP * (1 + self.more.get(id).copied().unwrap_or(0));
        let hidden = rows.len().saturating_sub(shown);
        let mut body = div()
            .flex()
            .flex_col()
            .child(section_heading(title.clone()));
        for row in rows.iter().take(shown) {
            body = body.child(draw(self, row, cx));
        }
        if rows.is_empty() {
            body = body.child(
                div()
                    .px(px(lengths::S_4))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(t(cx, empty, &[]))),
            );
        }
        if hidden > 0 {
            let this = cx.entity().downgrade();
            let count = Arg::Count(hidden as i64);
            body = body.child(
                action_button(format!("{id}-more"))
                    .variant(ButtonVariant::Link)
                    .size(ButtonSize::Kira)
                    .label(t(
                        cx,
                        workbench::SHOW_MORE_REMAINING_LABEL,
                        &[("count", count)],
                    ))
                    .on_press(move |_, cx| {
                        this.update(cx, |this, cx| {
                            *this.more.entry(id).or_default() += 1;
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        }
        mark("branch-section", body)
            .role(Role::Group, title)
            .into_any_element()
    }

    fn body(&mut self, lists: &Lists, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = |content: String| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(text(content))
                .into_any_element()
        };
        let meta = |content: String| {
            div()
                .flex_none()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .child(text(content))
                .into_any_element()
        };
        match self.tab {
            Tab::Branches => {
                let current = t(cx, git::COMMON_CURRENT_BRANCH_TOOLTIP, &[]);
                let worktree = t(cx, common::WORKTREE_LABEL, &[]);
                let local = self.section(
                    Section {
                        id: "local",
                        label: common::MODULE_BRANCHES_LABEL,
                        empty: git::PICKER_BRANCHES_EMPTY,
                    },
                    &lists.local,
                    cx,
                    |this, row: &RefRow, cx| {
                        if let Some(field) = this.renaming_row(row) {
                            return field;
                        }
                        let mut dot = div().w(px(10.0)).flex_none();
                        if row.is_head {
                            let label = Some(current.clone().into());
                            dot = dot.child(status_dot(Tone::Muted, false, label));
                        }
                        let mut content =
                            vec![dot.into_any_element(), name(row.short_name.clone())];
                        if let Some(path) = &row.checked_out_in {
                            let params = [("path", Arg::from(path.as_str()))];
                            let tip = t(cx, git::PICKER_CHECKED_OUT_IN_TOOLTIP, &params);
                            content.push(tipped(
                                format!("checked-out-{}", row.refname),
                                "branch-checked-out",
                                tip,
                                div().flex_none(),
                                badge("branch-worktree").label(worktree.clone()),
                            ));
                        }
                        content.extend(track_text(&row.track).map(meta));
                        let target = Target::Branch {
                            name: row.short_name.clone(),
                            is_head: row.is_head,
                        };
                        this.row(
                            format!("branch:{}", row.refname),
                            Open::Checkout(row.short_name.clone()),
                            content,
                            Some(target),
                            RowParts {
                                control: this.change_request_button(&row.short_name, cx),
                                tip: None,
                            },
                            cx,
                        )
                    },
                );
                let locals: Vec<String> =
                    lists.local.iter().map(|r| r.short_name.clone()).collect();
                let remote = self.section(
                    Section {
                        id: "remote",
                        label: git::PICKER_REMOTE_BRANCHES_LABEL,
                        empty: git::PICKER_REMOTE_BRANCHES_EMPTY,
                    },
                    &lists.remote,
                    cx,
                    |this, row: &RefRow, cx| {
                        let short = local_name(&row.short_name).to_owned();
                        let known = this.session.read(cx).refs.read(cx).branch(&short).is_some()
                            || locals.contains(&short);
                        // Naming the local branch is what makes "switch to" true.
                        let (label, target) = if known {
                            let params = [("name", Arg::from(short.as_str()))];
                            (t(cx, git::PICKER_SWITCH_TO_LABEL, &params), short.clone())
                        } else {
                            let params = [("name", Arg::from(row.short_name.as_str()))];
                            let label = t(cx, git::PICKER_CREATE_TRACKING_LABEL, &params);
                            (label, row.short_name.clone())
                        };
                        // The hint follows the name, as on the web.
                        let content = vec![
                            icon("cloud").size(ICON).into_any_element(),
                            div()
                                .min_w_0()
                                .truncate()
                                .child(text(row.short_name.clone()))
                                .into_any_element(),
                            meta(label),
                        ];
                        let menu = Target::Remote {
                            name: row.short_name.clone(),
                            checkout: target.clone(),
                        };
                        this.row(
                            format!("remote:{}", row.refname),
                            Open::Checkout(target),
                            content,
                            Some(menu),
                            RowParts::default(),
                            cx,
                        )
                    },
                );
                vec![local, remote]
            }
            Tab::Tags => vec![self.section(
                Section {
                    id: "tags",
                    label: git::TAG_LIST_LABEL,
                    empty: git::TAG_LIST_EMPTY,
                },
                &lists.tags,
                cx,
                |this, row: &RefRow, cx| {
                    let annotation = row.annotation.as_ref();
                    let status = match annotation {
                        Some(_) => git::TAG_ANNOTATED_STATUS,
                        None => git::TAG_LIGHTWEIGHT_STATUS,
                    };
                    let mut content = vec![
                        icon("tag").size(ICON).into_any_element(),
                        div()
                            .min_w_0()
                            .truncate()
                            .child(text(row.short_name.clone()))
                            .into_any_element(),
                        meta(t(cx, status, &[])),
                    ];
                    content.push(match annotation {
                        Some(annotation) => tipped(
                            format!("subject-{}", row.refname),
                            "tag-subject",
                            annotation.subject.clone(),
                            muted_small().flex_1().min_w_0().truncate(),
                            text(annotation.subject.clone()),
                        ),
                        None => div().flex_1().into_any_element(),
                    });
                    // The peeled commit: an annotated tag's own id is the tag object's.
                    let commit = row.peeled_object_id.as_ref().unwrap_or(&row.object_id);
                    content.push(tipped(
                        format!("commit-{}", row.refname),
                        "tag-commit",
                        commit.clone(),
                        muted_small().flex_none().font_family(DATA_FONT),
                        text(short_sha(commit).to_owned()),
                    ));
                    let target = Target::Tag {
                        name: row.short_name.clone(),
                    };
                    this.row(
                        format!("tag:{}", row.refname),
                        Open::Checkout(row.short_name.clone()),
                        content,
                        Some(target),
                        RowParts::default(),
                        cx,
                    )
                },
            )],
            Tab::Stashes => vec![self.section(
                Section {
                    id: "stashes",
                    label: git::STASH_LIST_LABEL,
                    empty: git::STASH_LIST_EMPTY,
                },
                &lists.stashes,
                cx,
                |this, entry: &StashEntry, cx| {
                    let content = this.stash_content(entry, cx);
                    let params = [
                        ("sha", Arg::from(short_sha(&entry.base_sha))),
                        ("subject", Arg::from(entry.base_subject.as_str())),
                    ];
                    let base = t(cx, git::STASH_BASE_TOOLTIP, &params);
                    this.row(
                        format!("stash:{}", entry.sha),
                        Open::Stash(entry.sha.clone()),
                        content,
                        Some(Target::Stash(entry.clone())),
                        RowParts {
                            control: None,
                            tip: Some(base),
                        },
                        cx,
                    )
                },
            )],
            Tab::Worktrees => vec![
                self.new_worktree(cx),
                self.section(
                    Section {
                        id: "worktrees",
                        label: common::MODULE_WORKTREES_LABEL,
                        empty: git::WORKTREE_LIST_EMPTY,
                    },
                    &lists.worktrees,
                    cx,
                    |this, entry: &WorktreeEntry, cx| {
                        let mut content = this.worktree_marks(entry, cx);
                        content.push(name(worktree_label(entry)));
                        content.push(meta(entry.path.clone()));
                        content.extend(this.worktree_actions(entry, cx));
                        let row = this.row(
                            format!("worktree:{}", entry.path),
                            Open::Nothing,
                            content,
                            None,
                            RowParts::default(),
                            cx,
                        );
                        match this.refusal(&entry.path, cx) {
                            Some(refusal) => div()
                                .flex()
                                .flex_col()
                                .child(row)
                                .child(refusal)
                                .into_any_element(),
                            None => row,
                        }
                    },
                ),
            ],
        }
    }

    /// The field that stands in for the row of the branch being renamed.
    fn renaming_row(&mut self, row: &RefRow) -> Option<AnyElement> {
        let (_, field) = self
            .renaming
            .as_ref()
            .filter(|(name, _)| *name == row.short_name)?;
        let id = format!("branch:{}", row.refname);
        let body = div().flex().px(px(lengths::S_2)).child(field.clone());
        Some(
            mark("branch-row", body)
                .data("row-id", id)
                .into_any_element(),
        )
    }

    /// `#N` beside a branch with a pull request, opening it.
    fn change_request_button(&self, branch: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let requests = self.session.read(cx).change_requests.read(cx);
        let (number, title, state) = requests
            .by_branch()
            .iter()
            .find(|(name, _)| name == branch)
            .map(|(_, r)| (r.number, r.title.clone(), r.state.clone()))?;
        let (state, _) = change_request_state(&state, cx);
        let this = cx.entity().downgrade();
        Some(
            action_button("branch-change-request")
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .label(format!("#{number}"))
                .tooltip(tooltip_card(format!("{title}\n{state}")))
                .on_press(move |_, cx| {
                    this.update(cx, |_, cx| cx.emit(PickerAsk::OpenChangeRequest(number)))
                        .ok();
                })
                .into_any_element(),
        )
    }

    /// Ref, origin and auto badges, message, untracked flag, file count and age.
    fn stash_content(&self, entry: &StashEntry, cx: &App) -> Vec<AnyElement> {
        let current = self.session.read(cx).refs.read(cx).current_branch_name();
        let key = &entry.sha;
        let mut content = vec![
            icon("archive").size(ICON).into_any_element(),
            div()
                .flex_none()
                .font_family(DATA_FONT)
                .child(text(stash_ref(entry.index)))
                .into_any_element(),
        ];
        if let Some(origin) = origin_label(entry, current) {
            let params = [("origin", Arg::from(origin))];
            content.push(tipped(
                format!("origin-{key}"),
                "stash-origin",
                t(cx, git::STASH_STASHED_FROM_TOOLTIP, &params),
                div().flex_none(),
                badge("stash-origin-badge")
                    .variant(BadgeVariant::Info)
                    .label(origin.to_owned()),
            ));
        }
        if is_auto_stash(entry) {
            content.push(tipped(
                format!("auto-{key}"),
                "stash-auto",
                t(cx, git::STASH_AUTO_HINT, &[]),
                div().flex_none(),
                badge("stash-auto-badge").label(t(cx, git::STASH_AUTO_LABEL, &[])),
            ));
        }
        content.push(tipped(
            format!("message-{key}"),
            "stash-message",
            entry.message.clone(),
            div().flex_1().min_w_0().truncate(),
            text(stash_label(entry).to_owned()),
        ));
        if entry.included_untracked {
            content.push(tipped(
                format!("untracked-{key}"),
                "stash-untracked",
                t(cx, git::STASH_UNTRACKED_HINT, &[]),
                muted_small().flex_none().font_family(DATA_FONT),
                text("-u"),
            ));
        }
        let count = [("count", Arg::Count(entry.file_count))];
        let now = Clock::now(cx).as_millisecond();
        let age = format::age_compact(&self.translator, entry.timestamp, now);
        for said in [t(cx, common::FILE_COUNT_LABEL, &count), age] {
            content.push(
                muted_small()
                    .flex_none()
                    .child(text(said))
                    .into_any_element(),
            );
        }
        content
    }

    fn new_worktree(&self, cx: &mut Context<Self>) -> AnyElement {
        let asks = self.menu.asks.clone();
        div()
            .flex()
            .justify_end()
            .px(px(lengths::S_4))
            .child(
                action_button("worktree-create")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("add")
                    .label(t(cx, git::WORKTREE_CREATE_LABEL, &[]))
                    .on_press(move |_, cx| {
                        let seed = WorktreeSeed {
                            mode: "newBranch",
                            branch: String::new(),
                            start_point: None,
                        };
                        asks.update(cx, |_, cx| cx.emit(seed));
                    }),
            )
            .into_any_element()
    }

    /// The current, main, locked and open-elsewhere marks.
    fn worktree_marks(&self, entry: &WorktreeEntry, cx: &App) -> Vec<AnyElement> {
        let say = |message| SharedString::from(t(cx, message, &[]));
        let mut marks = Vec::new();
        let tip = |id: &str, tip: SharedString, child: AnyElement| {
            div()
                .id(gpui::ElementId::Name(format!("{id}-{}", entry.path).into()))
                .flex_none()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
                .delayed_tooltip(tooltip_of(tooltip_card(tip)))
                .child(child)
                .into_any_element()
        };
        if entry.is_current {
            let dot = div()
                .size(px(lengths::S_3))
                .rounded_full()
                .bg(colours::FG_MUTED.hsla());
            let said = say(git::WORKTREE_CURRENT_TOOLTIP);
            marks.push(tip("worktree-current", said, dot.into_any_element()));
        }
        if entry.is_main {
            let badge = text(t(cx, git::WORKTREE_MAIN_BADGE_LABEL, &[]));
            let said = say(common::MAIN_WORKTREE_TOOLTIP);
            marks.push(tip("worktree-main", said, badge.into_any_element()));
        }
        if let Some(locked) = &entry.locked {
            let said = SharedString::from(locked.reason.clone());
            marks.push(tip(
                "worktree-locked",
                said,
                icon("lock").size(ICON).into_any_element(),
            ));
        }
        if entry.open_elsewhere {
            let said = say(common::OPEN_ELSEWHERE_TOOLTIP);
            marks.push(tip(
                "worktree-open",
                said,
                icon("window").size(ICON).into_any_element(),
            ));
        }
        marks
    }

    fn worktree_actions(&self, entry: &WorktreeEntry, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let button = |id: &'static str, glyph: &'static str, message, cx: &Context<Self>| {
            let label = t(cx, message, &[]);
            action_button(id)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .icon(glyph)
                .name(label.clone())
                .tooltip(tooltip_card(label))
        };
        let mut actions = Vec::new();
        if entry.is_current {
            return actions;
        }
        let (this, path) = (cx.entity().downgrade(), entry.path.clone());
        actions.push(
            button(
                "worktree-switch",
                "arrow-swap",
                git::WORKTREE_SWITCH_TOOLTIP,
                cx,
            )
            .on_press(move |_, cx| {
                this.update(cx, |this, cx| {
                    let session = this.session.clone();
                    session.update(cx, |session, cx| session.switch_to(&path, cx));
                    cx.emit(Close);
                })
                .ok();
            })
            .into_any_element(),
        );
        if !entry.is_main {
            let (this, path) = (cx.entity().downgrade(), entry.path.clone());
            actions.push(
                button("worktree-remove", "trash", git::WORKTREE_REMOVE_TOOLTIP, cx)
                    .on_press(move |_, cx| {
                        this.update(cx, |this, cx| this.remove_worktree(path.clone(), cx))
                            .ok();
                    })
                    .into_any_element(),
            );
        }
        actions
    }

    /// A clean worktree goes at once; anything else is explained under its row.
    fn remove_worktree(&mut self, path: String, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
        let worktrees = self.session.read(cx).worktrees.clone();
        let Some(task) = worktrees.update(cx, |w, cx| w.preview_remove(path.clone(), cx)) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let Ok(preflight) = task.await else {
                return;
            };
            this.update(cx, |this, cx| {
                if preflight.verdict == "clean" {
                    let ops = this.session.read(cx).ops.clone();
                    drop(ops.update(cx, |ops, cx| ops.run_worktree_remove(path, None, cx)));
                } else {
                    this.refused = Some((path, preflight));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn refusal(&self, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, preflight) = self.refused.as_ref().filter(|(p, _)| p == path)?;
        let body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_4))
            .pb(px(lengths::S_2));
        let body = if preflight.verdict == "blocked" {
            let said = preflight.blockers.first().map(|b| {
                let (message, params): (_, Vec<(&str, Arg)>) = match b.kind.as_str() {
                    "notAWorktree" => (
                        git::WORKTREE_BLOCKER_NOT_AWORKTREE_ERROR,
                        vec![("path", b.path.as_str().into())],
                    ),
                    "mainWorktree" => (git::WORKTREE_BLOCKER_MAIN_ERROR, Vec::new()),
                    "currentWorktree" => (git::WORKTREE_BLOCKER_CURRENT_ERROR, Vec::new()),
                    "openInAnotherWindow" => {
                        (git::WORKTREE_BLOCKER_OPEN_ELSEWHERE_ERROR, Vec::new())
                    }
                    _ => (
                        git::WORKTREE_BLOCKER_LOCKED_ERROR,
                        vec![("reason", b.reason.as_str().into())],
                    ),
                };
                t(cx, message, &params)
            });
            body.child(alert(AlertVariant::Error).child(text(said.unwrap_or_default())))
        } else {
            let dirty = t(cx, git::WORKTREE_DIRTY_ERROR, &[("path", path.into())]);
            let ops = self.session.read(cx).ops.clone();
            let this = cx.entity().downgrade();
            let (path, token) = (path.to_owned(), preflight.confirm_token.clone());
            body.child(alert(AlertVariant::Warn).child(text(dirty)))
                .child(
                    div().flex().child(
                        action_button("git-worktree-discard-remove")
                            .variant(ButtonVariant::DialogDanger)
                            .size(ButtonSize::Kira)
                            .label(t(cx, git::WORKTREE_DISCARD_REMOVE_LABEL, &[]))
                            .on_press(move |_, cx| {
                                let (path, token) = (path.clone(), token.clone());
                                drop(ops.update(cx, |ops, cx| {
                                    ops.run_worktree_remove(path, Some(token), cx)
                                }));
                                this.update(cx, |this, cx| {
                                    this.refused = None;
                                    cx.notify();
                                })
                                .ok();
                            }),
                    ),
                )
        };
        Some(mark("git-worktree-refusal", body).into_any_element())
    }

    fn tab_bar(&self, lists: &Lists, cx: &mut Context<Self>) -> AnyElement {
        let mut bar = div().flex().gap(px(lengths::S_2)).px(px(lengths::S_2));
        for (tab, id, glyph, label, _) in TABS {
            let title = t(cx, label, &[]);
            let count = lists.count(tab).to_string();
            let this = cx.entity().downgrade();
            bar = bar.child(
                action_button(format!("branch-tab-{id}"))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .name(title)
                    .pressed(self.tab == tab)
                    .content(
                        div()
                            .flex()
                            .gap(px(lengths::S_1))
                            .child(icon(glyph).size(ICON))
                            .child(mark(
                                "picker-tab-badge",
                                div()
                                    .text_scale(TextSize::Sm)
                                    .text_color(colours::FG_MUTED.hsla())
                                    .child(text(count)),
                            )),
                    )
                    .on_press(move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.tab = tab;
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        }
        let label = t(cx, git::PICKER_SECTIONS_ARIA, &[]);
        mark("branch-tabs", bar)
            .role(Role::Group, label)
            .into_any_element()
    }
}

fn end_rename(popover: &gpui::WeakEntity<RefsPopover>, cx: &mut App) {
    popover
        .update(cx, |this, cx| {
            this.renaming = None;
            cx.notify();
        })
        .ok();
}

/// What a row holds beside its main button.
#[derive(Default)]
struct RowParts {
    control: Option<AnyElement>,
    /// The row's own hover card.
    tip: Option<String>,
}

fn muted_small() -> Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
}

/// `child` in `body` with a hover card, its text also kept as `data-kira-tip`.
pub(crate) fn tipped(
    id: String,
    testid: &'static str,
    tip: String,
    body: Div,
    child: impl IntoElement,
) -> AnyElement {
    let body: Stateful<Div> = body
        .id(SharedString::from(id))
        .delayed_tooltip(tooltip_of(tooltip_card(tip.clone())))
        .child(child);
    mark(testid, body).data("kira-tip", tip).into_any_element()
}

impl Render for RefsPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A row keeps the mark while its menu holds the keys.
        if let Some((id, _)) = self.rows.iter().find(|(_, h)| h.is_focused(window)) {
            self.focused = Some(id.clone());
        }
        let lists = match &self.listed {
            Some(lists) => lists.clone(),
            None => {
                let lists = Rc::new(self.lists(cx));
                self.listed = Some(lists.clone());
                lists
            }
        };
        let (label, placeholder) = TABS
            .iter()
            .find(|(tab, ..)| *tab == self.tab)
            .map_or((TABS[0].3, TABS[0].4), |found| (found.3, found.4));
        let title = t(cx, label, &[]);
        let filter_label = t(cx, placeholder, &[]);
        sync_placeholder(&self.filter, filter_label.clone().into(), window, cx);
        self.order.clear();
        self.targets.clear();
        let tabs = self.tab_bar(&lists, cx);
        let body = self.body(&lists, cx);
        let order = &self.order;
        self.rows.retain(|id, _| order.contains(id));
        let params = [("tab", Arg::from(title.as_str()))];
        let region = t(cx, git::PICKER_REGION_ARIA, &params);
        let root = div()
            .id("refs-popover")
            .flex()
            .flex_col()
            .size_full()
            .gap(px(lengths::S_2))
            .capture_key_down(cx.listener(Self::on_key))
            // The filter's input takes Down as its own action, before any key listener.
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.focus_row(0, window, cx);
                cx.stop_propagation();
            }))
            .child(tabs)
            .child(search_field(
                "branch-filter",
                &self.filter,
                filter_label,
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            ))
            .child(
                mark(
                    "branch-rows",
                    div()
                        .id("branch-rows")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(body)
                        .thumbs_of(&self.scroll),
                )
                .scroll(&self.scroll),
            );
        mark("refs-popover", root).role(Role::Dialog, region)
    }
}
