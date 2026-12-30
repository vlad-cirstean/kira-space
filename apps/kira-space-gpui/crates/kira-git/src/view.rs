//! The graph of one repository: its head, toolbar, banners and commit list.

use gpui_component::v_flex;
use kira_core::text::short_sha;
use kira_query::error::error_text;
use kira_ui::overlay::surface::side_sheet;
use kira_ui::scale::Space;
use kira_ui::scale::{
    GRAPH_DETAIL_MAX_W, GRAPH_DETAIL_MIN_W, GRAPH_OVERLAY_DETAIL_W, GRAPH_OVERLAY_W, GRAPH_WIDE_W,
};
use kira_ui::style::KiraStyle as _;
use kira_ui::style::TextSize;
use kira_ui::{Ground, pane_root};
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Axis, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point, Render,
    ScrollStrategy, Size, Styled as _, Subscription, WeakEntity, Window, WindowId, div, point, px,
};
use gpui_component::VirtualListScrollHandle;
use kira_core::announce::announce;
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::layout::LayoutStore;
use kira_core::repos::CodeRepos;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId};
use kira_core::stores::Shared;
use kira_core::tabs::kinds::REPO_GRAPH;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::view::dialog_host::DialogView;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_core::view::overlays::{self, OverlayRegistry};
use kira_core::view::query_state::query_state;
use kira_core::view::window_boot::WindowStores;
use kira_core::workspace::WorkspaceStore;
use kira_git_state::graph::{RowKind, TipRef};
use kira_git_state::graph_view::{Loading, RevealStart, Revealed};
use kira_git_state::notice::{self, FailureNotice};
use kira_git_state::ops::CheckoutMode;
use kira_git_state::search::SearchQuery;
use kira_git_state::selection::Selection;
use kira_git_state::session::{GitSession, GitSessions, Opening};
use kira_git_state::store::DecorationRef;
use kira_git_state::view_state::ViewState;
use kira_i18n::collate::natural_cmp;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, git};
use kira_i18n::{Arg, Translator};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, QueryState, QueryVariant, action_button, close_button,
    error_alert_around, is_menu_key,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::overlay::window_escape;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::sr_only;
use kira_wire::bridge::{self, GitAppInitArgs};
use kira_wire::gitclient::GitStatus;
use kira_wire::model::TabRecord;
use serde_json::json;

use crate::badges::open_change_request;
use crate::columns;
use crate::detail_pane::CommitPane;
use crate::force_push::ForcePushDialog;
use crate::list::{Fit, date_floor, fit_columns, graph_width, row_metrics};
use crate::local_pane::LocalPane;
use crate::name_dialog::NameDialog;
use crate::pane::PaneFiles;
use crate::pane::{PaneEvent, copy_item};
use crate::ref_menu::{Ask, Asks, RefMenu, Target, WorktreeSeed};
use crate::refs_popover::local_name;
use crate::refs_popover::{Close, PickerAsk, RefsPopover};
use crate::repo_settings::{Closed, RepoSettingsDialog};
use crate::search_box::{SearchBox, SearchEvent};
use crate::stash_dialog::StashDialog;
use crate::worktree_dialog::WorktreeDialog;

/// A row by identity: a refresh or a collapse moves display rows. The keys move from one, and a
/// press lands on the one that was painted.
#[derive(Clone)]
pub(crate) enum Cursor {
    Commit(String),
    Group(String),
}

/// Which banner was dismissed: its source and that source's failure count.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Walk(u64),
    Reveal(u64),
    Ops(u64),
}

/// The plan the row heights were built for, and the heights.
type Sizes = ((u64, u64, u32, u32, u32), Rc<Vec<Size<Pixels>>>);

pub(crate) struct RepoGraphView {
    tab_id: String,
    code_repo_id: String,
    tabs: Entity<TabsStore>,
    workspace: Entity<WorkspaceStore>,
    layout: Entity<LayoutStore>,
    repos: Entity<CodeRepos>,
    pub(crate) session: Entity<GitSession>,
    pub(crate) selection: Selection,
    pub(crate) view: ViewState,
    /// The graph column follows the lane count until a drag or a kept width says otherwise.
    pub(crate) graph_auto: bool,
    pub(crate) fit: Fit,
    /// The narrowest the date column draws, measured in the row's font.
    pub(crate) date_floor: f32,
    pub(crate) width: f32,
    /// The whole view's width, while it is too narrow for the pane beside the graph.
    overlaid: Option<f32>,
    /// The whole view is at least `GRAPH_WIDE_W` across.
    wide: bool,
    column_focus: [FocusHandle; 3],
    pub(crate) translator: Translator,
    pub(crate) sizes: Sizes,
    pub(crate) scroll: VirtualListScrollHandle,
    focus: FocusHandle,
    /// A collapsed placeholder holds it without being selected. The row is where it last was.
    cursor: Option<(u32, Cursor)>,
    /// The row under the left button's press, held until its click.
    pub(crate) pressed: Option<Cursor>,
    /// A kept selection or scroll position still waiting for its row to load.
    pending_sha: Option<String>,
    pending_scroll: Option<u32>,
    /// A pending selection that was on screen before: restoring it does not scroll.
    pending_quiet: bool,
    /// The commit of the top row drawn.
    top_sha: Option<String>,
    /// Held at the top while an automatic refresh swaps the rows.
    anchor: Option<(String, Pixels)>,
    /// A commit to centre once its collapsed group is laid out open.
    centre_wanted: Option<u32>,
    loading_from: Option<(Loading, u32)>,
    live: String,
    /// The transport answered its first call.
    connected: bool,
    /// The git binary's state when it cannot be used.
    unusable: Option<GitStatus>,
    /// Announcements already said, so an unchanged one is not said again.
    heard: (String, Option<&'static str>),
    menu_open: bool,
    window_id: Option<WindowId>,
    dismissed: Option<Source>,
    reveal_failure: Option<FailureNotice>,
    reveal_failures: u64,
    /// The app's first answer failed.
    boot_failure: Option<String>,
    /// The No repository panel asked for this open, so a failure stays on it.
    pub(crate) picked_folder: bool,
    /// The No repository panel's own read of the workspace's folders.
    pub(crate) folders: AsyncAction,
    /// That read ran since a repository last showed.
    folders_read: bool,
    reveal: Option<gpui::Task<()>>,
    pub(crate) search_box: Entity<SearchBox>,
    find_key: Option<Registration>,
    refresh_key: Option<Registration>,
    pub(crate) refs_popover: Entity<RefsPopover>,
    pub(crate) refs_open: bool,
    pane: Entity<CommitPane>,
    local_pane: Entity<LocalPane>,
    /// The sha the detail region was last routed for.
    routed: Option<String>,
    /// The stash the detail region was last opened for.
    opened_stash: Option<String>,
    settings_dialog: Option<(Entity<RepoSettingsDialog>, Subscription)>,
    stash_dialog: Option<(Entity<StashDialog>, Subscription)>,
    worktree_dialog: Option<(Entity<WorktreeDialog>, Subscription)>,
    name_dialog: Option<(Entity<NameDialog>, Subscription)>,
    ref_menu: RefMenu,
    layers: HostLayers,
    slot: LayerSlot,
    /// Lives while the force-push question is open: it holds the typed branch name.
    pub(crate) force_dialog: Option<Entity<ForcePushDialog>>,
    /// Whether the window is active with this graph shown.
    app_focused: bool,
    focus_sync: Debounce<Self>,
    _subscriptions: Vec<Subscription>,
}

/// A button's handler over this view.
pub(crate) fn press(
    cx: &Context<RepoGraphView>,
    f: impl Fn(&mut RepoGraphView, &mut Window, &mut Context<RepoGraphView>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let handler = cx.listener(move |this, (): &(), window, cx| f(this, window, cx));
    move |window, cx| handler(&(), window, cx)
}

/// [`press`] for a button whose menu hangs under the point it is handed.
pub(crate) fn press_under(
    cx: &Context<RepoGraphView>,
    f: impl Fn(&mut RepoGraphView, Point<Pixels>, &mut Window, &mut Context<RepoGraphView>) + 'static,
) -> impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static {
    let handler = cx.listener(move |this, at: &Point<Pixels>, window, cx| f(this, *at, window, cx));
    move |bounds, window, cx| handler(&bounds.bottom_left(), window, cx)
}

/// What the button that reads more of a walk says.
pub(crate) fn load_more_label(busy: bool, remaining: i64, page: i64, cx: &App) -> String {
    let locale = Clock::locale(cx);
    let count = |n: i64| format::count(locale, n);
    let left = count(remaining);
    if busy {
        t(
            cx,
            git::LOAD_MORE_BUSY_LABEL,
            &[("remaining", Arg::from(left.as_str()))],
        )
    } else if remaining < page {
        t(
            cx,
            git::LOAD_MORE_LAST_LABEL,
            &[("count", Arg::Count(remaining))],
        )
    } else {
        let step = count(page);
        t(
            cx,
            git::LOAD_MORE_PAGE_LABEL,
            &[
                ("pageSize", Arg::from(step.as_str())),
                ("remaining", Arg::from(left.as_str())),
            ],
        )
    }
}

/// A blur and a focus this close together send one sync request.
const FOCUS_SYNC: Duration = Duration::from_millis(1000);

/// The graph tab is the active one of its repository, and that repository is the one on screen.
fn graph_shown(
    workspace: &Entity<WorkspaceStore>,
    tabs: &Entity<TabsStore>,
    code_repo_id: &str,
    tab_id: &str,
    cx: &App,
) -> bool {
    workspace.read(cx).visible_workspace(cx) == code_repo_id
        && tabs.read(cx).active_id(code_repo_id) == Some(tab_id)
}

impl RepoGraphView {
    fn shown(&self, cx: &App) -> bool {
        graph_shown(
            &self.workspace,
            &self.tabs,
            &self.code_repo_id,
            &self.tab_id,
            cx,
        )
    }

    /// A hidden graph holds its refreshes until it shows again.
    fn visibility_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let graph = self.session.read(cx).graph.clone();
        graph.update(cx, |graph, cx| graph.set_suspended(!shown, cx));
        self.focus_changed(window, cx);
    }

    /// A regained focus reads change requests at once; a lost one slows the backend's polling.
    fn focus_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = window.is_window_active() && window.is_visible() && self.shown(cx);
        if focused == self.app_focused {
            return;
        }
        self.app_focused = focused;
        self.focus_sync.call(cx, |this: &mut Self, cx| {
            let focused = this.app_focused;
            let requests = this.session.read(cx).change_requests.clone();
            requests.update(cx, |requests, cx| requests.sync_focus(focused, cx));
        });
    }

