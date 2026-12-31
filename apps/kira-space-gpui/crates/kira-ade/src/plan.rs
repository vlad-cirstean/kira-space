//! The Plan: day bands of task cards, over the board and the reads around it.

mod acts;
mod add;
mod add_link;
mod archive;
mod ask;
pub(crate) mod branches;
pub(crate) mod card;
mod day;
mod drag;
pub(crate) mod edit;
pub(crate) mod family;
mod finder;
mod fit;
mod flow;
pub(crate) mod fold;
mod jump;
mod later;
pub(crate) mod menu;
pub(crate) mod model;
mod pr_tip;
mod row;
mod rowact;
pub(crate) mod said;
mod sandbox;
pub(crate) mod shell;
pub(crate) mod status;
pub(crate) use status::CellPlace;
pub(crate) mod tip;

use add::{AddForm, CardAdd};
use drag::PlanDrag;
use edit::Estimating;
use kira_core::runs::RunList;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::toasts::toast_error;
use kira_ui::list::{RowLook, list_row};
use kira_ui::scale::{DIALOG_TOP, HISTORY_DOT_X, Height, IconSize, Radius, Space, Width};
use kira_ui::timer::{Interval, each_second};
use kira_ui::{Ground, pane_root};
use kira_ui::{column, row};
use later::ShelfDrag;
use shell::Capture;
pub(crate) use shell::Tab;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::BoardTasks;
use crate::agents::AgentsPage;
use crate::draft_editor::DraftPage as _;
use crate::launch::HostsEditor;
use crate::ops::Ops;
use crate::panel::Panel;
use crate::repos::ReposPage;
use crate::workflows::WorkflowsPage;
use gpui::{App, AppContext as _, Bounds, Entity, FocusHandle, Pixels, Point, point};
use kira_core::ade_pages::ReposAsk;
use kira_core::tabs::store::TabsStore;
use kira_core::view::agent_start::{self, ServicesGate};
use kira_core::view::window_boot::WindowStores;
use kira_core::workspace::WorkspaceStore;
use kira_ui::forms::InlineEdit;
use kira_ui::scroll::ThumbsOf as _;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyWindowHandle, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, WindowId, div, px,
};
use kira_ade_state::activity::{HookState, with_held, with_tui_activity};
use kira_ade_state::board::calendar::LATER;
use kira_ade_state::board::drop::DropTarget;
use kira_core::agents::{AgentSessions, Phase};
use kira_core::behaviour::action::AsyncAction;
use kira_core::commands::{Commands, Registration};
use kira_core::hosts::HostList;
use kira_core::layout::LayoutStore;
use kira_core::oplog::OpLog;
use kira_core::repos::CodeRepos;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::ShortcutId;
use kira_core::stores::Shared;
use kira_core::terminals::mobile::MobileTerminals;
use kira_core::terminals::store::TerminalStore;
use kira_core::text::t;
use kira_core::view::layers::{LayerSlot, LayerStack, follow};
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::tree_panel::row_height;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{
    client::{self, Keep},
    error::error_text,
    hub,
    key::Key,
    key::Prefix,
    query::Query,
};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, Press, action_button, clipped, empty_state, inked, inked_medium,
    pointer_menu, sized, subtle,
};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark};
use kira_wire::adewire::{
    Board, ChangeRequestsResult, HistoryResult, RefreshArgs, RemoteOpError, Repo, ReposResult,
    Session, SessionsResult,
};
use kira_wire::agentsvc::{Entry as AgentEntry, Info};
use kira_wire::approvals::Item;
use kira_wire::bridge::{self, AdeTaskLaunchers};
use kira_wire::channels::AGENT_EVENT;

use self::model::{BandModel, HistoryLine, Inputs, PlanModel};
use crate::text::count;

/// The read repos, shared with the cache; empty until they load.
pub(crate) struct Repos(Option<Arc<ReposResult>>);

impl std::ops::Deref for Repos {
    type Target = [Repo];

    fn deref(&self) -> &[Repo] {
        self.0.as_ref().map_or(&[], |read| read.repos.as_slice())
    }
}

pub(crate) struct Queries {
    board: Query<Board>,
    sessions: Query<SessionsResult>,
    pub(crate) history: Query<HistoryResult>,
    pub(crate) change_requests: Query<ChangeRequestsResult>,
    repos: Query<ReposResult>,
    approvals: Query<Vec<Item>>,
    launchers: Query<AdeTaskLaunchers>,
    agent: Query<Info>,
    agents: Query<Vec<AgentEntry>>,
}

/// A read with no arguments, renewed by the pushes of its service.
macro_rules! read {
    ($method:expr, $cx:expr) => {
        Query::new(&Key::new($method, &[])?, Keep::Idle, $cx)
    };
}

impl Queries {
    fn new(cx: &mut Context<PlanView>) -> Result<Self, serde_json::Error> {
        Ok(Self {
            board: read!(bridge::ADE_TASK_SERVICE_BOARD, cx),
            sessions: read!(bridge::ADE_TASK_SERVICE_SESSIONS, cx),
            history: read!(bridge::ADE_TASK_SERVICE_HISTORY, cx),
            change_requests: read!(bridge::ADE_TASK_SERVICE_CHANGE_REQUESTS, cx),
            repos: read!(bridge::ADE_TASK_SERVICE_REPOS, cx),
            approvals: read!(bridge::APPROVALS_SERVICE_LIST, cx),
            launchers: read!(bridge::ADE_TASK_SERVICE_TASK_FILES_LAUNCHERS, cx),
            agent: read!(bridge::AGENT_SERVICE_INFO, cx),
            agents: read!(bridge::AGENT_SERVICE_LIST, cx),
        })
    }
}

