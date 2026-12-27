//! The task panel beside the Plan and Later pages: the selected task's header and Main tab.

use kira_ui::forms::section_heading;
use kira_ui::layout::backed;
use kira_ui::scale::{Height, PANEL_LIST_W, PANEL_MIN_PAGE_W, PANEL_MIN_W, Radius, Space};
use kira_ui::{column, row};
use std::collections::BTreeMap;
use std::collections::HashMap;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Point, SharedString, StatefulInteractiveElement as _, Styled as _, Task,
    WeakEntity, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::hosts::host_badge;
use kira_core::text::t;
use kira_core::view::inline_edit::inline_edit;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, error::error_text, key::Prefix};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, RowMenu as _, action_button, alert, empty_state,
    error_alert, sized_of,
};
use kira_ui::forms::{InlineEdit, Orientation, field};
use kira_ui::panel::{PANE_GAP, SplitPane, TabSpec, pane_frame, split_panes, tabs};
use kira_ui::scroll::ScrollThumbs as _;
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
pub(crate) enum PanelTab {
    #[default]
    Main,
    Activity,
    Sessions,
}

#[derive(Default)]
pub(crate) struct Panel {
    /// The tab each task was left on.
    tabs: HashMap<String, PanelTab>,
    pub(crate) activity: Activity,
    /// The title and waiting fields, with the task they were built for.
    title: Option<(String, Entity<InlineEdit>)>,
    waiting: Option<Entity<InlineEdit>>,
    pub(crate) estimate: Option<Estimating>,
    pub(crate) estimating: AsyncAction,
    attach: AsyncAction,
    /// The task whose attach failed or is running.
    attaching: String,
    pub(crate) links: Links,
    pub(crate) link_writes: HashMap<String, LinkWrites>,
    pub(crate) forward: Forward,
    pub(crate) sessions: Sessions,
    pub(crate) branches: Branches,
    pub(crate) archived: Archived,
    /// Setup blocks of the selected task, by branch.
    pub(crate) setups: BTreeMap<String, Entity<Setup>>,
    pub(crate) host_ops: crate::host_ops::HostOps,
}

impl Panel {
    /// Puts `task_id` on its Sessions tab with `session_id`, its terminal taking the keyboard.
    pub(crate) fn show_session(&mut self, task_id: &str, session_id: &str) {
        self.tabs.insert(task_id.to_string(), PanelTab::Sessions);
        self.sessions.pick(task_id, session_id);
        self.sessions.request_focus(task_id);
        self.links.drop_card(task_id);
    }

    /// `show_session` for a jump that may meet a stopped session: the list opens on that one.
    pub(crate) fn reveal_session(&mut self, task_id: &str, session_id: &str) {
        self.show_session(task_id, session_id);
        self.sessions.reveal(task_id, session_id);
    }
}

