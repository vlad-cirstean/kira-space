//! The task pane beside the Plan and Later pages: the selected task's header over its sessions,
//! with its details and activity in a side that toggles.

use kira_ui::forms::section_heading;
use kira_ui::scale::{
    Height, PANEL_LIST_W, PANEL_MIN_PAGE_W, PANEL_MIN_W, Radius, Space, TASK_HEADER_COMPACT_W,
    TASK_LIST_ROOM, TASK_SIDE_MAX_W, TASK_SIDE_MIN_W, TASK_SIDE_ROOM, TASK_SIDE_W,
    TASK_SPANS_MIN_SIDE_W, TASK_STATUS_SHARE, Width,
};
use kira_ui::{column, row};
use std::collections::BTreeMap;
use std::collections::HashMap;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Point, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, WeakEntity, Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::hosts::host_badge;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::inline_edit::inline_edit;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, error::error_text, key::Prefix};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, RowMenu as _, action_button, alert, empty_state,
    error_alert, icon_button, sized_of,
};
use kira_ui::forms::{InlineEdit, field};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::panel::{PANE_GAP, SplitPane, TabSpec, pane_frame, split_panes, tabs};
use kira_ui::scroll::ThumbsOf as _;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::{mark, text};
use kira_wire::adewire::{
    AttachWorktreeArgs, Board, Task as TaskRecord, TaskPatch, UpdateTaskArgs,
};
use kira_wire::bridge;

use crate::activity::Activity;
use crate::archived::Archived;
use crate::forward::Forward;
use crate::links::{LinkWrites, Links};
use crate::plan::CellPlace;
use crate::plan::PlanView;
use crate::plan::Tab;
use crate::plan::branches::Branches;
use crate::plan::card::card_menu;
use crate::plan::edit::{self, EstSlot, Estimating};
use crate::plan::family::orchestrator_badge;
use crate::plan::model::{Card, PlanModel};
use crate::sessions::Sessions;
use crate::setup::Setup;

/// One stored text of a task, written as `patch` of it.
struct StoredText<'a> {
    testid: &'static str,
    label: String,
    value: &'a str,
    task_id: String,
    patch: fn(String) -> TaskPatch,
    allow_empty: bool,
    /// The task's title, drawn as a heading.
    strong: bool,
}

impl StoredText<'_> {
    fn field(self, window: &mut Window, cx: &mut Context<PlanView>) -> Entity<InlineEdit> {
        let Self {
            testid,
            label,
            value,
            task_id,
            patch,
            allow_empty,
            strong,
        } = self;
        inline_edit(
            (testid, label),
            value,
            move |text, cx| update(task_id.clone(), patch(text), cx),
            |_, _, _| {},
            |field| {
                let field = field.once(false).allow_empty(allow_empty);
                if strong { field.strong() } else { field }
            },
            window,
            cx,
        )
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SideTab {
    #[default]
    Details,
    Activity,
}

/// Where the task's details and activity stand.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Hidden,
    /// Right of the sessions.
    Beside,
    /// In place of the sessions, when there is no room for both.
    Over,
}

/// A dragged pane's size as the whole pixels the layout stores.
fn dragged_width(size: f32) -> f64 {
    f64::from((size + 0.01).floor())
}

/// The task pane with the side beside its sessions, the divider included.
const PANE_WITH_SIDE_MIN: f32 = PANEL_MIN_W + 1. + TASK_SIDE_MIN_W;

/// The row the list and the task pane share: the window less the frame around it.
fn row_room(window: &Window) -> f32 {
    f32::from(window.viewport_size().width) - 2.0 * PANE_GAP
}

fn side_fits(window: &Window) -> bool {
    row_room(window) >= PANEL_MIN_PAGE_W + PANE_GAP + PANE_WITH_SIDE_MIN
}