pub(crate) use add::watched;
pub(crate) use flow::launch_agent_terminal;
pub(crate) use kira_core::view::agent_start::open_agent_terminal;

type Anchor = std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>;

pub(crate) struct PlanView {
    pub(crate) tab: Tab,
    /// Focus of the board's card heads and branch rows, which Review code reads.
    pub(crate) focus_marks: RefCell<HashMap<String, FocusHandle>>,
    /// Where each card's head was drawn, for menus a key opens.
    head_anchors: RefCell<HashMap<String, Anchor>>,
    /// Built at the first visit of its tab.
    repos_page: Option<Entity<ReposPage>>,
    agents_page: Option<Entity<AgentsPage>>,
    workflows_page: Option<Entity<WorkflowsPage>>,
    pub(crate) workspace: Entity<WorkspaceStore>,
    pub(crate) tabs: Entity<TabsStore>,
    pub(crate) gate: Entity<ServicesGate>,
    pub(crate) hosts_editor: Option<HostsEditor>,
    pub(crate) hosts_save: AsyncAction,
    pub(crate) hosts_layer: LayerSlot,
    capture: Capture,
    shelf_drag: ShelfDrag,
    add: Option<Box<AddForm>>,
    add_draft: Option<add::Draft>,
    finder: Option<finder::Finder>,
    adding: AsyncAction,
    card_add: Option<CardAdd>,
    card_repo: AsyncAction,
    pub(crate) ops: Ops,
    /// Tasks whose archive risk is being read.
    reading_risk: HashMap<String, AsyncAction>,
    tick: Option<Interval>,
    renaming: Option<(String, Option<Entity<InlineEdit>>)>,
    estimating: Option<Estimating>,
    /// The estimate chip that opened the popover, which a press on it closes.
    estimate_chip_at: Bounds<Pixels>,
    estimate: AsyncAction,
    /// The task whose sandbox popover is open, and where.
    sandbox_popover_at: Option<(String, Bounds<Pixels>)>,
    /// The bottom right of the Add button, which the Add popover hangs from.
    add_anchor: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    sandbox_ack: AsyncAction,
    /// Branches whose review window is being asked for.
    pub(crate) reviewing: HashMap<String, AsyncAction>,
    /// The send of each dialog by instance; it outlives its dialog.
    sends: HashMap<u64, AsyncAction>,
    /// Asked by the card menu; the next draw opens it.
    pending_estimate: Option<String>,
    /// Where the card menu last opened.
    menu_at: Point<Pixels>,
    pub(crate) queries: Option<Queries>,
    hooks: Entity<AgentSessions>,
    pub(crate) selected: Option<String>,
    /// The archived-children list that is open: its owner and where it opened.
    pub(crate) archived_children: Option<(String, Bounds<Pixels>)>,
    pub(crate) panel: Panel,
    pub(crate) layout: Entity<LayoutStore>,
    /// Tasks whose folded branch rows are open.
    unfolded: HashSet<String>,
    show_all: bool,
    show_history: bool,
    scroll: ScrollHandle,
    refresh: AsyncAction,
    /// The automation row whose outcome is open.
    pub(crate) expanded_run: Option<String>,
    drag: PlanDrag,
    jump: jump::Jump,
    /// The open agent dialog, and how many were opened before it.
    asking: Option<Box<ask::Asking>>,
    asked: u64,
    /// This window's dialog layers for the agent dialog and the confirm above it.
    asking_layer: LayerSlot,
    layers: Option<Entity<LayerStack>>,
    /// Delivered prompts whose turn is still awaited.
    turns: Vec<flow::Waiting>,
    window: AnyWindowHandle,
    pub(crate) window_key: String,
    /// `app.new`, held while Agents is the active module.
    new_chord: Option<Registration>,
    review_chord: Option<Registration>,
    side_chord: Option<Registration>,
    view: WeakEntity<PlanView>,
    _subscriptions: Vec<Subscription>,
}

/// The listed sessions as they stand: a terminal agent's activity taken from its hooks, and a
/// session with a request held for approval asking for the user.
pub(crate) fn live_sessions(
    listed: &[Session],
    hooks: &AgentSessions,
    queue: &[Item],
) -> Vec<Session> {
    let mut sessions = listed.to_vec();
    for session in &mut sessions {
        let hook = hooks.activity_for(&session.terminal_id).map(|a| HookState {
            phase: match a.phase {
                Phase::Idle => "idle",
                Phase::Working => "working",
                Phase::Attention => "attention",
                Phase::Waiting => "waiting",
            }
            .to_string(),
            background: a.background,
            at: Some(a.at),
        });
        with_tui_activity(session, hook.as_ref());
    }
    with_held(&mut sessions, queue);
    sessions
}

impl PlanView {
    /// Where a task's head was last drawn: a menu opened by chord hangs under it.
    pub(crate) fn head_anchor(&self, task_id: &str) -> Anchor {
        let mut anchors = self.head_anchors.borrow_mut();
        anchors.entry(task_id.to_string()).or_default().clone()
    }