/// A part of the task panel under a muted heading.
pub(crate) fn section(heading: String) -> gpui::Div {
    column(Space::S2)
        .pt(Space::S5.px())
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
    /// Selects the branch's task on its Main tab.
    pub(crate) fn show_branch(&mut self, branch_id: &str, cx: &mut Context<Self>) {
        let Some((task_id, ..)) = self.branch_facts(branch_id, cx) else {
            return;
        };
        self.panel.tabs.insert(task_id.clone(), PanelTab::Main);
        self.selected = Some(task_id);
        cx.notify();
    }

    /// Builds the fields of the selected task and keeps them on the stored values.
    pub(crate) fn ensure_panel(
        &mut self,
        model: &PlanModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
            let label = t(cx, space::ADE_WAITING_ON_LABEL, &[]);
            let waiting = StoredText {
                testid: "ade-waiting-on-input",
                label,
                value: &task.waiting_on,
                task_id: task_id.clone(),
                patch: |value| TaskPatch {
                    waiting_on: Some(value),
                    ..TaskPatch::default()
                },
                allow_empty: true,
                strong: false,
            };
            self.panel.waiting = Some(waiting.field(window, cx));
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
        if let Some(field) = &self.panel.waiting {
            field.update(cx, |field, cx| {
                field.sync(&task.waiting_on, SharedString::default(), window, cx);
            });
        }
        if let Some(estimate) = &mut self.panel.estimate {
            estimate.follow(&task.est, span, window, cx);
        }
        // The Sessions tab draws no artifacts: their read is dropped, so a push skips it.
        if self.panel_tab(&task.id) == PanelTab::Sessions {
            self.panel.links = Default::default();
        } else {
            self.ensure_links(&task, false, window, cx);
        }
        self.ensure_setups(&task.id, cx);
        if self.panel_tab(&task.id) == PanelTab::Main {
            self.ensure_rail(&task.id, cx);
            self.ensure_host_ops(&task.host_id, cx);
        }
        if self.panel_tab(&task.id) == PanelTab::Activity {
            self.keep_activity_scroll(&task.id);
            self.ensure_activity(&task.id, window, cx);
        }
        if self.panel_tab(&task.id) == PanelTab::Sessions {
            self.ensure_sessions(&task.id, window, cx);
        }
        self.ensure_forward(&task.id, cx);
    }

    fn main_tab(
        &self,
        task: &TaskRecord,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let step = if task.step.is_empty() {
            t(cx, common::STATE_NONE_OPTION, &[])
        } else {
            task.step.clone()
        };
        let row = |label: String| field(label).orientation(Orientation::Responsive);
        let estimate = self.panel.estimate.as_ref().map(|open| {
            let line = self.estimate_line(EstSlot::Panel, open, cx);
            row(t(cx, space::ADE_ESTIMATE_FIELD_LABEL, &[]))
                .child(line)
                .children(self.estimate_error(EstSlot::Panel))
        });
        let fields = column(Space::S4)
            .child(
                row(t(cx, common::FIELD_STEP_LABEL, &[])).child(
                    div()
                        .flex()
                        .items_center()
                        .control_height_lg()
                        .child(mark("ade-main-step", div().truncate().child(text(step)))),
                ),
            )
            .children(self.panel.waiting.clone().map(|waiting| {
                row(t(cx, space::ADE_WAITING_ON_LABEL, &[])).child(div().flex().child(waiting))
            }))
            .children(estimate)
            .children(card.parent.as_ref().map(|parent| {
                let chip = self.parent_chip("panel", parent, false, cx);
                mark(
                    "ade-task-parent-row",
                    div().child(
                        row(t(cx, space::ADE_ORCHESTRATOR_PARENT_LABEL, &[]))
                            .child(div().flex().child(chip)),
                    ),
                )
            }));
        let children = self
            .child_rows("ade-main-children", card, cx)
            .map(|rows| section(t(cx, space::ADE_ORCHESTRATOR_CHILDREN_LABEL, &[])).child(rows));
        let sessions = self.main_agents(&task.id, cx);
        let rail = self.step_rail(cx);
        mark(
            "ade-main-tab",
            div()
                .id("ade-main-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pad_x(Space::S5)
                .pad_y(Space::S5)
                .children(rail.map(|rail| div().pb(Space::S5.px()).child(rail)))
                .child(mark("ade-main-fields", fields))
                .children(children)
                .children(sessions)
                .child(div().pt(Space::S5.px()).child(self.main_branches(card, cx)))
                .child(div().pt(Space::S5.px()).child(self.link_strip(cx)))
                .thumbs(),
        )
    }

    pub(crate) fn panel_tab(&self, task_id: &str) -> PanelTab {
        self.panel.tabs.get(task_id).copied().unwrap_or_default()
    }

    /// Shows a tab the person picked; Sessions puts its terminal on the keyboard.
    pub(crate) fn pick_tab(&mut self, task_id: &str, tab: PanelTab, cx: &mut Context<Self>) {
        if tab == PanelTab::Sessions {
            self.panel.sessions.request_focus(task_id);
        }
        self.panel.tabs.insert(task_id.to_string(), tab);
        cx.notify();
    }

    fn tab_row(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let selected = match self.panel_tab(&task_id) {
            PanelTab::Main => "main",
            PanelTab::Activity => "activity",
            PanelTab::Sessions => "sessions",
        };
        let live = self
            .sessions(cx)
            .iter()
            .filter(|s| s.task_id == task_id && s.state == "running")
            .count();
        let specs = vec![
            TabSpec::new("main", t(cx, common::MAIN_LABEL, &[])).testid("ade-panel-tab-main"),
            TabSpec::new("activity", t(cx, common::ACTIVITY_LABEL, &[]))
                .testid("ade-panel-tab-activity"),
            TabSpec::new("sessions", t(cx, space::COMMON_SESSIONS_LABEL, &[]))
                .testid("ade-panel-tab-sessions")
                .count(live),
        ];
        let view = cx.weak_entity();
        let row = tabs("ade-panel-tabs", specs, selected).on_select(move |id, _, cx| {
            let tab = match id {
                "activity" => PanelTab::Activity,
                "sessions" => PanelTab::Sessions,
                _ => PanelTab::Main,
            };
            view.update(cx, |this, cx| this.pick_tab(&task_id, tab, cx))
                .ok();
        });
        // As the web's bar, the actions take a second line when the panel is narrow.
        let bar = kira_ui::row(Space::S0)
            .flex_wrap()
            .pad_x(Space::S3)
            .pad_y(Space::S2)
            .child(div().flex_1().child(row))
            .child(div().ml_auto().child(self.panel_actions(card, cx)));
        let bar = mark("panel-bar", bar).data("slot", "panel-bar");
        mark("ade-panel-bar-band", backed(card.hue.bands().0, bar))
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
        // The row the two panes share: the window less the frame around it.
        let room = f32::from(window.viewport_size().width) - 2.0 * PANE_GAP;
        let max = (room - PANEL_MIN_PAGE_W).max(PANEL_MIN_W);
        let stored = self.layout.read(cx).layout(cx).panel.ade.width as f32;
        let width = if stored > 0. {
            stored
        } else {
            room - PANEL_LIST_W
        };
        let layout = self.layout.clone();
        let panes = vec![
            // A window too narrow for both squeezes the page, not the panel.
            SplitPane::new(page.size_full().min_h_0())
                .min_size(PANEL_MIN_PAGE_W.min((room - PANEL_MIN_W).max(0.))),
            SplitPane::new(self.panel_pane(model, window, cx))
                .size(width.clamp(PANEL_MIN_W, max))
                .range(PANEL_MIN_W, max)
                .fixed()
                .divider_label(t(cx, space::ADE_PANEL_RESIZE_LABEL, &[]))
                .divider_testid("ade-panel-resize-handle"),
        ];
        let split = split_panes("ade-panel-split", gpui::Axis::Horizontal, panes)
            .gutter(PANE_GAP)
            .on_resize(move |sizes, _, cx| {
                if let Some(&size) = sizes.get(1) {
                    let width = f64::from((size + 0.01).floor());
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
                let body = task.map(|task| match self.panel_tab(&task.id) {
                    PanelTab::Main => self.main_tab(&task, card, cx).into_any_element(),
                    PanelTab::Activity => self.activity_tab(&task.id, window, cx),
                    PanelTab::Sessions => {
                        self.sessions_tab(&task.id, window, cx).into_any_element()
                    }
                });
                kira_ui::column(Space::S0)
                    .size_full()
                    .child(self.task_header(card, cx))
                    .child(self.tab_row(card, cx))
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

    fn task_header(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
        let head = column(Space::S2)
            .id("ade-panel-head-body")
            .pad_x(Space::S5)
            .pt(Space::S4.px())
            .pb(Space::S2.px())
            .bg(card.hue.bands().0.hsla())
            .rounded_t(Radius::Md.px())
            .child(
                kira_ui::row(Space::S3)
                    .tall(Height::ControlLg)
                    .child(self.status_cell(card, CellPlace::Panel, cx))
                    .child(host_badge("panel", &card.host_id, cx))
                    .children(
                        (!card.children.is_empty()).then(|| orchestrator_badge("panel", false, cx)),
                    )
                    .children(
                        title.map(|field| sized_of(TextSize::Lg, field).flex().flex_1().min_w_0()),
                    ),
            );
        // Empty notes take no padding: the tab row then sits right under the band.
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