#[derive(Default)]
pub(crate) struct Panel {
    /// The side tab each task was left on.
    side_tabs: HashMap<String, SideTab>,
    /// The task whose side covers its sessions in a narrow window.
    side_over: Option<String>,
    /// Whether the window last drawn holds the side beside the sessions.
    side_fits: bool,
    details_scroll: ScrollHandle,
    pub(crate) activity: Activity,
    /// The title and status fields, with the task they were built for.
    title: Option<(String, Entity<InlineEdit>)>,
    status: Option<Entity<InlineEdit>>,
    pub(crate) estimate: Option<Estimating>,
    pub(crate) estimating: AsyncAction,
    attach: AsyncAction,
    /// The task whose attach failed or is running.
    attaching: String,
    pub(crate) links: Links,
    pub(crate) link_writes: HashMap<String, LinkWrites>,
    /// A link line typed and not filed yet, per task.
    pub(crate) link_drafts: HashMap<String, String>,
    pub(crate) forward: Forward,
    pub(crate) sessions: Sessions,
    pub(crate) branches: Branches,
    pub(crate) archived: Archived,
    /// Setup blocks of the selected task, by branch.
    pub(crate) setups: BTreeMap<String, Entity<Setup>>,
    pub(crate) host_ops: crate::host_ops::HostOps,
}

impl Panel {
    /// An explicit act on the task's sessions: they show, and their terminal takes the keyboard.
    pub(crate) fn take_sessions(&mut self, task_id: &str, cx: &App) {
        // The side stayed on screen unless it covered the sessions.
        if self.side_over.take().is_some() {
            self.links.drop_card(task_id, cx);
        }
        self.sessions.request_focus(task_id);
    }

    /// `take_sessions` on `session_id`.
    pub(crate) fn show_session(&mut self, task_id: &str, session_id: &str, cx: &App) {
        self.sessions.pick(task_id, session_id);
        self.take_sessions(task_id, cx);
    }

    /// `show_session` for a jump that may meet a stopped session: the list opens on that one.
    pub(crate) fn reveal_session(&mut self, task_id: &str, session_id: &str, cx: &App) {
        self.show_session(task_id, session_id, cx);
        self.sessions.reveal(task_id, session_id);
        // The sessions show beside an open link card, which would stay over them.
        self.links.drop_card(task_id, cx);
    }
}

/// A part of the task panel under a muted heading.
pub(crate) fn section(heading: String) -> gpui::Div {
    column(Space::S2)
        .pt(Space::S4.px())
        .child(section_heading(heading).flush())
}

fn update(task_id: String, patch: TaskPatch, cx: &mut App) -> Task<Result<(), SharedString>> {
    let args = UpdateTaskArgs { task_id, patch };
    let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx);
    cx.spawn(async move |_| {
        call.await
            .map(drop)
            .map_err(|error| SharedString::from(error_text(&error)))
    })
}

impl PlanView {
    /// Selects the branch's task with its details open.
    pub(crate) fn show_branch(&mut self, branch_id: &str, cx: &mut Context<Self>) {
        let Some((task_id, ..)) = self.branch_facts(branch_id, cx) else {
            return;
        };
        self.selected = Some(task_id.clone());
        self.show_side(&task_id, SideTab::Details, cx);
    }

    /// Opens the task's side on `tab`, over its sessions when both do not fit.
    fn show_side(&mut self, task_id: &str, tab: SideTab, cx: &mut Context<Self>) {
        self.panel.side_tabs.insert(task_id.to_string(), tab);
        if self.panel.side_fits {
            self.layout.update(cx, |store, cx| store.show_ade_side(cx));
        } else {
            self.panel.side_over = Some(task_id.to_string());
        }
        cx.notify();
    }