    /// A tab stop for a row of the board, the same handle across frames.
    pub(super) fn stop(&self, key: String, cx: &App) -> FocusHandle {
        self.focus_mark(key, cx).tab_stop(true)
    }

    /// What a pressed row runs on this view.
    pub(super) fn press_of(
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Press {
        let view = cx.entity();
        Rc::new(move |_, cx| view.update(cx, |this, cx| run(this, cx)))
    }

    fn hold_new_chord(&mut self, ade: bool, window: &Window, cx: &mut Context<Self>) {
        if !ade {
            self.new_chord = None;
            self.review_chord = None;
            self.side_chord = None;
        } else if self.new_chord.is_none() {
            let view = cx.weak_entity();
            self.review_chord = Some(Commands::register(
                window,
                ShortcutId::AdeReviewCode,
                move |window, cx| {
                    view.update(cx, |this, cx| this.review_code(window, cx))
                        .ok();
                },
                cx,
            ));
            let view = cx.weak_entity();
            self.side_chord = Some(Commands::register(
                window,
                ShortcutId::AdeToggleTaskPanel,
                move |window, cx| {
                    view.update(cx, |this, cx| this.toggle_side(window, cx))
                        .ok();
                },
                cx,
            ));
            let view = cx.weak_entity();
            self.new_chord = Some(Commands::register(
                window,
                ShortcutId::AppNew,
                move |window, cx| {
                    let at = point(window.viewport_size().width / 2., px(DIALOG_TOP));
                    view.update(cx, |this, cx| this.open_add(at, None, window, cx))
                        .ok();
                },
                cx,
            ));
        }
    }

    pub(crate) fn new(
        window_key: String,
        stores: WindowStores,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let queries = Queries::new(cx)
            .map_err(|error| kira_core::log::warn("ade", "plan reads", Some(&error)))
            .ok();
        let hooks = cx.new(|cx| {
            let mut hooks = AgentSessions::default();
            hooks.follow(cx);
            hooks
        });
        let mode = stores.mode;
        let mut subscriptions = vec![
            SettingsStore::observe(cx),
            cx.observe(&stores.layout, |_, _, cx| cx.notify()),
            cx.observe_global::<BoardTasks>(|this, cx| this.take_asked(cx)),
            cx.observe_global_in::<ReposAsk>(window, |this, window, cx| {
                this.take_repos_ask(window, cx);
            }),
            cx.observe(&hooks, |this, _, cx| {
                this.turns_live(cx);
                cx.notify();
            }),
        ];
        let id = window.window_handle().window_id();
        let terminals = TerminalStore::shared(cx);
        subscriptions.push(cx.observe(&terminals, |_, _, cx| cx.notify()));
        subscriptions.extend(
            Shared::<OpLog>::try_get(cx)
                .map(|log| cx.observe(&log, move |this, _, cx| this.mirror_ops(id, cx))),
        );
        let weak = cx.entity().downgrade();
        subscriptions.push(hub::subscribe(AGENT_EVENT, cx, move |push, cx| {
            if let Ok(event) = push.payload {
                weak.update(cx, |this, _| this.turn_event(&event)).ok();
            }
        }));
        if let Some(queries) = &queries {
            subscriptions.extend([
                queries.board.observe(cx),
                queries.sessions.observe(cx),
                queries.history.observe(cx),
                queries.change_requests.observe(cx),
                queries.repos.observe(cx),
                queries.approvals.observe(cx),
                queries.launchers.observe(cx),
                queries.agent.observe(cx),
            ]);
        }
        let layers = OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.layers);
        subscriptions.extend(layers.as_ref().map(|layers| follow(layers, cx)));
        subscriptions.extend(
            Shared::<MobileTerminals>::try_get(cx)
                .map(|phones| cx.observe(&phones, |_, _, cx| cx.notify())),
        );
        let runs = RunList::shared(cx);
        subscriptions.push(cx.observe(&runs, |_, _, cx| cx.notify()));
        let hosts = HostList::shared(cx);
        subscriptions.push(cx.observe(&hosts, |_, _, cx| cx.notify()));
        let gate = cx.new(|cx| ServicesGate::new(window, cx));
        subscriptions.push(cx.observe(&gate, |_, _, cx| cx.notify()));
        subscriptions.push(cx.observe_in(&mode, window, |this, mode, window, cx| {
            let ade = mode.read(cx).active() == "ade";
            this.hold_new_chord(ade, window, cx);
        }));
        let mut view = Self {
            new_chord: None,
            review_chord: None,
            side_chord: None,
            expanded_run: None,
            tab: Tab::Plan,
            focus_marks: RefCell::new(HashMap::new()),
            head_anchors: RefCell::new(HashMap::new()),
            repos_page: None,
            agents_page: None,
            workflows_page: None,
            workspace: stores.workspace.clone(),
            tabs: stores.tabs.clone(),
            gate,
            hosts_editor: None,
            hosts_save: AsyncAction::default(),
            hosts_layer: LayerSlot::default(),
            capture: Capture::default(),
            shelf_drag: ShelfDrag::default(),
            add: None,
            add_draft: None,
            finder: None,
            adding: AsyncAction::default(),
            card_add: None,
            card_repo: AsyncAction::default(),
            queries,
            hooks,
            selected: None,
            panel: Panel::default(),
            layout: stores.layout.clone(),
            unfolded: HashSet::new(),
            show_all: false,
            show_history: false,
            scroll: ScrollHandle::new(),
            drag: PlanDrag::default(),
            jump: jump::Jump::default(),
            ops: Ops::default(),
            reading_risk: HashMap::new(),
            tick: None,
            renaming: None,
            archived_children: None,
            estimating: None,
            estimate_chip_at: Bounds::default(),
            estimate: AsyncAction::default(),
            sandbox_popover_at: None,
            add_anchor: std::rc::Rc::default(),
            sandbox_ack: AsyncAction::default(),
            reviewing: HashMap::new(),
            sends: HashMap::new(),
            pending_estimate: None,
            menu_at: Point::default(),
            refresh: AsyncAction::default(),
            asking: None,
            asked: 0,
            asking_layer: LayerSlot::default(),
            layers,
            turns: Vec::new(),
            window: window.window_handle(),
            window_key,
            view: cx.entity().downgrade(),
            _subscriptions: subscriptions,
        };
        view.take_asked(cx);
        view.take_repos_ask(window, cx);
        view.hold_new_chord(mode.read(cx).active() == "ade", window, cx);
        view.mirror_ops(window.window_handle().window_id(), cx);
        view
    }