    /// `None` until the workspace's repository is listed.
    pub(crate) fn new(
        tab: &TabRecord,
        window_key: &str,
        stores: &WindowStores,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Entity<Self>> {
        let (tabs, layout) = (stores.tabs.clone(), stores.layout.clone());
        let (workspace, mode_store) = (stores.workspace.clone(), stores.mode.clone());
        let code_repo_id = tab.workspace_id.clone()?;
        let repos = Shared::<CodeRepos>::get(cx);
        let root = repos.read(cx).record(&code_repo_id)?.root.clone();
        let session = GitSessions::of(window_key, &code_repo_id, &root, cx);
        let kept = tab.state.get("viewState").and_then(ViewState::parse);
        let graph_auto = kept.is_none();
        let view = kept.unwrap_or_default();
        let tab_id = tab.id.clone();
        Some(cx.new(|cx| {
            let pending_sha = view.selected_sha.clone();
            let pending_scroll = (view.scroll_row > 0).then_some(view.scroll_row);
            let graph = session.read(cx).graph.clone();
            let (refs, stashes, ops) = {
                let session = session.read(cx);
                (
                    session.refs.clone(),
                    session.stashes.clone(),
                    session.ops.clone(),
                )
            };
            let settings = session.read(cx).settings.clone();
            let requests = session.read(cx).change_requests.clone();
            let search = session.read(cx).search.clone();
            let subscriptions = vec![
                cx.observe_in(&session, window, |this: &mut Self, _, window, cx| {
                    this.take_reveal(window, cx);
                    cx.notify();
                }),
                cx.observe(&graph, |this: &mut Self, _, cx| this.graph_changed(cx)),
                cx.observe(&refs, |this: &mut Self, _, cx| this.order_tips(cx)),
                cx.observe(&stashes, |this: &mut Self, _, cx| this.order_tips(cx)),
                cx.observe(&ops, |this: &mut Self, _, cx| this.ops_changed(cx)),
                SettingsStore::observe(cx),
                cx.observe(&settings, |_, _, cx| cx.notify()),
                cx.observe(&requests, |_, _, cx| cx.notify()),
                // Subjects mark what the query matches.
                cx.observe(&search, |_, _, cx| cx.notify()),
                cx.observe(&repos, |_, _, cx| cx.notify()),
                cx.observe_in(&tabs, window, |this: &mut Self, _, window, cx| {
                    this.visibility_changed(window, cx)
                }),
                cx.observe_in(&workspace, window, |this: &mut Self, _, window, cx| {
                    this.visibility_changed(window, cx)
                }),
                cx.observe_in(&mode_store, window, |this: &mut Self, _, window, cx| {
                    this.visibility_changed(window, cx)
                }),
                cx.observe_window_activation(window, Self::focus_changed),
                cx.observe_window_visibility(window, |this, _, window, cx| {
                    this.focus_changed(window, cx)
                }),
            ];
            let search = session.read(cx).search.clone();
            let query = SearchQuery {
                text: search.read(cx).query().text.clone(),
                case_sensitive: view.search_case_sensitive,
                whole_word: view.search_whole_word,
                regex: view.search_regex,
                scope: view.search_scope,
            };
            search.update(cx, |search, cx| search.set_query(query, cx));
            let search_box = cx.new(|cx| SearchBox::new(&session, window, cx));
            let subscriptions = subscriptions
                .into_iter()
                .chain([cx.subscribe_in(&search_box, window, Self::on_search)])
                .collect::<Vec<_>>();
            let asks = cx.new(|_| Asks);
            let ref_menu = RefMenu {
                session: session.clone(),
                asks: asks.clone(),
                code_repo_id: code_repo_id.clone(),
                rename: None,
                leave: None,
            };
            let menu = ref_menu.clone();
            let refs_popover = cx.new(|cx| RefsPopover::new(menu, window, cx));
            let subscriptions = subscriptions
                .into_iter()
                .chain([cx.subscribe_in(
                    &refs_popover,
                    window,
                    |this: &mut Self, _, _: &Close, window, cx| {
                        this.set_refs_open(false, window, cx)
                    },
                )])
                .chain([cx.subscribe_in(&refs_popover, window, Self::on_picker)])
                .chain([cx.subscribe_in(&asks, window, Self::on_ask)])
                .chain([cx.subscribe_in(&asks, window, Self::on_worktree)])
                .collect::<Vec<_>>();
            let ready = session
                .read(cx)
                .window()
                .clone()
                .update(cx, |window, cx| window.when_ready(cx));
            cx.spawn(async move |this: WeakEntity<Self>, cx| {
                if ready.await.is_ok() {
                    this.update(cx, |this, cx| {
                        this.connected = true;
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
            let collapse = view.collapse_branches;
            graph.update(cx, |g, cx| {
                g.reorder(|order| order.set_collapse(collapse), cx)
            });
            let mode = view.file_list_mode;
            let pane = PaneFiles::mount(
                &session,
                &tabs,
                &code_repo_id,
                mode,
                window,
                cx,
                CommitPane::new,
            );
            let local_pane = PaneFiles::mount(
                &session,
                &tabs,
                &code_repo_id,
                mode,
                window,
                cx,
                LocalPane::new,
            );
            let (working, stashes) = {
                let session = session.read(cx);
                (session.working.clone(), session.stashes.clone())
            };
            let subscriptions = subscriptions
                .into_iter()
                .chain([
                    cx.subscribe(&pane, Self::on_pane),
                    cx.subscribe(&local_pane, Self::on_local_pane),
                    cx.observe(&working, |_, _, cx| cx.notify()),
                    cx.observe(&stashes, |this: &mut Self, _, cx| this.on_stash(cx)),
                ])
                .collect::<Vec<_>>();
            let shown = graph_shown(&workspace, &tabs, &code_repo_id, &tab_id, cx);
            graph.update(cx, |graph, cx| graph.set_suspended(!shown, cx));
            let app_focused = window.is_window_active() && window.is_visible() && shown;
            requests.update(cx, |requests, cx| requests.start_focus(app_focused, cx));
            let mut this = Self {
                workspace,
                tab_id,
                code_repo_id,
                tabs,
                layout,
                repos,
                session,
                selection: Selection::default(),
                view,
                graph_auto,
                fit: Fit::default(),
                date_floor: 0.0,
                wide: true,
                width: 0.0,
                overlaid: None,
                column_focus: std::array::from_fn(|_| cx.focus_handle()),
                translator: Translator::new(Clock::locale(cx).clone()),
                sizes: ((0, 0, 0, 0, 0), Rc::default()),
                scroll: VirtualListScrollHandle::new(),
                focus: cx.focus_handle(),
                cursor: None,
                pressed: None,
                pending_sha,
                pending_scroll,
                pending_quiet: false,
                top_sha: None,
                anchor: None,
                centre_wanted: None,
                loading_from: None,
                live: String::new(),
                connected: false,
                unusable: None,
                heard: Default::default(),
                menu_open: false,
                window_id: None,
                dismissed: None,
                reveal_failure: None,
                reveal_failures: 0,
                boot_failure: None,
                picked_folder: false,
                folders: AsyncAction::default(),
                folders_read: false,
                reveal: None,
                search_box,
                find_key: None,
                refresh_key: None,
                settings_dialog: None,
                stash_dialog: None,
                worktree_dialog: None,
                name_dialog: None,
                ref_menu,
                layers: HostLayers::of(window, cx),
                slot: LayerSlot::default(),
                force_dialog: None,
                refs_popover,
                refs_open: false,
                pane,
                local_pane,
                routed: None,
                opened_stash: None,
                app_focused,
                focus_sync: Debounce::new(FOCUS_SYNC),
                _subscriptions: subscriptions,
            };
            this.init(cx);
            this.select_detail(cx);
            this.order_tips(cx);
            this.take_reveal(window, cx);
            this
        }))
    }

    fn init(&mut self, cx: &mut Context<Self>) {
        self.boot_failure = None;
        let init = self.session.read(cx).window().clone().update(cx, |w, cx| {
            w.call(
                bridge::GIT_SERVICE_APP_INIT,
                |window_key| GitAppInitArgs { window_key },
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let init = init.await;
            this.update(cx, |this, cx| {
                match init {
                    Ok(init) if init.git.kind != "ok" => this.unusable = Some(init.git),
                    Ok(_) => return,
                    Err(error) => this.boot_failure = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Branch groups: the head first, then stashes, then branches and remotes newest first, then
    /// tags.
    fn order_tips(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let refs = session.refs.read(cx);
        let listed = refs.listed().clone();
        let mut tips: Vec<TipRef> = Vec::new();
        let tip = |sha: &str, key: String, label: &str| TipRef {
            sha: sha.to_owned(),
            key,
            label: label.to_owned(),
        };
        match refs.head().map(|head| head.kind.as_str()) {
            Some("branch") => {
                if let Some(row) = listed.branches.iter().find(|row| row.is_head) {
                    let key = format!("branch:{}", row.refname);
                    tips.push(tip(&row.object_id, key, &row.short_name));
                }
            }
            Some("detached") => {
                if let Some(head) = refs.head() {
                    let short = short_sha(&head.sha).to_owned();
                    tips.push(tip(&head.sha, format!("detached:{}", head.sha), &short));
                }
            }
            _ => {}
        }
        for entry in session.stashes.read(cx).entries() {
            let label = format!("stash@{{{}}}", entry.index);
            tips.push(tip(&entry.sha, format!("stash:{}", entry.index), &label));
        }
        let mut heads: Vec<_> = listed
            .branches
            .iter()
            .chain(&listed.remote_branches)
            .filter(|row| !row.is_head)
            .collect();
        heads.sort_by(|a, b| {
            b.committer_date
                .cmp(&a.committer_date)
                .then_with(|| natural_cmp(&a.kind, &b.kind))
                .then_with(|| natural_cmp(&a.refname, &b.refname))
        });
        for row in heads {
            tips.push(tip(
                &row.object_id,
                format!("ref:{}", row.refname),
                &row.short_name,
            ));
        }
        let mut tags: Vec<_> = listed.tags.iter().collect();
        tags.sort_by(|a, b| {
            b.committer_date
                .cmp(&a.committer_date)
                .then_with(|| natural_cmp(&a.refname, &b.refname))
        });
        for row in tags {
            let sha = row.peeled_object_id.as_deref().unwrap_or(&row.object_id);
            tips.push(tip(sha, format!("tag:{}", row.refname), &row.short_name));
        }
        let graph = session.graph.clone();
        if graph.read(cx).order().tips() != tips.as_slice() {
            graph.update(cx, |g, cx| g.reorder(|order| order.set_tips(tips), cx));
        }
        cx.notify();
    }

    /// Restores the kept selection and scroll, and says what a finished load did.
    fn say(&mut self, message: String, cx: &mut Context<Self>) {
        announce(message.clone(), cx);
        self.live = message;
        cx.notify();
    }

    fn ops_changed(&mut self, cx: &mut Context<Self>) {
        let said = self.session.read(cx).ops.read(cx).announcement();
        if said != self.heard.0 {
            let said = said.to_owned();
            self.heard.0.clone_from(&said);
            if !said.is_empty() {
                self.say(said, cx);
            }
        }
        cx.notify();
    }

    fn graph_changed(&mut self, cx: &mut Context<Self>) {
        let graph = self.session.read(cx).graph.read(cx);
        let failed = graph.failure().map(|failure| failure.title);
        let title = failed.map(|message| message.key());
        if title != self.heard.1 {
            self.heard.1 = title;
            if let Some(message) = failed {
                let message = t(cx, message, &[]);
                self.say(message, cx);
            }
        }
        if self.session.read(cx).graph.read(cx).loading() == Loading::Refreshing {
            self.close_menu(cx);
        }
        let graph = self.session.read(cx).graph.read(cx);
        let (loading, rows) = (graph.loading(), graph.store().len());
        let (exhausted, remaining) = (graph.walk().exhausted, graph.walk().remaining);
        let auto = graph.auto_refreshing();
        let plan = graph.order().plan();
        let sha = self
            .pending_sha
            .clone()
            .or_else(|| self.selection.sha().map(str::to_owned));
        let mut selected = false;
        // The walk runs ahead of the rows laid out, so it is over only once the load is idle.
        let complete = exhausted && loading == Loading::Idle;
        if let Some(sha) = sha {
            selected = self.selection.select_sha(graph.store(), &sha);
            // A swapped-in store may hold it only in a later page.
            if !selected && !complete && self.pending_sha.is_none() {
                self.pending_sha = Some(sha);
                self.pending_quiet = true;
            }
        }
        let display = selected
            .then(|| self.selection.row())
            .flatten()
            .and_then(|row| plan.display_row_of(row));
        // A kept row beyond the history lands on the last one.
        let kept_scroll = self
            .pending_scroll
            .filter(|row| *row < plan.store_len() || (rows > 0 && loading == Loading::Idle))
            .map(|row| plan.containing_display_row(row.min(plan.store_len().saturating_sub(1))));
        if self.pending_sha.is_some() && (selected || complete) {
            self.pending_sha = None;
            let quiet = std::mem::take(&mut self.pending_quiet);
            if kept_scroll.is_none()
                && !quiet
                && let Some(row) = display
            {
                self.scroll
                    .scroll_to_item(row as usize, ScrollStrategy::Center);
            }
        }
        let laid_out = self.centre_wanted.and_then(|row| plan.display_row_of(row));
        if let Some(row) = laid_out {
            self.centre_wanted = None;
            self.scroll
                .scroll_to_item(row as usize, ScrollStrategy::Center);
        }
        if let Some(row) = kept_scroll {
            self.pending_scroll = None;
            self.align_top(row, cx);
        }

        let loads = matches!(loading, Loading::LoadingMore | Loading::Refreshing);
        if loads && self.loading_from.is_none() {
            self.loading_from = Some((loading, rows));
            let top = self.top_sha.clone();
            self.anchor = top
                .filter(|_| auto && loading == Loading::Refreshing)
                .and_then(|sha| self.row_top(&sha, cx).map(|top| (sha, top)));
        } else if loading == Loading::Idle
            && let Some((what, before)) = self.loading_from.take()
        {
            let message = match what {
                Loading::LoadingMore => Some(notice::load_more_announcement(
                    cx,
                    i64::from(rows.saturating_sub(before)),
                    remaining,
                    exhausted,
                )),
                _ if auto => None,
                _ => Some(notice::refresh_announcement(cx, i64::from(rows))),
            };
            if let Some(message) = message {
                self.say(message, cx);
            }
        }
        // Rows that arrive above must not move the ones being read.
        if let Some((sha, was)) = self.anchor.clone()
            && let Some(top) = self.row_top(&sha, cx)
            && top != was
        {
            // By what the row moved, so a row cut by the top edge stays cut.
            let offset = self.scroll.offset();
            self.scroll
                .set_offset(point(offset.x, offset.y - (top - was)));
            self.anchor = Some((sha, top));
        }
        if loading == Loading::Idle {
            self.anchor = None;
        }
        cx.notify();
    }

    /// Puts `row` at the top edge. The list's `ScrollStrategy::Top` leaves a row already in view
    /// where it is.
    fn align_top(&mut self, row: u32, cx: &mut Context<Self>) {
        let top = self.top_of(row, cx);
        let x = self.scroll.offset().x;
        self.scroll.set_offset(point(x, -top));
    }

    fn top_of(&mut self, row: u32, cx: &mut Context<Self>) -> Pixels {
        let sizes = self.row_sizes(cx);
        let above = sizes.iter().take(row as usize);
        above.fold(px(0.), |sum, size| sum + size.height)
    }

    /// Where the row holding `sha` starts.
    fn row_top(&mut self, sha: &str, cx: &mut Context<Self>) -> Option<Pixels> {
        let graph = self.session.read(cx).graph.read(cx);
        let row = graph.store().row_of_sha(sha)?;
        let row = graph.order().plan().containing_display_row(row);
        Some(self.top_of(row, cx))
    }

    /// Keeps the top row's commit, saved so a restart opens where the reader was.
    pub(crate) fn note_top(&mut self, row: u32, cx: &mut Context<Self>) {
        if self.pending_scroll.is_some() {
            return;
        }
        let graph = self.session.read(cx).graph.read(cx);
        let plan = graph.order().plan();
        if row >= plan.len() {
            return;
        }
        let top = plan.entry(row).store_row;
        let sha = graph.store().sha(top);
        self.top_sha = Some(sha.clone());
        // The reader scrolled during a refresh: hold on to what is now at the top.
        if self.anchor.is_some() {
            self.anchor = self.row_top(&sha, cx).map(|top| (sha, top));
        }
        if self.view.scroll_row != top {
            self.view.scroll_row = top;
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                view.update(cx, |this, cx| this.save_view(cx)).ok();
            });
        }
    }

    fn take_reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sha) = self.session.update(cx, |s, _| s.take_reveal()) else {
            return;
        };
        let graph = self.session.read(cx).graph.clone();
        match graph.update(cx, |g, cx| g.reveal_sha(&sha, cx)) {
            RevealStart::Done(revealed) => self.revealed(&sha, revealed, cx),
            RevealStart::Paging(done) => {
                self.say_reveal(notice::RevealNotice::Loading, cx);
                self.reveal = Some(cx.spawn_in(window, async move |this, cx| {
                    if let Ok(revealed) = done.recv().await {
                        this.update(cx, |this, cx| this.revealed(&sha, revealed, cx))
                            .ok();
                    }
                }));
            }
        }
    }

    fn say_reveal(&mut self, what: notice::RevealNotice, cx: &mut Context<Self>) {
        let message = notice::reveal_announcement(cx, what);
        self.say(message, cx);
    }

    fn revealed(&mut self, sha: &str, revealed: Revealed, cx: &mut Context<Self>) {
        match revealed {
            Revealed::Found => {
                self.reveal_failure = None;
                self.pending_sha = None;
                let graph = self.session.read(cx).graph.clone();
                if self.selection.select_sha(graph.read(cx).store(), sha)
                    && let Some(row) = self.selection.row()
                {
                    self.scroll_to_commit(row, cx);
                }
                self.persist(cx);
                cx.notify();
            }
            Revealed::NotFound => self.say_reveal(notice::RevealNotice::NotFound, cx),
            Revealed::Cancelled => {}
            Revealed::Failed(error) => {
                let failure = notice::AsyncFailure::RevealCommit;
                let params = [("error", Arg::from(error.as_str()))];
                let message = t(cx, failure.error(), &params);
                self.reveal_failures += 1;
                self.reveal_failure = Some(failure.notice(cx, error));
                self.say(message, cx);
            }
        }
    }

    /// Centres the commit, expanding the collapsed group that hides it.
    fn scroll_to_commit(&mut self, row: u32, cx: &mut Context<Self>) {
        let graph = self.session.read(cx).graph.clone();
        let plan = graph.read(cx).order().plan();
        if plan.display_row_of(row).is_none() {
            let key = plan.group_key(plan.containing_display_row(row)).to_owned();
            graph.update(cx, |g, cx| g.reorder(|order| order.toggle_group(&key), cx));
        }
        // A large history lays out later, and the group is still closed until then.
        let plan = graph.read(cx).order().plan();
        match plan.display_row_of(row) {
            Some(display) => self
                .scroll
                .scroll_to_item(display as usize, ScrollStrategy::Center),
            None => self.centre_wanted = Some(row),
        }
    }

    pub(crate) fn persist(&mut self, cx: &mut Context<Self>) {
        self.view.selected_sha = self
            .selection
            .sha()
            .map(str::to_owned)
            .or_else(|| self.pending_sha.clone());
        let requests = self.session.read(cx).change_requests.clone();
        let sha = self.view.selected_sha.clone();
        requests.update(cx, |requests, cx| requests.select(sha, cx));
        self.select_detail(cx);
        self.view.repo_id = self.session.read(cx).repo_id().map(str::to_owned);
        self.view.loaded_rows = self.session.read(cx).graph.read(cx).store().len();
        self.save_view(cx);
    }

    /// The detail pane follows the selected commit or stash row.
    fn select_detail(&mut self, cx: &mut Context<Self>) {
        let mut sha = self.view.selected_sha.clone();
        let session = self.session.read(cx);
        let store = session.graph.read(cx).store();
        let stash = sha.as_deref().is_some_and(|sha| {
            store.row_of_sha(sha).is_some_and(|row| {
                store
                    .decorations(row)
                    .iter()
                    .any(|d| matches!(d, DecorationRef::Stash { .. }))
            })
        });
        let (detail, stashes) = (session.detail.clone(), session.stashes.clone());
        // A stash picked from the branch list stays until the row selection moves.
        if self.routed != sha {
            self.routed = sha.clone();
            let picked = sha.clone().filter(|_| stash);
            stashes.update(cx, |stashes, cx| stashes.select(picked, cx));
        }
        if stash {
            sha = None;
        }
        detail.update(cx, |detail, cx| {
            // The same commit again retries a read that failed.
            let failed = detail.error().is_some() && detail.detail().is_none();
            if detail.sha() != sha.as_deref() || failed {
                detail.select(sha, cx);
            }
        });
    }

    fn on_pane(&mut self, _: Entity<CommitPane>, event: &PaneEvent, cx: &mut Context<Self>) {
        self.pane_said(event, cx);
    }

    fn on_local_pane(&mut self, _: Entity<LocalPane>, event: &PaneEvent, cx: &mut Context<Self>) {
        self.pane_said(event, cx);
    }

    /// A newly picked stash takes the detail region from the working tree.
    fn on_stash(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let picked = session.stashes.read(cx).selected().map(|e| e.sha.clone());
        let working = session.working.clone();
        if self.opened_stash != picked {
            self.opened_stash = picked.clone();
            if picked.is_some() {
                working.update(cx, |working, cx| working.select(false, cx));
                self.set_detail_open(true, cx);
            }
        }
        cx.notify();
    }

    fn pane_said(&mut self, event: &PaneEvent, cx: &mut Context<Self>) {
        match event {
            PaneEvent::Say(message) => self.say(message.clone(), cx),
        }
    }

    /// Leaving the wide layout with nothing selected closes the pane; widening leaves it.
    fn resized(&mut self, width: f32, cx: &mut Context<Self>) {
        let overlaid = (width < GRAPH_OVERLAY_W).then_some(width);
        if std::mem::replace(&mut self.overlaid, overlaid) != overlaid {
            cx.notify();
        }
        let wide = width >= GRAPH_WIDE_W;
        if std::mem::replace(&mut self.wide, wide)
            && !wide
            && self.selection.sha().is_none()
            && self.pending_sha.is_none()
        {
            self.set_detail_open(false, cx);
        }
    }

    pub(crate) fn set_detail_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.view.detail_open != open {
            self.view.detail_open = open;
            self.save_view(cx);
            cx.notify();
        }
    }

    fn save_view(&mut self, cx: &mut Context<Self>) {
        let patch = json!({ "viewState": self.view });
        let id = self.tab_id.clone();
        self.tabs.update(cx, |tabs, cx| {
            tabs.patch_tab_state(&id, REPO_GRAPH, &patch, true, cx);
        });
    }

    /// A click opens the detail pane on a commit; a second one on the selected commit closes it.
    fn row_clicked(&mut self, row: u32, window: &mut Window, cx: &mut Context<Self>) {
        // Read before the selection moves, which opens a closed pane itself.
        let shown = self.view.detail_open && self.selected_display(cx) == Some(row);
        self.select_row(row, window, cx);
        if self.selected_display(cx) == Some(row) {
            let open = !shown;
            self.set_detail_open(open, cx);
        }
    }

    fn select_row(&mut self, row: u32, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let graph = self.session.read(cx).graph.clone();
        let read = graph.read(cx);
        let plan = read.order().plan();
        if row >= plan.len() {
            return;
        }
        let entry = plan.entry(row);
        if entry.kind == RowKind::Collapsed {
            let key = plan.group_key(row).to_owned();
            self.cursor = Some((row, Cursor::Group(key.clone())));
            graph.update(cx, |g, cx| g.reorder(|order| order.toggle_group(&key), cx));
        } else {
            self.cursor = Some((row, Cursor::Commit(read.store().sha(entry.store_row))));
            self.pending_sha = None;
            self.selection.select(read.store(), entry.store_row);
            let working = self.session.read(cx).working.clone();
            working.update(cx, |working, cx| working.select(false, cx));
            if !self.wide {
                self.set_detail_open(true, cx);
            }
            self.persist(cx);
        }
        cx.notify();
    }

    /// The menu key or Shift+F10: the row's menu, under the row.
    fn key_menu(&mut self, row: u32, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.scroll.base_handle().bounds();
        let under = self.top_of(row, cx) + self.scroll.offset().y + px(row_metrics(cx).compact);
        let below = under.max(px(0.)).min(view.size.height);
        self.row_menu(row, point(view.origin.x, view.origin.y + below), window, cx);
    }

    /// A right click selects; the menu's entries come with the actions they run.
    fn row_menu(
        &mut self,
        row: u32,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let graph = self.session.read(cx).graph.read(cx);
        let plan = graph.order().plan();
        if row >= plan.len() {
            return;
        }
        let entry = plan.entry(row);
        let commit = (entry.kind == RowKind::Commit).then(|| {
            let store = graph.store();
            (
                store.sha(entry.store_row),
                store.subject(entry.store_row).to_owned(),
            )
        });
        if commit.is_none() || self.selected_display(cx) != Some(row) {
            self.select_row(row, window, cx);
        }
        let Some((sha, subject)) = commit else {
            return;
        };
        let view = cx.weak_entity();
        let copy = |id, label, said, text: String| {
            let view = view.clone();
            let say = move |message: String, cx: &mut App| {
                view.update(cx, |this, cx| this.say(message, cx)).ok();
            };
            copy_item(id, label, said, text, say, cx)
        };
        let ops = self.session.read(cx).ops.clone();
        let stash = self.session.read(cx).stashes.read(cx);
        if let Some(entry) = stash.entries().iter().find(|e| e.sha == sha).cloned() {
            let items = self.ref_menu.items(Target::Stash(entry), window, cx);
            self.show_menu(at, items, window, cx);
            return;
        }
        let label = t(cx, git::MENU_CHECKOUT_DETACHED_LABEL, &[]);
        let detach = self
            .ref_menu
            .gated("checkoutDetached", label, "checkout", "check", cx);
        let target = sha.clone();
        let items = vec![
            MenuItem::item(detach, move |cx| {
                let target = target.clone();
                ops.update(cx, |ops, cx| {
                    ops.run_checkout(target, CheckoutMode::Detach, cx);
                });
            }),
            self.ref_menu.ask(
                "createBranchHere",
                git::MENU_NEW_BRANCH_LABEL,
                "git-branch",
                Ask::NewBranch(sha.clone()),
                cx,
            ),
            self.ref_menu.ask(
                "createTagHere",
                git::MENU_NEW_TAG_LABEL,
                "tag",
                Ask::NewTag(sha.clone()),
                cx,
            ),
            // A commit is a point, so the worktree starts detached at it.
            self.ref_menu.worktree(
                WorktreeSeed {
                    mode: "detach",
                    branch: String::new(),
                    start_point: Some(sha.clone()),
                },
                cx,
            ),
            MenuItem::Separator,
            copy(
                "copySha",
                git::MENU_COPY_SHA_LABEL,
                git::COPY_FULL_SHA_ANNOUNCE,
                sha,
            ),
            copy(
                "copyMessage",
                git::MENU_COPY_COMMIT_MESSAGE_LABEL,
                git::COPY_COMMIT_MESSAGE_ANNOUNCE,
                subject,
            ),
        ];
        self.show_menu(at, items, window, cx);
    }

    /// A ref badge's menu; the right click selects its row, as on the rest of the row.
    pub(crate) fn ref_menu_at(
        &mut self,
        painted: &Cursor,
        name: &str,
        remote: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self.display_of(painted, cx)
            && self.selected_display(cx) != Some(row)
        {
            self.select_row(row, window, cx);
        }
        let refs = self.session.read(cx).refs.read(cx);
        let target = if remote {
            let local = local_name(name);
            let checkout = if refs.branch(local).is_some() {
                local
            } else {
                name
            };
            Target::Remote {
                name: name.to_owned(),
                checkout: checkout.to_owned(),
            }
        } else {
            Target::Branch {
                name: name.to_owned(),
                is_head: refs.current_branch_name() == Some(name),
            }
        };
        let items = self.ref_menu.items(target, window, cx);
        self.show_menu(at, items, window, cx);
    }

    /// An open dialog holds a layer, so an overlay above it keeps the focus.
    fn sync_dialog_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.name_dialog.is_some()
            || self.stash_dialog.is_some()
            || self.worktree_dialog.is_some()
            || self.settings_dialog.is_some()
            || self.force_dialog.is_some();
        self.layers.sync(&mut self.slot, shown, window, cx);
        let top = self.layers.is_top(&self.slot, cx);
        if let Some((dialog, _)) = &self.name_dialog {
            dialog.update(cx, |dialog, _| dialog.set_top(top));
        }
        if let Some((dialog, _)) = &self.worktree_dialog {
            dialog.update(cx, |dialog, _| dialog.set_top(top));
        }
        if let Some((dialog, _)) = &self.stash_dialog {
            dialog.update(cx, |dialog, _| dialog.set_top(top));
        }
        if let Some((dialog, _)) = &self.settings_dialog {
            dialog.update(cx, |dialog, _| dialog.set_top(top));
        }
        if let Some(dialog) = &self.force_dialog {
            dialog.update(cx, |dialog, _| dialog.set_top(top));
        }
    }

    fn show_menu(
        &mut self,
        at: Point<Pixels>,
        items: Vec<MenuItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        overlays::open_menu(window, at, items, cx);
        self.menu_open = true;
        self.window_id = Some(window.window_handle().window_id());
    }

    /// Closes the row menu: its row may be gone after a refresh.
    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.menu_open) {
            return;
        }
        if let Some(overlays) = self.window_id.and_then(|id| OverlayRegistry::of(id, cx)) {
            overlays.menu.update(cx, |menu, cx| menu.close(cx));
        }
    }

    fn selected_display(&self, cx: &App) -> Option<u32> {
        let graph = self.session.read(cx).graph.read(cx);
        graph.order().plan().display_row_of(self.selection.row()?)
    }

    /// The cursor's display row now.
    fn cursor_row(&self, cx: &App) -> Option<u32> {
        let (at, cursor) = self.cursor.as_ref()?;
        let graph = self.session.read(cx).graph.read(cx);
        let plan = graph.order().plan();
        let found = match cursor {
            Cursor::Commit(sha) => graph
                .store()
                .row_of_sha(sha)
                .map(|row| plan.containing_display_row(row)),
            Cursor::Group(_) => self.display_of(cursor, cx),
        };
        Some(found.unwrap_or(*at))
    }

    /// Where `target` itself is drawn now; `None` once a new plan no longer draws it.
    fn display_of(&self, target: &Cursor, cx: &App) -> Option<u32> {
        let graph = self.session.read(cx).graph.read(cx);
        let plan = graph.order().plan();
        match target {
            Cursor::Commit(sha) => plan.display_row_of(graph.store().row_of_sha(sha)?),
            Cursor::Group(key) => (0..plan.len()).find(|row| {
                plan.entry(*row).kind == RowKind::Collapsed && plan.group_key(*row) == key
            }),
        }
    }

    /// The plan can change between a frame and its click, so the pointer names a row by identity.
    pub(crate) fn pointer_click(
        &mut self,
        painted: &Cursor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pressed = self.pressed.take();
        if let Some(row) = self.display_of(pressed.as_ref().unwrap_or(painted), cx) {
            self.row_clicked(row, window, cx);
        }
    }

    pub(crate) fn pointer_menu(
        &mut self,
        painted: &Cursor,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self.display_of(painted, cx) {
            self.row_menu(row, at, window, cx);
        }
    }

    fn move_to(&mut self, row: u32, cx: &mut Context<Self>) {
        let graph = self.session.read(cx).graph.read(cx);
        let plan = graph.order().plan();
        if plan.is_empty() {
            return;
        }
        let row = row.min(plan.len() - 1);
        let entry = plan.entry(row);
        if entry.kind == RowKind::Commit {
            self.cursor = Some((row, Cursor::Commit(graph.store().sha(entry.store_row))));
            self.pending_sha = None;
            self.selection.select(graph.store(), entry.store_row);
            if !self.wide {
                self.set_detail_open(true, cx);
            }
        } else {
            self.cursor = Some((row, Cursor::Group(plan.group_key(row).to_owned())));
        }
        self.scroll
            .scroll_to_item(row as usize, ScrollStrategy::Nearest);
        self.persist(cx);
        cx.notify();
    }

    fn on_search(
        &mut self,
        _: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Select(sha) => {
                let sha = sha.clone();
                self.session
                    .update(cx, |session, cx| session.request_reveal(&sha, cx));
            }
            SearchEvent::Options => {
                let search = self.session.read(cx).search.read(cx);
                let query = search.query();
                self.view.search_case_sensitive = query.case_sensitive;
                self.view.search_whole_word = query.whole_word;
                self.view.search_regex = query.regex;
                self.view.search_scope = query.scope;
                self.persist(cx);
            }
            SearchEvent::Close => self.set_search_open(false, window, cx),
        }
    }

    /// Opening focuses the input; closing drops the query and gives the grid the keys.
    pub(crate) fn set_search_open(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.view.search_open = open;
        if open {
            self.search_box
                .update(cx, |search, cx| search.focus(window, cx));
        } else {
            self.search_box
                .update(cx, |search, cx| search.reset(window, cx));
            window.focus(&self.focus, cx);
        }
        self.persist(cx);
        cx.notify();
    }

    pub(crate) fn set_refs_open(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.refs_open == open {
            return;
        }
        self.refs_open = open;
        self.refs_popover.update(cx, |popover, cx| {
            if open {
                popover.opened(window, cx);
            } else {
                popover.closed(window, cx);
            }
        });
        if !open {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.session.read(cx).settings.clone();
        let dialog = cx.new(|cx| RepoSettingsDialog::new(settings, window, cx));
        let closed = cx.subscribe_in(&dialog, window, |this, _, _: &Closed, window, cx| {
            this.settings_dialog = None;
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self.settings_dialog = Some((dialog, closed));
        cx.notify();
    }

    fn on_picker(
        &mut self,
        _: &Entity<RefsPopover>,
        ask: &PickerAsk,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ask {
            PickerAsk::Rename(name) => {
                self.set_refs_open(true, window, cx);
                let (name, popover) = (name.clone(), self.refs_popover.clone());
                // The closing menu hands focus back first, else its blur cancels the field.
                window.defer(cx, move |window, cx| {
                    popover.update(cx, |popover, cx| popover.start_rename(name, window, cx));
                });
            }
            PickerAsk::OpenChangeRequest(number) => self.open_change_request(*number, cx),
        }
    }

    pub(crate) fn open_change_request(&mut self, number: i64, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let Some(repo_id) = session.repo_id() else {
            return;
        };
        let host = session.host(self.tabs.clone(), &self.code_repo_id, repo_id);
        let requests = session.change_requests.clone();
        let failed = open_change_request(&host, &requests, number, cx);
        cx.spawn(async move |this, cx| {
            let Some(message) = failed.await else {
                return;
            };
            this.update(cx, |this, cx| this.say(message, cx)).ok();
        })
        .detach();
    }

    fn on_ask(&mut self, _: &Entity<Asks>, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) {
        self.set_refs_open(false, window, cx);
        let (session, ask) = (self.session.clone(), ask.clone());
        let dialog = cx.new(|cx| NameDialog::new(session, ask, window, cx));
        let closed = cx.subscribe_in(&dialog, window, |this, _, _: &Closed, window, cx| {
            this.name_dialog = None;
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self.name_dialog = Some((dialog, closed));
        cx.notify();
    }

    fn on_worktree(
        &mut self,
        _: &Entity<Asks>,
        seed: &WorktreeSeed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_refs_open(false, window, cx);
        let (session, seed) = (self.session.clone(), seed.clone());
        let dialog = cx.new(|cx| WorktreeDialog::new(session, seed, window, cx));
        let closed = cx.subscribe_in(&dialog, window, |this, _, _: &Closed, window, cx| {
            this.worktree_dialog = None;
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self.worktree_dialog = Some((dialog, closed));
        cx.notify();
    }

    pub(crate) fn open_stash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let ops = session.ops.clone();
        let untracked = session
            .settings
            .read(cx)
            .get()
            .kira_space_stash_include_untracked;
        let dialog = cx.new(|cx| StashDialog::new(ops, untracked, window, cx));
        let closed = cx.subscribe_in(&dialog, window, |this, _, _: &Closed, window, cx| {
            this.stash_dialog = None;
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self.stash_dialog = Some((dialog, closed));
        cx.notify();
    }

    /// The find shortcut: opens, or closes when the keys are already in the row.
    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inside = self.view.search_open && self.search_box.read(cx).has_focus(window, cx);
        self.set_search_open(!inside, window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.cursor_row(cx).or_else(|| self.selected_display(cx));
        let page = (f32::from(self.scroll.base_handle().bounds().size.height)
            / row_metrics(cx).compact)
            .max(1.0) as u32;
        if is_menu_key(&event.keystroke) {
            if let Some(row) = at {
                self.key_menu(row, window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let target = match event.keystroke.key.as_str() {
            "up" => at.map_or(0, |row| row.saturating_sub(1)),
            "down" => at.map_or(0, |row| row + 1),
            "home" => 0,
            "end" => u32::MAX,
            "pageup" => at.unwrap_or(0).saturating_sub(page),
            "pagedown" => at.unwrap_or(0).saturating_add(page),
            "enter" | "space" => {
                if let Some(row) = at {
                    self.row_clicked(row, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            "/" => {
                self.set_search_open(true, window, cx);
                cx.stop_propagation();
                return;
            }
            "f5" => {
                self.refresh(cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.move_to(target, cx);
        cx.stop_propagation();
    }

    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.reveal_failure = None;
        let graph = self.session.read(cx).graph.clone();
        graph.update(cx, |g, cx| {
            if g.loading() == Loading::Idle {
                g.refresh(cx);
            }
        });
    }

    pub(crate) fn toggle_collapse(&mut self, cx: &mut Context<Self>) {
        self.view.collapse_branches = !self.view.collapse_branches;
        let on = self.view.collapse_branches;
        let graph = self.session.read(cx).graph.clone();
        graph.update(cx, |g, cx| g.reorder(|order| order.set_collapse(on), cx));
        self.persist(cx);
        cx.notify();
    }

    /// The last thing that went wrong: the stream's failure, a failed reveal, else the last
    /// operation's. A dismissed one stays away until its source fails again.
    fn failure(&self, cx: &App) -> Option<(FailureNotice, bool, Source)> {
        let session = self.session.read(cx);
        let graph = session.graph.read(cx);
        let ops = session.ops.read(cx);
        let walk = graph.failure().map(|failure| {
            let notice = FailureNotice {
                title: notice::say(cx, failure.title),
                detail: failure.detail.clone(),
                hint: git::FAILURE_RETRY_GRAPH_HINT,
                logged: failure.logged,
            };
            (notice, true, Source::Walk(graph.failures()))
        });
        let reveal = || {
            let source = Source::Reveal(self.reveal_failures);
            self.reveal_failure.clone().map(|n| (n, false, source))
        };
        let last = || {
            let source = Source::Ops(ops.failures());
            ops.last_failure().cloned().map(|n| (n, false, source))
        };
        let shown = |found: &(FailureNotice, bool, Source)| self.dismissed != Some(found.2);
        walk.filter(shown)
            .or_else(|| reveal().filter(shown))
            .or_else(|| last().filter(shown))
    }

    fn banner(
        &self,
        notice: FailureNotice,
        retry: bool,
        source: Source,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hint = notice::say(cx, notice.hint);
        // The alert inks all of it, as the web's title and descriptions are.
        let mut body = v_flex().min_w_0().child(text(notice.title.clone()));
        if let Some(detail) = &notice.detail {
            body = body.child(text(detail.clone()));
        }
        body = body.child(mark("failure-banner-hint", text(hint)));
        let mut actions = kira_ui::row(Space::S2);
        if retry {
            actions = actions.child(
                action_button("failure-banner-retry")
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::Kira)
                    .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
                    .on_press(press(cx, |this, _, cx| this.refresh(cx))),
            );
        }
        if notice.logged {
            actions = actions.child(
                action_button("failure-banner-operations")
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::Kira)
                    .label(t(cx, git::FAILURE_SHOW_OPERATIONS_LABEL, &[]))
                    .on_press(press(cx, |this, _, cx| {
                        this.layout
                            .update(cx, |layout, cx| layout.show_operations_panel(cx));
                    })),
            );
        }
        actions = actions.child(
            close_button(
                "failure-banner-dismiss",
                t(cx, common::ACTION_DISMISS_LABEL, &[]),
            )
            .on_press(press(cx, move |this, _, cx| {
                this.dismissed = Some(source);
                cx.notify();
            })),
        );
        error_alert_around("failure-banner", body)
            .region(t(cx, git::FAILURE_BANNER_ARIA, &[]))
            .strip(true)
            .no_icon()
            .action(actions)
            .into_any_element()
    }

    /// Loads the next page, or all with Alt held; Cancel stays while one runs.
    fn load_more_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let session = self.session.read(cx);
        let graph = session.graph.read(cx);
        let walk = graph.walk();
        let busy = graph.loading() != Loading::Idle;
        if walk.exhausted || (!busy && walk.remaining <= 0) {
            return None;
        }
        let page = session.settings.read(cx).get().kira_space_graph_page_size;
        let remaining = walk.remaining;
        let label = load_more_label(busy, remaining, page, cx);
        let mut row = div()
            .flex()
            .justify_center()
            .gap_by(Space::S2)
            .pad(Space::S2)
            .flex_none()
            .child(
                action_button("load-more")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("fold-down")
                    .label(label)
                    .tooltip(tooltip_card(t(cx, git::LOAD_MORE_LOAD_ALL_HINT, &[])))
                    .pending(busy)
                    .on_press(press(cx, |this, window, cx| {
                        let graph = this.session.read(cx).graph.clone();
                        let all = window.modifiers().alt;
                        graph.update(cx, |g, cx| {
                            if g.loading() != Loading::Idle {
                                return;
                            }
                            if all {
                                g.load_all(cx);
                            } else {
                                g.load_more(1, cx);
                            }
                        });
                    })),
            );
        if busy {
            row = row.child(
                action_button("load-more-cancel")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("debug-stop")
                    .name(t(cx, git::LOAD_MORE_CANCEL_ARIA, &[]))
                    .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                    .on_press(press(cx, |this, _, cx| {
                        let graph = this.session.read(cx).graph.clone();
                        graph.update(cx, |g, cx| {
                            g.cancel_load();
                            cx.notify();
                        });
                    })),
            );
        }
        Some(row.into_any_element())
    }

    /// The graph, with the detail pane beside it while open.
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let graph = self.graph_region(window, cx);
        if !self.view.detail_open {
            return graph;
        }
        let view = cx.weak_entity();
        let escaped = cx.weak_entity();
        let escape = window_escape("repo-graph-escape", move |_, cx| {
            escaped
                .update(cx, |this, cx| this.set_detail_open(false, cx))
                .ok();
        });
        let pane = if self.shows_local(cx) {
            self.local_pane.clone().into_any_element()
        } else {
            self.pane.clone().into_any_element()
        };
        // Laid over the graph, the sheet takes Escape itself.
        let beside = self.overlaid.is_none();
        let region = mark(
            "detail-region",
            div()
                .size_full()
                .when(beside, |el| {
                    el.on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            this.set_detail_open(false, cx);
                            window.focus(&this.focus, cx);
                            cx.stop_propagation();
                        }
                    }))
                })
                .child(pane),
        );
        if let Some(width) = self.overlaid {
            return self.overlaid_detail(width, graph, region, escape, cx);
        }
        let detail = SplitPane::new(region)
            .size(self.view.detail_width)
            .range(GRAPH_DETAIL_MIN_W, GRAPH_DETAIL_MAX_W)
            .divider_label(t(cx, git::DETAIL_RESIZE_HANDLE_LABEL, &[]));
        let split = split_panes(
            "repo-graph-split",
            Axis::Horizontal,
            vec![
                SplitPane::new(v_flex().size_full().min_h_0().child(graph)),
                detail,
            ],
        )
        .unruled()
        .on_resize(move |sizes, _, cx| {
            let Some(&width) = sizes.get(1) else { return };
            view.update(cx, |this, cx| {
                if this.view.detail_width != width {
                    this.view.detail_width = width;
                    this.save_view(cx);
                }
            })
            .ok();
        });
        div()
            .flex_1()
            .min_h_0()
            .child(split)
            .child(escape)
            .into_any_element()
    }

    /// A narrow view keeps the graph whole and lays the pane over it, closed by a press beside it.
    fn overlaid_detail(
        &mut self,
        width: f32,
        graph: AnyElement,
        region: impl IntoElement,
        escape: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.weak_entity();
        let sheet = side_sheet(GRAPH_OVERLAY_DETAIL_W, width, region, move |window, cx| {
            view.update(cx, |this, cx| {
                this.set_detail_open(false, cx);
                window.focus(&this.focus, cx);
            })
            .ok();
        });
        v_flex()
            .flex_1()
            .min_h_0()
            .relative()
            .child(graph)
            .child(sheet)
            .child(escape)
            .into_any_element()
    }

    fn graph_region(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.date_floor = date_floor(window, cx);
        let available = self.width;
        let lanes = self.session.read(cx).graph.read(cx).layout().lane_count();
        let widths = &self.view.column_widths;
        self.fit = fit_columns(
            graph_width(widths.graph, lanes, self.graph_auto),
            widths.author,
            widths.date,
            self.date_floor,
            available,
            self.view.detail_open,
        );
        let list = self.commit_list(cx);
        let width = width_probe(cx, |this, width, cx| {
            if this.width != width {
                this.width = width;
                cx.notify();
            }
        });
        let grid = mark(
            "commit-grid",
            v_flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(width)
                .on_drag_move(cx.listener(|this, event, _, cx| this.column_dragged(event, cx)))
                .child(columns::header(self.view.detail_open))
                .child(list)
                .children(self.resize_handles(&self.column_focus, cx)),
        );
        let focus = self.focus.clone();
        let mut region = v_flex()
            .flex_1()
            .min_h_0()
            .track_focus(&focus)
            .on_key_down(cx.listener(Self::on_key))
            .children(self.uncommitted_strip(cx))
            .child(grid);
        if let Some(more) = self.load_more_button(cx) {
            region = region.child(more);
        }
        mark("graph-region", region).into_any_element()
    }
}

/// Reports the width its parent was laid out with.
fn width_probe(
    cx: &mut Context<RepoGraphView>,
    said: fn(&mut RepoGraphView, f32, &mut Context<RepoGraphView>),
) -> impl IntoElement + use<> {
    let measure = cx.entity();
    gpui::canvas(
        move |bounds, _, cx| {
            let width = f32::from(bounds.size.width);
            let measure = measure.clone();
            // gpui drops a notify while a frame is drawn.
            cx.defer(move |cx| measure.update(cx, |this, cx| said(this, width, cx)));
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

impl Render for RepoGraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only the drawn tab renders, so it is the one that holds the keys.
        let refresh = cx.entity().downgrade();
        self.refresh_key = Some(Commands::register(
            window,
            ShortcutId::ViewRefresh,
            move |_, cx| {
                refresh.update(cx, |view, cx| view.refresh(cx)).ok();
            },
            cx,
        ));
        let find = cx.entity().downgrade();
        self.find_key = Some(Commands::register(
            window,
            ShortcutId::ViewFind,
            move |window, cx| {
                find.update(cx, |view, cx| view.find(window, cx)).ok();
            },
            cx,
        ));
        let session = self.session.read(cx);
        let (state, blocked, boot_error) = match session.opening() {
            Opening::Running if self.connected => ("connected", None, None),
            Opening::Running => ("connecting", None, None),
            Opening::Answered(opened) => (
                "connected",
                (opened.kind != "ok").then(|| opened.clone()),
                None,
            ),
            Opening::Failed(error) => ("connected", None, Some(error_text(error))),
        };
        let pick_error = boot_error.clone().filter(|_| self.picked_folder);
        let boot_error = boot_error.filter(|_| !self.picked_folder);
        if matches!(session.opening(), Opening::Answered(_)) {
            self.picked_folder = false;
        }
        let unborn = session
            .refs
            .read(cx)
            .head()
            .filter(|head| head.kind == "unborn")
            .map(|head| head.name.clone());
        let ready = matches!(session.opening(), Opening::Answered(_)) && blocked.is_none();
        self.folders_read &= !ready;

        let mut root = pane_root(Ground::Base)
            .id("repo-graph-view")
            .key_context(KeyScope::View.key_context().unwrap_or_default())
            .relative()
            .child(width_probe(cx, Self::resized))
            .overflow_hidden()
            .text_scale(TextSize::Md)
            .child(mark("connection-state", sr_only(state)))
            .child(mark("live-announcements", sr_only(self.live.clone())));
        let boot_error = boot_error.or_else(|| self.boot_failure.clone());
        if let Some((notice, retry, source)) = self.failure(cx) {
            root = root.child(self.banner(notice, retry, source, cx));
        }
        if let Some(error) = boot_error {
            let description = t(
                cx,
                git::APP_BOOT_ERROR_ERROR,
                &[("error", Arg::from(error.as_str()))],
            );
            let retry = press(cx, |this, _, cx| {
                this.init(cx);
                this.session.update(cx, |s, cx| s.open(cx));
            });
            let failed = QueryState::Failed {
                message: description.into(),
                retry: Some(Rc::new(retry)),
            };
            root = root.child(
                query_state(QueryVariant::Pane, failed, cx)
                    .error_testid("boot-error")
                    .retry_testid("boot-retry")
                    .element(),
            );
        } else if let Some(status) = &self.unusable {
            root = root.child(self.unusable_panel(status, cx));
        } else if let Some(error) = &pick_error {
            root = root.child(self.no_repository(Some(error), cx));
        } else if let Some(opened) = blocked {
            root = root.child(self.blocked_panel(&opened, cx));
        } else if ready {
            if let Some(head) = self.head_bar(cx) {
                root = root.child(head);
            }
            root = root.child(self.toolbar(cx));
            if self.view.search_open {
                root = root.child(self.search_box.clone());
            }
            root = match unborn {
                Some(branch) => root.child(self.empty_repository(&branch, cx)),
                None => root.child(self.body(window, cx)),
            };
        }
        if let Some((dialog, _)) = &self.settings_dialog {
            root = root.child(dialog.clone());
        }
        if let Some((dialog, _)) = &self.stash_dialog {
            root = root.child(dialog.clone());
        }
        if let Some((dialog, _)) = &self.name_dialog {
            root = root.child(dialog.clone());
        }
        if let Some((dialog, _)) = &self.worktree_dialog {
            root = root.child(dialog.clone());
        }
        if let Some(prompt) = self.prompt(window, cx) {
            root = root.child(prompt);
        }
        self.sync_dialog_layer(window, cx);
        mark("repo-graph-host", root)
    }
}

impl RepoGraphView {
    pub(crate) fn repo_record(&self, cx: &App) -> Option<kira_wire::model::CodeRepo> {
        self.repos.read(cx).record(&self.code_repo_id).cloned()
    }

    /// Reads the folder list once for the panel shown now, as the web's does on mount.
    pub(crate) fn read_folders_once(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.folders_read, true) {
            self.read_folders(cx);
        }
    }

    /// A failure shows on the panel only while it has no folder to offer.
    pub(crate) fn read_folders(&mut self, cx: &mut Context<Self>) {
        self.folders.run_latest(
            cx,
            |this: &mut Self| &mut this.folders,
            |cx| kira_query::client::call(bridge::CODE_WORKSPACE_SERVICE_LIST_REPOS, [], cx).wait(),
            |list, this, cx| {
                if let Some(repo) = list.into_iter().find(|r| r.id == this.code_repo_id) {
                    this.repos.update(cx, |repos, cx| {
                        repos.upsert(repo);
                        cx.notify();
                    });
                }
            },
        );
    }
}