    /// The header button and its shortcut. A narrow window swaps the sessions for the side and
    /// stores nothing.
    pub(crate) fn toggle_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.tab, Tab::Plan | Tab::Later) {
            return;
        }
        let Some(task_id) = self.selected.clone() else {
            return;
        };
        let fits = side_fits(window);
        let hides = if fits {
            self.layout.read(cx).layout(cx).panel.ade.side_open
        } else {
            self.panel.side_over.as_deref() == Some(task_id.as_str())
        };
        // The chord reaches past the link card, which would take its edit with it.
        if hides && self.ask_link_edit(Self::toggle_side, window, cx) {
            return;
        }
        if fits {
            self.panel.side_over = None;
            self.layout
                .update(cx, |store, cx| store.toggle_ade_side(cx));
        } else {
            self.panel.side_over = (!hides).then_some(task_id);
        }
        cx.notify();
    }

    pub(crate) fn side_state(&self, task_id: &str, window: &Window, cx: &App) -> Side {
        if side_fits(window) {
            if self.layout.read(cx).layout(cx).panel.ade.side_open {
                Side::Beside
            } else {
                Side::Hidden
            }
        } else if self.panel.side_over.as_deref() == Some(task_id) {
            Side::Over
        } else {
            Side::Hidden
        }
    }

    /// The task pane's drawn width and its range; a stored width is clamped, never rewritten.
    fn pane_width(&self, side: Side, window: &Window, cx: &App) -> (f32, f32, f32) {
        let room = row_room(window);
        let min = if side == Side::Beside {
            PANE_WITH_SIDE_MIN
        } else {
            PANEL_MIN_W
        };
        let max = (room - PANEL_MIN_PAGE_W - PANE_GAP).max(min);
        let stored = self.layout.read(cx).layout(cx).panel.ade.width as f32;
        let width = if stored > 0. {
            stored
        } else {
            let list = (room - TASK_LIST_ROOM).clamp(PANEL_MIN_PAGE_W, PANEL_LIST_W);
            room - list - PANE_GAP
        };
        (width.clamp(min, max), min, max)
    }

    pub(crate) fn side_tab(&self, task_id: &str) -> SideTab {
        self.panel
            .side_tabs
            .get(task_id)
            .copied()
            .unwrap_or_default()
    }

    fn pick_side(&mut self, task_id: &str, tab: SideTab, cx: &mut Context<Self>) {
        self.panel.side_tabs.insert(task_id.to_string(), tab);
        cx.notify();
    }

    /// Builds the fields of the selected task and keeps them on the stored values.
    pub(crate) fn ensure_panel(
        &mut self,
        model: &PlanModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel.side_fits = side_fits(window);
        if self.panel.side_over != self.selected {
            self.panel.side_over = None;
        }
        let Some(card) = self.selected_card(model) else {
            self.panel.title = None;
            if let Some(task_id) = self.archived_id(cx) {
                self.ensure_archived(&task_id, window, cx);
            }
            return;
        };
        let (task_id, span) = (card.task_id.clone(), card.span);
        let placeholder = SharedString::from(card.default_title.clone());
        let Some(task) = self
            .board(cx)
            .and_then(|board| board.tasks.iter().find(|task| task.id == task_id).cloned())
        else {
            return;
        };
        if self
            .panel
            .title
            .as_ref()
            .is_none_or(|(id, _)| *id != task_id)
        {
            let label = t(cx, common::FIELD_NAME_LABEL, &[]);
            let title = StoredText {
                testid: "ade-panel-title",
                label,
                value: &task.title,
                task_id: task_id.clone(),
                patch: |value| TaskPatch {
                    title: Some(value),
                    ..TaskPatch::default()
                },
                // A task without a Jira key needs its title.
                allow_empty: task.jira.is_some(),
                strong: true,
            }
            .field(window, cx);
            self.panel.title = Some((task_id.clone(), title));
            let status = StoredText {
                testid: "ade-status-input",
                label: t(cx, common::FIELD_STATUS_LABEL, &[]),
                value: &task.status,
                task_id: task_id.clone(),
                patch: |value| TaskPatch {
                    status: Some(value),
                    ..TaskPatch::default()
                },
                allow_empty: true,
                strong: false,
            };
            self.panel.status = Some(status.field(window, cx));
            self.panel.estimating.reset();
            self.panel.estimate = Some(edit::estimating(
                EstSlot::Panel,
                task_id,
                &task.est,
                span,
                Point::default(),
                window,
                cx,
            ));
        }
        if let Some((_, field)) = &self.panel.title {
            field.update(cx, |field, cx| {
                field.sync(&task.title, placeholder, window, cx);
            });
        }
        if let Some(field) = &self.panel.status {
            let none = t(cx, common::STATE_NONE_OPTION, &[]);
            field.update(cx, |field, cx| {
                field.sync(&task.status, none.into(), window, cx);
            });
        }
        if let Some(estimate) = &mut self.panel.estimate {
            estimate.follow(&task.est, span, window, cx);
        }
        let side = self.side_state(&task.id, window, cx);
        let tab = self.side_tab(&task.id);
        // A hidden side draws no artifacts: their read is dropped, so a push skips it.
        if side == Side::Hidden {
            self.panel.reset_links(Default::default(), cx);
        } else {
            self.ensure_links(&task, false, window, cx);
        }
        self.ensure_setups(&task.id, cx);
        if side != Side::Hidden && tab == SideTab::Details {
            self.ensure_rail(&task.id, cx);
            self.ensure_host_ops(&task.host_id, cx);
        }
        if side != Side::Hidden && tab == SideTab::Activity {
            self.keep_activity_scroll(&task.id);
            self.ensure_activity(&task.id, window, cx);
        }
        if matches!(self.tab, Tab::Plan | Tab::Later) {
            self.ensure_sessions(&task.id, side != Side::Over, window, cx);
        }
        self.ensure_forward(&task.id, cx);
    }

    fn main_tab(
        &self,
        task: &TaskRecord,
        card: &Card,
        side_width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let step = if task.step.is_empty() {
            t(cx, common::STATE_NONE_OPTION, &[])
        } else {
            task.step.clone()
        };
        let row = |label: String| field(label).label_column(Width::W20.px().into());
        let estimate = self.panel.estimate.as_ref().map(|open| {
            let roomy = side_width >= TASK_SPANS_MIN_SIDE_W;
            let line = self.estimate_line(EstSlot::Panel, open, roomy, cx);
            row(t(cx, space::ADE_ESTIMATE_FIELD_LABEL, &[]))
                .child(line)
                .children(self.estimate_error(EstSlot::Panel))
        });
        let fields = column(Space::S2)
            .child(
                row(t(cx, common::FIELD_STEP_LABEL, &[])).label_top().child(
                    div()
                        .flex()
                        .items_center()
                        .min_h(Height::Control.px())
                        .min_w_0()
                        .child(mark("ade-main-step", div().min_w_0().child(text(step)))),
                ),
            )
            .children(self.panel.status.clone().map(|status| {
                row(t(cx, common::FIELD_STATUS_LABEL, &[]))
                    .label_top()
                    .child(div().flex().min_w_0().child(status))
            }))
            .children(estimate)
            .children(card.parent.as_ref().map(|parent| {
                let chip = self.parent_chip("panel", parent, false, cx);
                mark(
                    "ade-task-parent-row",
                    div().child(
                        row(t(cx, space::ADE_ORCHESTRATOR_PARENT_LABEL, &[]))
                            .label_top()
                            .child(div().flex().min_w_0().child(chip)),
                    ),
                )
            }));
        let children = self
            .child_rows("ade-main-children", true, card, cx)
            .map(|rows| section(t(cx, space::ADE_ORCHESTRATOR_CHILDREN_LABEL, &[])).child(rows));
        let rail = self.step_rail(cx);
        mark(
            "ade-main-tab",
            div()
                .id("ade-main-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.panel.details_scroll)
                .pad_x(Space::S5)
                .pad_y(Space::S5)
                .children(rail.map(|rail| div().pb(Space::S4.px()).child(rail)))
                .child(mark("ade-main-fields", fields))
                .children(children)
                .child(div().pt(Space::S4.px()).child(self.main_branches(card, cx)))
                .child(div().pt(Space::S4.px()).child(self.link_strip(cx)))
                .thumbs_of(&self.panel.details_scroll),
        )
        .scroll(&self.panel.details_scroll)
    }

    /// The side's head and the tab picked in it.
    pub(crate) fn side_pane(
        &self,
        task_id: &str,
        specs: Vec<TabSpec>,
        selected: SideTab,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = match selected {
            SideTab::Details => "main",
            SideTab::Activity => "activity",
        };
        let view = cx.weak_entity();
        let task_id = task_id.to_string();
        let row = tabs("ade-side-tabs", specs, selected).on_select(move |id, _, cx| {
            let tab = if id == "activity" {
                SideTab::Activity
            } else {
                SideTab::Details
            };
            view.update(cx, |this, cx| this.pick_side(&task_id, tab, cx))
                .ok();
        });
        let side = column(Space::S0)
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(div().pad_x(Space::S3).pad_y(Space::S2).child(row))
            .child(column(Space::S0).flex_1().min_h_0().child(body));
        mark("ade-task-side", side).into_any_element()
    }

    pub(crate) fn activity_spec(cx: &App) -> TabSpec {
        TabSpec::new("activity", t(cx, common::ACTIVITY_LABEL, &[]))
            .testid("ade-panel-tab-activity")
    }

    /// The sessions, with the side beside them or in their place. The sessions keep their
    /// elements while the side only closes.
    pub(crate) fn task_split(
        &self,
        side: Side,
        sessions: Option<AnyElement>,
        aside: Option<AnyElement>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let aside = aside.unwrap_or_else(|| div().into_any_element());
        if side == Side::Over {
            return column(Space::S0)
                .flex_1()
                .min_h_0()
                .child(aside)
                .into_any_element();
        }
        let width = self.side_width(side, window, cx);
        let layout = self.layout.clone();
        let panes = vec![
            SplitPane::new(column(Space::S0).size_full().min_h_0().children(sessions))
                .min_size(PANEL_MIN_W),
            SplitPane::new(aside)
                .size(width)
                .range(TASK_SIDE_MIN_W, TASK_SIDE_MAX_W)
                .fixed()
                .visible(side == Side::Beside)
                .divider_label(t(cx, space::ADE_PANEL_SIDE_RESIZE_LABEL, &[]))
                .divider_testid("ade-side-resize-handle"),
        ];
        let split = split_panes("ade-task-split", gpui::Axis::Horizontal, panes).on_resize(
            move |sizes, _, cx| {
                if let Some(&size) = sizes.get(1) {
                    let width = dragged_width(size);
                    layout.update(cx, |store, cx| store.set_ade_side_width(width, cx));
                }
            },
        );
        div().flex_1().min_h_0().child(split).into_any_element()
    }

    /// The side's drawn width: beside the sessions, or the whole pane when it takes their place.
    fn side_width(&self, side: Side, window: &Window, cx: &App) -> f32 {
        let (pane, ..) = self.pane_width(side, window, cx);
        if side == Side::Over {
            return pane;
        }
        let stored = self.layout.read(cx).layout(cx).panel.ade.side_width as f32;
        let width = if stored > 0. {
            stored
        } else {
            (row_room(window) - TASK_SIDE_ROOM).clamp(TASK_SIDE_MIN_W, TASK_SIDE_W)
        };
        let room = (pane - PANE_WITH_SIDE_MIN + TASK_SIDE_MIN_W).max(TASK_SIDE_MIN_W);
        width.clamp(TASK_SIDE_MIN_W, TASK_SIDE_MAX_W).min(room)
    }

    /// The sessions' drawn width: the pane, less the side beside them.
    pub(crate) fn sessions_width(&self, task_id: &str, window: &Window, cx: &App) -> f32 {
        let side = self.side_state(task_id, window, cx);
        let (pane, ..) = self.pane_width(side, window, cx);
        if side == Side::Beside {
            pane - self.side_width(side, window, cx) - 1.0
        } else {
            pane
        }
    }

    pub(crate) fn side_toggle(&self, side: Side, cx: &mut Context<Self>) -> AnyElement {
        let open = side != Side::Hidden;
        let (label, glyph) = if open {
            (space::ADE_PANEL_SIDE_HIDE_TOOLTIP, "layout-sidebar-right")
        } else {
            (
                space::ADE_PANEL_SIDE_SHOW_TOOLTIP,
                "layout-sidebar-right-off",
            )
        };
        let label = t(cx, label, &[]);
        let card = tooltip_card(label.clone()).shortcut(chord(ShortcutId::AdeToggleTaskPanel, cx));
        let view = cx.weak_entity();
        icon_button("ade-side-toggle", glyph, label)
            .tooltip(card)
            .pressed(open)
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| this.toggle_side(window, cx))
                    .ok();
            })
            .into_any_element()
    }

    fn selected_card<'a>(&self, model: &'a PlanModel) -> Option<&'a Card> {
        let selected = self.selected.as_deref()?;
        model.cards().find(|card| card.task_id == selected)
    }

    /// The page with the panel to its right, the divider writing the stored width.
    pub(crate) fn with_panel(
        &self,
        page: Div,
        model: Option<&PlanModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = model
            .and_then(|model| self.selected_card(model))
            .map(|card| card.task_id.clone())
            .or_else(|| self.archived_id(cx));
        let side = shown.map_or(Side::Hidden, |id| self.side_state(&id, window, cx));
        let room = row_room(window);
        let (width, min, max) = self.pane_width(side, window, cx);
        let layout = self.layout.clone();
        let panes = vec![
            // A window too narrow for both squeezes the page, not the panel.
            SplitPane::new(page.size_full().min_h_0())
                .min_size(PANEL_MIN_PAGE_W.min((room - min).max(0.))),
            SplitPane::new(self.panel_pane(model, window, cx))
                .size(width)
                .range(min, max)
                .fixed()
                .divider_label(t(cx, space::ADE_PANEL_RESIZE_LABEL, &[]))
                .divider_testid("ade-panel-resize-handle"),
        ];
        let split = split_panes("ade-panel-split", gpui::Axis::Horizontal, panes)
            .gutter(PANE_GAP)
            .on_resize(move |sizes, _, cx| {
                if let Some(&size) = sizes.get(1) {
                    let width = dragged_width(size);
                    layout.update(cx, |store, cx| store.set_ade_width(width, cx));
                }
            });
        div().flex_1().min_h_0().child(split).into_any_element()
    }

    fn panel_pane(
        &self,
        model: Option<&PlanModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let card = model.and_then(|model| self.selected_card(model));
        let body = match (model, card) {
            (_, Some(card)) => {
                let task = self.board(cx).and_then(|board| {
                    board
                        .tasks
                        .iter()
                        .find(|task| task.id == card.task_id)
                        .cloned()
                });
                let body = task.map(|task| self.task_body(&task, card, window, cx));
                let side = self.side_state(&card.task_id, window, cx);
                kira_ui::column(Space::S0)
                    .size_full()
                    .child(self.task_header(card, side, window, cx))
                    .children(body)
                    .into_any_element()
            }
            (Some(_), None) if self.archived_id(cx).is_some() => {
                let id = self.archived_id(cx).unwrap_or_default();
                self.archived_panel(&id, window, cx)
            }
            (Some(_), None) => mark(
                "ade-panel-empty",
                div().size_full().child(
                    empty_state(t(cx, space::ADE_PANEL_EMPTY, &[]))
                        .description(t(cx, space::ADE_PANEL_EMPTY_HINT, &[]))
                        .icon("tasklist")
                        .fill(true),
                ),
            )
            .into_any_element(),
            (None, None) => empty_state(t(cx, space::ADE_PLAN_VIEW_LOADING_LOADING, &[]))
                .fill(true)
                .into_any_element(),
        };
        mark(
            "ade-panel",
            pane_frame(column(Space::S0).size_full().child(body)),
        )
    }

    fn task_body(
        &self,
        task: &TaskRecord,
        card: &Card,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let side = self.side_state(&task.id, window, cx);
        let aside = (side != Side::Hidden).then(|| {
            let tab = self.side_tab(&task.id);
            let body = match tab {
                SideTab::Details => {
                    let width = self.side_width(side, window, cx);
                    self.main_tab(task, card, width, cx).into_any_element()
                }
                SideTab::Activity => self.activity_tab(&task.id, window, cx),
            };
            let details = TabSpec::new("main", t(cx, common::DETAILS_TITLE, &[]))
                .testid("ade-panel-tab-main");
            let specs = vec![details, Self::activity_spec(cx)];
            self.side_pane(&task.id, specs, tab, body, cx)
        });
        let sessions = (side != Side::Over)
            .then(|| self.sessions_tab(&task.id, window, cx).into_any_element());
        self.task_split(side, sessions, aside, window, cx)
    }

    fn task_header(
        &self,
        card: &Card,
        side: Side,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (pane, ..) = self.pane_width(side, window, cx);
        // A narrow header names its host and its orchestrator by icon.
        let compact = pane < TASK_HEADER_COMPACT_W;
        let status = CellPlace::Panel {
            max: px(pane * TASK_STATUS_SHARE),
        };
        let board = self.board(cx);
        let task = board
            .as_ref()
            .and_then(|board| board.tasks.iter().find(|task| task.id == card.task_id));
        let review = task.filter(|task| task.kind == "review").map(|task| {
            let owner = if task.owner.is_empty() {
                t(cx, space::ADE_TASK_PANEL_SOMEONE_LABEL, &[])
            } else {
                task.owner.clone()
            };
            let note = t(
                cx,
                space::ADE_TASK_PANEL_REVIEW_NOTE_BODY,
                &[("owner", Arg::Text(owner))],
            );
            mark(
                "ade-panel-review-note",
                div().child(alert(AlertVariant::Info).child(text(note))),
            )
        });
        let title = self
            .panel
            .title
            .as_ref()
            .filter(|(id, _)| *id == card.task_id)
            .map(|(_, field)| field.clone());
        let runs = self.automations_block(&card.task_id, cx);
        let title = title.map(|field| {
            let tip = tooltip(card.title.clone(), None);
            div()
                .id("ade-panel-title-box")
                .flex_1()
                .min_w(Width::W40.px())
                .delayed_tooltip(tip)
                .child(sized_of(TextSize::Lg, field).flex().min_w_0())
        });
        let lead = kira_ui::row(Space::S3)
            .flex_1()
            .min_w(Width::W56.px())
            .tall(Height::ControlLg)
            .child(self.status_cell(card, status, cx))
            .child(host_badge("panel", &card.host_id, compact, cx))
            .children((!card.children.is_empty()).then(|| orchestrator_badge("panel", compact, cx)))
            .children(title);
        // The actions wrap under the title only in a pane too narrow for one line.
        let trail = kira_ui::row(Space::S2)
            .flex_none()
            .ml_auto()
            .child(self.panel_actions(card, cx))
            .child(self.side_toggle(side, cx));
        let head = column(Space::S2)
            .id("ade-panel-head-body")
            .pad_x(Space::S5)
            .pt(Space::S4.px())
            .pb(Space::S3.px())
            .bg(card.hue.bands().0.hsla())
            .rounded_t(Radius::Md.px())
            .child(kira_ui::row(Space::S3).flex_wrap().child(lead).child(trail));
        // Empty notes take no padding: the sessions then sit right under the band.
        let mut notes: Vec<AnyElement> = runs
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect();
        notes.extend(self.unattached(&card.task_id, board.as_deref(), cx));
        notes.extend(review.map(IntoElement::into_any_element));
        notes.extend(
            self.forward_bar(cx)
                .into_iter()
                .map(IntoElement::into_any_element),
        );
        notes.extend(self.action_error(&card.task_id));
        // Holds no tab stop: the menu keys reach it from the controls inside.
        let focus = self.focus_mark("panel-head".into(), cx);
        let head = head
            .track_focus(&focus)
            .row_menu(&focus, card_menu(&card.task_id, cx));
        kira_ui::column(Space::S0)
            .child(mark("ade-panel-head", mark("ade-task-band", head)))
            .when(!notes.is_empty(), |el| {
                el.child(
                    column(Space::S2)
                        .pad_x(Space::S5)
                        .pad_y(Space::S2)
                        .children(notes),
                )
            })
    }

    pub(crate) fn action_error(&self, task_id: &str) -> Option<AnyElement> {
        let error = self.panel.sessions.action_error(task_id)?;
        error_alert("ade-panel-action-error", Some(error.clone()))
            .into_iter()
            .next()
            .map(IntoElement::into_any_element)
    }

    /// Worktrees found in the task's repos that may be its own; the person picks.
    fn unattached(
        &self,
        task_id: &str,
        board: Option<&Board>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let found = board
            .into_iter()
            .flat_map(|board| &board.unattached)
            .filter(|w| w.candidates.iter().any(|id| id == task_id));
        let mine = self.panel.attaching == task_id;
        let mut rows: Vec<AnyElement> = found
            .enumerate()
            .map(|(at, w)| {
                let note = t(
                    cx,
                    space::ADE_NEEDS_WHAT_WORKTREE_UNATTACHED_LABEL,
                    &[
                        ("path", Arg::Text(w.path.clone())),
                        ("branch", Arg::Text(w.branch.clone())),
                    ],
                );
                let args = AttachWorktreeArgs {
                    task_id: task_id.to_string(),
                    code_repo_id: w.code_repo_id.clone(),
                    path: w.path.clone(),
                };
                let view = cx.weak_entity();
                let attach =
                    action_button(SharedString::from(format!("ade-unattached-attach-{at}")))
                        .label(t(cx, common::ACTION_ATTACH_LABEL, &[]))
                        .variant(ButtonVariant::DialogPrimary)
                        .size(ButtonSize::Kira)
                        .pending(mine && self.panel.attach.pending())
                        .on_press(move |_, cx| attach(&view, args.clone(), cx));
                mark(
                    "ade-unattached-row",
                    div().child(
                        alert(AlertVariant::Info).child(
                            row(Space::S4)
                                .child(div().flex_1().truncate().child(text(note)))
                                .child(mark("ade-unattached-attach", div().child(attach))),
                        ),
                    ),
                )
                .into_any_element()
            })
            .collect();
        if mine && let Some(error) = self.panel.attach.error() {
            let line = error_alert("ade-unattached-error", Some(error.to_string()));
            rows.extend(line.into_iter().map(IntoElement::into_any_element));
        }
        rows
    }
}

fn attach(view: &WeakEntity<PlanView>, args: AttachWorktreeArgs, cx: &mut App) {
    view.update(cx, |this, cx| {
        this.panel.attaching.clone_from(&args.task_id);
        // The row leaves before the write answers; the read after it puts a refused one back.
        if let Some(mut board) = this.board(cx).map(|board| (*board).clone()) {
            board
                .unattached
                .retain(|w| w.code_repo_id != args.code_repo_id || w.path != args.path);
            client::set_answer(bridge::ADE_TASK_SERVICE_BOARD, [(); 0], board, cx);
        }
        this.panel.attach.run(
            cx,
            |this: &mut PlanView| &mut this.panel.attach,
            |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ATTACH_WORKTREE, (args,), cx);
                cx.spawn(async move |_, cx| {
                    let done = call.await;
                    cx.update(|cx| {
                        let board = Prefix::method(bridge::ADE_TASK_SERVICE_BOARD);
                        client::invalidate(&board, cx);
                    });
                    done
                })
            },
            |_, _, _| {},
        );
        cx.notify();
    })
    .ok();
}