    /// Opens the task asked of this window's board, if one was.
    fn repos_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<ReposPage> {
        let workspace = self.workspace.clone();
        self.repos_page
            .get_or_insert_with(|| cx.new(|cx| ReposPage::new(workspace, window, cx)))
            .clone()
    }

    /// Leaving a page with unsaved text asks first.
    fn switch_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        // Deferred: without unsaved edits this runs inside the plan's update.
        let go = move |cx: &mut App| {
            cx.defer(move |cx| {
                view.update(cx, |view, cx| {
                    view.tab = tab;
                    cx.notify();
                })
                .ok();
            });
        };
        if let Some(page) = self.workflows_page.clone()
            && self.tab == Tab::Workflows
            && tab != Tab::Workflows
        {
            page.update(cx, |page, cx| {
                page.leave(move |_, cx| go(cx), window_id, cx)
            });
            return;
        }
        match (self.repos_page.clone(), self.agents_page.clone()) {
            (Some(page), _) if self.tab == Tab::Repos && tab != Tab::Repos => {
                page.update(cx, |page, cx| {
                    page.leave(move |_, cx| go(cx), window_id, cx)
                });
            }
            (_, Some(page)) if self.tab == Tab::Agents && tab != Tab::Agents => {
                page.update(cx, |page, cx| {
                    page.leave(move |_, cx| go(cx), window_id, cx)
                });
            }
            _ => {
                self.tab = tab;
                cx.notify();
            }
        }
    }

    /// Only once the list was read: an empty one before it is not "no repositories".
    fn no_repos(&self, cx: &App) -> bool {
        Shared::<CodeRepos>::try_get(cx)
            .and_then(|repos| repos.read(cx).listed())
            .is_some_and(|ids| ids.is_empty())
    }

    fn front_door(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let import = action_button("ade-import")
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .icon("repo")
            .label(t(cx, space::ADE_VIEW_IMPORT_LABEL, &[]))
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| this.switch_tab(Tab::Repos, window, cx))
                    .ok();
            });
        let state = empty_state(t(cx, space::ADE_VIEW_EMPTY_TITLE, &[]))
            .description(t(cx, space::ADE_VIEW_EMPTY_HINT, &[]))
            .icon("robot")
            .fill(true)
            .child(import);
        let start =
            mark("ade-module-start", div().size_full().child(state)).data("slot", "module-start");
        mark("ade-view", div().size_full().child(start))
    }

    fn take_repos_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = ReposAsk::take(&self.window_key, cx) else {
            return;
        };
        self.tab = Tab::Repos;
        let page = self.repos_page(window, cx);
        page.update(cx, |page, cx| page.show(repo, cx));
        cx.notify();
    }

    fn take_asked(&mut self, cx: &mut Context<Self>) {
        let asked = cx
            .try_global::<BoardTasks>()
            .is_some_and(|tasks| tasks.asked.contains_key(&self.window_key));
        if !asked {
            return;
        }
        let ask = cx.global_mut::<BoardTasks>().asked.remove(&self.window_key);
        if let Some((task, session)) = ask {
            self.tab = Tab::Plan;
            if let Some(session) = session {
                self.panel.reveal_session(&task, &session, cx);
            }
            self.selected = Some(task);
            cx.notify();
        }
    }

    fn tell_selected(&self, cx: &mut Context<Self>) {
        let shown = cx
            .try_global::<BoardTasks>()
            .and_then(|tasks| tasks.shown.get(&self.window_key));
        if shown == self.selected.as_ref() {
            return;
        }
        let (key, selected) = (self.window_key.clone(), self.selected.clone());
        cx.defer(move |cx| {
            let shown = &mut cx.default_global::<BoardTasks>().shown;
            match selected {
                Some(task) => shown.insert(key, task),
                None => shown.remove(&key),
            };
        });
    }

    /// Puts the open dialogs on the window's layer stack, each above the one below.
    fn stack_dialogs(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layers) = self.layers.clone() else {
            return;
        };
        cx.defer_in(window, move |this, window, cx| {
            let asking = this.asking.is_some();
            this.asking_layer.sync(asking, &layers, window, cx);
            let hosts = this.hosts_editor_open();
            this.hosts_layer.sync(hosts, &layers, window, cx);
        });
    }

    pub(crate) fn is_top(&self, slot: &LayerSlot, cx: &App) -> bool {
        self.layers
            .as_ref()
            .is_none_or(|layers| slot.is_top(layers, cx))
    }

    /// The listed sessions, a terminal agent's activity taken from its hooks.
    pub(crate) fn sessions(&self, cx: &App) -> Vec<Session> {
        let Some(data) = self
            .queries
            .as_ref()
            .and_then(|q| q.sessions.state(cx).data)
        else {
            return Vec::new();
        };
        let queue = self
            .queries
            .as_ref()
            .and_then(|q| q.approvals.state(cx).data);
        let queue = queue.map_or(&[][..], Vec::as_slice);
        live_sessions(&data.sessions, self.hooks.read(cx), queue)
    }

    pub(crate) fn repo_name(&self, code_repo_id: &str, cx: &App) -> String {
        let repos = self.queries.as_ref().and_then(|q| q.repos.state(cx).data);
        repos.map_or_else(
            || code_repo_id.to_string(),
            |found| model::repo_label(&found.repos, code_repo_id),
        )
    }

    /// The coding agent's name, as the app words it.
    pub(crate) fn agent_label(&self, cx: &App) -> String {
        self.queries
            .as_ref()
            .and_then(|q| q.agent.state(cx).data)
            .map_or_else(
                || t(cx, common::ORIGIN_AGENT_LABEL, &[]),
                |info| info.label.clone(),
            )
    }

    pub(crate) fn product_label(&self, cx: &App) -> String {
        self.queries
            .as_ref()
            .and_then(|q| q.agent.state(cx).data)
            .map_or_else(|| self.agent_label(cx), |info| info.product_label.clone())
    }

    /// The provider id of the configured coding agent; "" before it is read.
    pub(crate) fn agent_provider(&self, cx: &App) -> String {
        let info = self.queries.as_ref().and_then(|q| q.agent.state(cx).data);
        info.map_or_else(String::new, |info| info.id.clone())
    }

    /// The installed coding agents, as id and product name.
    pub(crate) fn providers(&self, cx: &App) -> Vec<(String, String)> {
        let found = self.queries.as_ref().and_then(|q| q.agents.state(cx).data);
        found.map_or_else(Vec::new, |agents| {
            agents
                .iter()
                .filter(|agent| agent.available)
                .map(|agent| (agent.id.clone(), agent.product_label.clone()))
                .collect()
        })
    }

    /// The `{agent}` and `{product}` of a message.
    fn agent_args(&self, cx: &App) -> [(&'static str, Arg); 2] {
        [
            ("agent", Arg::Text(self.agent_label(cx))),
            ("product", Arg::Text(self.product_label(cx))),
        ]
    }

    pub(crate) fn repos(&self, cx: &Context<Self>) -> Repos {
        Repos(self.queries.as_ref().and_then(|q| q.repos.shared(cx)))
    }

    /// The repos a task already waits on a branch for.
    fn draft_repos(&self, task_id: &str, cx: &Context<Self>) -> Vec<String> {
        self.board(cx).map_or_else(Vec::new, |board| {
            board
                .branches
                .iter()
                .filter(|branch| branch.task_id == task_id && branch.name.is_empty())
                .map(|branch| branch.code_repo_id.clone())
                .collect()
        })
    }

    /// `None` until the board has loaded.
    pub(crate) fn model(&self, cx: &Context<Self>) -> Option<PlanModel> {
        let queries = self.queries.as_ref()?;
        let board = queries.board.state(cx).data?;
        let no_requests = std::collections::BTreeMap::new();
        let change_requests: HashMap<_, _> = queries
            .change_requests
            .state(cx)
            .data
            .map_or(&no_requests, |r| &r.branches)
            .iter()
            .map(|(id, request)| (id.clone(), request.clone()))
            .collect();
        let approval_tasks: HashSet<String> = queries
            .approvals
            .state(cx)
            .data
            .into_iter()
            .flatten()
            .map(|item| item.origin.task_id.clone())
            .filter(|task| !task.is_empty())
            .collect();
        let requests = queries.change_requests.state(cx).data;
        let sessions = self.sessions(cx);
        let names = self.agent_args(cx);
        let inputs = Inputs {
            names: &names,
            reviewing: &self.reviewing,
            board,
            sessions: &sessions,
            history: queries
                .history
                .state(cx)
                .data
                .map_or(&[], |r| r.history.as_slice()),
            change_requests: &change_requests,
            requests,
            approval_tasks: &approval_tasks,
            repos: queries
                .repos
                .state(cx)
                .data
                .map_or(&[], |r| r.repos.as_slice()),
            show_all: self.show_all,
            show_history: self.show_history,
            history_reach: self.jump.reach,
        };
        Some(PlanModel::build(&inputs, cx))
    }

    pub(crate) fn board(&self, cx: &Context<Self>) -> Option<Arc<Board>> {
        self.queries.as_ref()?.board.shared(cx)
    }

    /// The task a branch belongs to, empty while the board holds no such branch.
    pub(crate) fn task_of(&self, branch_id: &str, cx: &Context<Self>) -> String {
        self.board(cx)
            .and_then(|board| {
                board
                    .branches
                    .iter()
                    .find(|b| b.id == branch_id)
                    .map(|b| b.task_id.clone())
            })
            .unwrap_or_default()
    }

    /// The task, name and repo label of a branch row.
    pub(crate) fn branch_facts(
        &self,
        branch_id: &str,
        cx: &Context<Self>,
    ) -> Option<(String, String, String)> {
        let model = self.model(cx)?;
        let (card, row) = model.row(branch_id)?;
        Some((card.task_id.clone(), row.name.clone(), row.repo.clone()))
    }

    fn toggle_fold(&mut self, task_id: &str, cx: &mut Context<Self>) {
        if !self.unfolded.remove(task_id) {
            self.unfolded.insert(task_id.to_string());
        }
        cx.notify();
    }

    fn toolbar(&self, model: &PlanModel, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let history_label = if self.show_history {
            t(cx, space::ADE_PLAN_HISTORY_HIDE_LABEL, &[])
        } else {
            t(cx, common::MODULE_HISTORY_LABEL, &[])
        };
        let tasks = t(
            cx,
            space::ADE_PLAN_VIEW_ARCHIVED_TASKS_LABEL,
            &[("count", count(model.history_count))],
        );
        let days = usize::try_from(model.history_days).unwrap_or_default();
        let history_tip = t(
            cx,
            if days % 7 == 0 {
                space::ADE_PLAN_VIEW_HISTORY_WEEKS_TOOLTIP
            } else {
                space::ADE_PLAN_VIEW_HISTORY_DAYS_TOOLTIP
            },
            &[
                ("tasks", Arg::Text(tasks)),
                ("count", count(if days % 7 == 0 { days / 7 } else { days })),
            ],
        );
        let counted = (!self.show_history && model.history_count > 0)
            .then(|| subtle(model.history_count.to_string()));
        let load = {
            action_button("ade-load-history")
                .label(history_label)
                .icon("history")
                .size(ButtonSize::KiraRow)
                .small_text()
                .pressed(self.show_history)
                .when_some(counted, |el, counted| el.content(counted))
                .tooltip(tooltip_card(history_tip))
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| {
                        if this.show_history {
                            this.hide_history(cx);
                        } else {
                            this.open_history(cx);
                        }
                    });
                })
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_by(Space::S4)
            .h(Height::Row.px())
            .pad_x(Space::S5)
            .child(load)
            .children(self.finder_control(cx))
            .child(div().ml_auto().child(self.refresh_button(model, cx)))
    }

    /// "Load all" and "Collapse" below the bands.
    fn footer(&self, model: &PlanModel, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let show_all = move |show: bool| {
            let view = view.clone();
            move |_: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |this, cx| {
                    this.show_all = show;
                    cx.notify();
                });
            }
        };
        let more = (model.hidden_count > 0).then(|| {
            let label = t(
                cx,
                space::ADE_PLAN_VIEW_LOAD_ALL_LABEL,
                &[("count", count(model.hidden_count))],
            );
            action_button("ade-load-all")
                .label(label)
                .icon("arrow-down")
                .on_press(show_all(true))
        });
        let collapse = model.can_collapse.then(|| {
            let label = t(
                cx,
                space::ADE_PLAN_VIEW_COLLAPSE_LABEL,
                &[("count", count(kira_ade_state::board::timeline::ITEM_LIMIT))],
            );
            action_button("ade-collapse")
                .label(label)
                .icon("fold")
                .on_press(show_all(false))
        });
        column(Space::S4)
            .pad_y(Space::S4)
            .children(more)
            .children(collapse)
    }

    fn refresh_button(
        &self,
        model: &PlanModel,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();
        let tip = if model.updating.is_empty() {
            t(cx, common::REFRESH_ALL_LABEL, &[])
        } else {
            let repos = model.updating.join(", ");
            t(
                cx,
                space::ADE_PLAN_REFRESH_ALL_UPDATING_TOOLTIP,
                &[("repos", Arg::Text(repos))],
            )
        };
        let mut button = action_button("ade-refresh-all")
            .label(t(cx, common::REFRESH_ALL_LABEL, &[]))
            .icon("refresh")
            .size(ButtonSize::KiraIcon)
            .pending(self.refresh.pending())
            .tooltip(tooltip_card(tip))
            .on_press(move |window, cx| {
                let window = window.window_handle().window_id();
                view.update(cx, |this, cx| this.refresh_all(window, cx));
            });
        if !model.updating.is_empty() {
            button = button.data("updating", "true");
        }
        button
    }

    /// Fetches every repo the board holds; a failure is a toast per repo.
    fn refresh_all(&mut self, window: WindowId, cx: &mut Context<Self>) {
        let Some(board) = self.queries.as_ref().and_then(|q| q.board.state(cx).data) else {
            return;
        };
        let ids: Vec<String> = board.repos.iter().map(|r| r.code_repo_id.clone()).collect();
        let args = RefreshArgs {
            code_repo_ids: ids.clone(),
        };
        self.refresh.run(
            cx,
            |this: &mut Self| &mut this.refresh,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_REFRESH, (args,), cx);
                async move { Ok(call.await) }
            },
            move |result, this, cx| {
                let failures: Vec<(String, String)> = match result {
                    Ok(done) => done
                        .repos
                        .into_iter()
                        .filter_map(|repo| {
                            let error = repo.error?;
                            Some((repo.code_repo_id, remote_error_text(&error, cx)))
                        })
                        .collect(),
                    Err(error) => {
                        let message = error_text(&error);
                        ids.into_iter().map(|id| (id, message.clone())).collect()
                    }
                };
                this.fail(window, failures, cx);
            },
        );
        cx.notify();
    }

    fn fail(&self, window: WindowId, failures: Vec<(String, String)>, cx: &mut Context<Self>) {
        let repos = self.repos(cx);
        for (code_repo_id, message) in failures {
            let title = t(
                cx,
                common::DASH_PAIR_LABEL,
                &[
                    ("first", Arg::Text(model::repo_label(&repos, &code_repo_id))),
                    ("second", Arg::Text(message)),
                ],
            );
            toast_error(window, title, cx);
        }
    }

    fn history_row(&self, item: &HistoryLine, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = item.task_id.clone();
        let glyph = if item.merged { "check" } else { "archive" };
        let focus = self.stop(format!("history:{task_id}"), cx);
        let select = Self::press_of(cx, move |this, cx| this.select_task(&task_id, cx));
        list_row("ade-history-row", item.title.clone())
            .focus_key(format!("ade-history-{}", item.task_id))
            .focus_handle(&focus)
            .data("task-id", item.task_id.clone())
            .leading(
                div().mx(Space::S3.px()).child(
                    icon(glyph)
                        .sized(IconSize::Sm)
                        .ink(colours::FG_SUBTLE.hsla()),
                ),
            )
            .body(mark(
                "ade-history-title",
                inked(colours::FG, item.title.clone()).truncate(),
            ))
            .meta(
                // The web keeps a control's width free after the words.
                row(Space::S3)
                    .child(clipped(item.meta.clone()).max_wide(Width::W28))
                    .child(div().w(Height::Control.px()).flex_none()),
            )
            .on_press(move |window, cx| select(window, cx))
    }

    fn band(
        &self,
        band: &BandModel,
        slot: Option<&DropTarget>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let head = self.band_head(band, cx);
        let spans: Vec<_> = band
            .spans
            .iter()
            .map(|span| {
                let selected = self.selected.as_ref() == Some(&span.task_id);
                let task_id = span.task_id.clone();
                let note = t(
                    cx,
                    if span.merges {
                        space::ADE_PLAN_VIEW_SPAN_NOTE_MERGES_LABEL
                    } else {
                        space::ADE_PLAN_VIEW_SPAN_NOTE_LABEL
                    },
                    &[
                        ("day", Arg::Count(span.day as i64)),
                        ("count", Arg::Count(span.days as i64)),
                    ],
                );
                let focus = self.stop(format!("span:{}:{}", band.key, span.task_id), cx);
                let select = Self::press_of(cx, move |this, cx| this.select_task(&task_id, cx));
                let row = list_row("ade-span-row", span.title.clone())
                    .focus_key(format!("ade-span-row-{}", span.task_id))
                    .focus_handle(&focus)
                    .button()
                    .look(RowLook {
                        ground: selected.then(|| colours::SELECT.hsla()),
                        radius: Some(Radius::Sm),
                        edge: Some(if selected {
                            colours::FG.hsla()
                        } else {
                            span.hue.bands().0.hsla()
                        }),
                        ..RowLook::default()
                    })
                    .height_px(row_height(cx))
                    .on_press(move |window, cx| select(window, cx))
                    .leading(
                        div().flex_none().mx(px(HISTORY_DOT_X)).child(
                            icon("indent")
                                .sized(IconSize::Sm)
                                .ink(colours::FG_SUBTLE.hsla()),
                        ),
                    )
                    .body(mark(
                        "ade-span-title",
                        inked_medium(colours::FG, span.title.clone()).truncate(),
                    ))
                    .meta(sized(TextSize::Sm, note).flex_none().wide(Width::W28))
                    .meta(div().flex_none().w(Height::Control.px()))
                    .data("task-id", span.task_id.clone())
                    .data("hue", span.hue.name());
                if selected {
                    row.data("selected", "true")
                } else {
                    row
                }
            })
            .collect();
        let history: Vec<_> = band
            .history
            .iter()
            .map(|item| self.history_row(item, cx))
            .collect();
        let warnings = self.band_warnings(band, cx);
        let history = history.into_iter().map(IntoElement::into_any_element);
        let above = history.chain(warnings).collect();
        let below = spans
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect();
        let drop = self.band_drop(band, slot, [above, below], cx);
        let body = column(Space::S0)
            .relative()
            .when(band.key != LATER, |el| el.child(day::day_bar(band.today)))
            .child(head)
            .child(drop);
        let open = self.day_menu_opener(band, cx);
        let body = pointer_menu(body, move |at, window, cx| open(at, window, cx));
        let key = if band.key == LATER {
            LATER.to_string()
        } else {
            band.key.to_string()
        };
        let mut band_mark = mark("ade-day-band", body).data("ade-day", key);
        if band.today {
            band_mark = band_mark.data("today", "true");
        }
        if band.weekend {
            band_mark = band_mark.data("weekend", "true");
        }
        band_mark
    }
}

impl Render for PlanView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.stack_dialogs(window, cx);
        self.tell_selected(cx);
        self.ensure_rename_field(window, cx);
        self.ensure_capture(window, cx);
        self.ensure_date_field(window, cx);
        self.auto_scroll(window, cx);
        if let Some(task_id) = self.pending_estimate.take() {
            self.open_estimate(task_id, None, window, cx);
        }
        let model = self.model(cx);
        // The preparing tag counts up while a setup runs.
        let preparing = self
            .queries
            .as_ref()
            .and_then(|q| q.board.state(cx).data)
            .is_some_and(|board| {
                board
                    .branches
                    .iter()
                    .any(|b| b.setup.as_ref().is_some_and(|s| s.state == "running"))
            });
        each_second(&mut self.tick, preparing, cx);
        let error = self
            .queries
            .as_ref()
            .and_then(|q| q.board.state(cx).error.cloned());
        if self.tab == Tab::Later
            && let Some(model) = &model
        {
            self.select_shelved(model);
        }
        if self.tab == Tab::Plan
            && let Some(model) = &model
        {
            self.select_planned(model, cx);
        }
        if let Some(model) = &model {
            self.ensure_panel(model, window, cx);
        }
        // The shell bar sits above the plan, outside its mark.
        let shell_bar = self.shell_bar(cx).into_any_element();
        let frame = |body: AnyElement| {
            let shell = mark(
                "ade-shell",
                pane_root(Ground::Chrome).child(shell_bar).child(body),
            );
            mark("ade-view", div().size_full().child(shell))
        };
        let content = pane_root(Ground::Chrome).flex_1().min_h_0();
        if !matches!(self.tab, Tab::Repos | Tab::Agents | Tab::Workflows) && self.no_repos(cx) {
            return self.front_door(cx).into_any_element();
        }
        if self.tab == Tab::Repos {
            let page = self.repos_page(window, cx);
            return frame(content.child(page).into_any_element()).into_any_element();
        }
        if self.tab == Tab::Workflows {
            let page = self
                .workflows_page
                .get_or_insert_with(|| cx.new(|cx| WorkflowsPage::new(window, cx)))
                .clone();
            return frame(content.child(page).into_any_element()).into_any_element();
        }
        if self.tab == Tab::Agents {
            let page = self
                .agents_page
                .get_or_insert_with(|| cx.new(|_| AgentsPage::new()))
                .clone();
            return frame(content.child(page).into_any_element()).into_any_element();
        }
        let content = match (&model, error) {
            (Some(model), _) if self.tab == Tab::Later => {
                content.child(self.later_page(model, window, cx))
            }
            (Some(model), _) => {
                let slot = self.drop_slot(model, cx);
                let bands = self.bands(model, slot.as_ref(), cx);
                content
                    .child(self.toolbar(model, cx))
                    .children(self.history_bar(cx))
                    .child(
                        kira_ui::column(Space::S0)
                            .id("ade-plan-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            // Room for the day bar, which hangs 10px left of its band.
                            .pad_x(Space::S5)
                            .pt(Space::S2.px())
                            .children(self.plan_error(cx))
                            .child(bands)
                            .child(self.footer(model, cx))
                            .thumbs_of(&self.scroll),
                    )
            }
            (None, Some(error)) => {
                let retry = |_: &mut Window, cx: &mut gpui::App| {
                    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_BOARD), cx);
                };
                let failed = query_failed(&error, retry);
                content.child(query_state(QueryVariant::Pane, failed, cx).element())
            }
            (None, None) => content.child(
                query_state(QueryVariant::Pane, QueryState::Loading, cx)
                    .loading_label(t(cx, space::ADE_PLAN_VIEW_LOADING_LOADING, &[]))
                    .element(),
            ),
        };
        let content = content
            .children(self.agent_dialog(window, cx))
            .children(self.hosts_dialog(cx))
            .children(agent_start::services_dialog(&self.gate, self, cx))
            .children(self.estimate_popover(cx))
            .children(self.sandbox_popover(cx))
            .children(self.sessions_menu_popover(cx))
            .children(self.add_popover(window, cx))
            .children(self.card_add_menu(cx))
            .children(self.branch_form_popover(cx));
        if self.tab == Tab::Later {
            let page = self.with_panel(content, model.as_ref(), window, cx);
            return frame(page).into_any_element();
        }
        let content = content
            .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(event, cx)))
            .on_drop(cx.listener(|this, dragged, _, cx| this.drop_task(dragged, cx)));
        let mut plan = mark("ade-plan", content).scroll(&self.scroll);
        if self.drag.active(cx) {
            plan = plan.data("dragging", "true");
        }
        let page = kira_ui::column(Space::S0).child(plan);
        let page = self.with_panel(page, model.as_ref(), window, cx);
        frame(page).into_any_element()
    }
}

/// The remote's own words when it sent any.
fn remote_error_text(error: &RemoteOpError, cx: &gpui::App) -> String {
    let Some(remote) = error.remote_message.as_ref().filter(|m| !m.is_empty()) else {
        return error.message.clone();
    };
    t(
        cx,
        common::DASH_PAIR_LABEL,
        &[
            ("first", Arg::Text(error.message.clone())),
            ("second", Arg::Text(remote.clone())),
        ],
    )
}
