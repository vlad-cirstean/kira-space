//! The review window of one branch: header, the files to read, this window's diff tabs and the
//! agent.

mod actions;
mod agent;
mod header;
mod panes;
mod removed;
mod route;
mod send_bar;
mod submit;
pub(crate) mod sync;
mod working;

use gpui_component::v_flex;
use kira_review::review::{WindowReview, clear_window_review, set_window_review};
use kira_ui::controls::{InlineKind, clipped_tip, inline_state};
use kira_ui::mark::text;
use kira_ui::scale::HEADER_PICKER_MAX_W;
use std::rc::Rc;

use crate::queries;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window, div, px,
};
use kira_ade_state::repos::repo_label;
use kira_core::repos::CodeRepos;
use kira_core::shortcuts::Scope as KeyScope;
use kira_core::slices::{SliceWindow, Slices};
use kira_core::stores::Shared;
use kira_core::tabs::kinds::REPO_DIFF;
use kira_core::tabs::state::RepoDiffState;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::tab_views::TabViews;
use kira_core::view::tabs::TabStripView;
use kira_core::work::review_pane::{FileOrigin, ReviewPane, ReviewPaneRef, ReviewPaneSlot};
use kira_git_state::client::GitWindow;
use kira_git_state::review_removed::{self, ReviewRemoved};
use kira_git_state::review_request::{self, ReviewRequest};
use kira_query::client;
use kira_query::hub;
use kira_query::key::Prefix;
use kira_query::query::{Answer as _, Query};

use kira_wire::adewire::{Board, ReposResult, ReviewWindowTarget};
use kira_wire::bridge::ADE_TASK_SERVICE_REVIEW_WINDOW_TARGET;
use kira_wire::channels::ADETASK_BOARD;

/// A failed action's message, cut to one short line.
fn error_line(error: &str) -> Div {
    let words = div().min_w_0().truncate().child(text(error.to_owned()));
    div()
        .max_w(px(HEADER_PICKER_MAX_W))
        .min_w_0()
        .child(inline_state(InlineKind::Error).flush().child(words))
}

/// [`error_line`] that offers the whole message on hover while cut.
fn tipped_error_line(id: &'static str, error: &str) -> Div {
    let words = div().min_w_0().child(clipped_tip(id, error.to_owned()));
    div()
        .max_w(px(HEADER_PICKER_MAX_W))
        .min_w_0()
        .child(inline_state(InlineKind::Error).flush().child(words))
}

/// The left pane and the tab strip of one target.
struct Body {
    target: ReviewWindowTarget,
    pane: Rc<dyn ReviewPane>,
    strip: Entity<TabStripView>,
    uncommitted: Entity<working::Uncommitted>,
    removed: Entity<removed::Removed>,
    sync: Entity<sync::SyncStrip>,
    actions: Entity<actions::Actions>,
    requests: Entity<ReviewRequest>,
    agent: Entity<agent::AgentPane>,
    send: Entity<send_bar::SendBar>,
    _listed: Subscription,
    _marked: [Subscription; 3],
    _synced: Subscription,
}

pub(crate) struct ReviewWindow {
    win: SliceWindow,
    target: Option<Query<Option<ReviewWindowTarget>>>,
    board: Option<Query<Board>>,
    repos: Option<Query<ReposResult>>,
    body: Option<Body>,
    tabs: TabViews,
    /// The open diff the list cursor follows.
    active: Option<(FileOrigin, String)>,
    /// Holds the keyboard when the focused diff goes, so the step chords still arrive.
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl ReviewWindow {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let target = queries::review_target(&win.key, cx).ok();
        let board = queries::board(cx).ok();
        let repos = queries::repos(cx).ok();
        let tabs = win.stores.tabs.entity_id();
        let key = win.key.clone();
        cx.on_release(move |_, cx| {
            route::clear(tabs, cx);
            clear_window_review(&key, cx);
        })
        .detach();
        let mut subscriptions = vec![
            cx.observe(&win.stores.tabs, |this, _, cx| this.follow(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active()
                    && let Some(body) = &this.body
                {
                    // A missed watcher event heals when the window comes back.
                    body.pane.refresh(cx);
                    working::Uncommitted::read_again(cx);
                    sync::read_again(cx);
                    let removed = body.removed.read(cx).state();
                    removed.update(cx, |removed, cx| removed.reload(cx));
                    body.requests
                        .update(cx, |requests, cx| requests.reload_if_old(cx));
                }
            }),
        ];
        let focus = cx.focus_handle();
        subscriptions.push(cx.on_focus_lost(window, |this, window, cx| {
            window.focus(&this.focus, cx);
        }));
        subscriptions.extend(target.iter().map(|q| q.observe(cx)));
        subscriptions.extend(board.iter().map(|q| q.observe(cx)));
        subscriptions.push(cx.observe_self(Self::read_board));
        subscriptions.extend(repos.iter().map(|q| q.observe(cx)));
        if let Some(repos) = Shared::<CodeRepos>::try_get(cx) {
            subscriptions.push(cx.observe(&repos, |_, _, cx| cx.notify()));
        }
        // A board push that names the task can move its branch, base or worktree.
        let me = cx.weak_entity();
        subscriptions.push(hub::subscribe(ADETASK_BOARD, cx, move |push, cx| {
            let Ok(event) = push.payload else {
                return;
            };
            me.update(cx, |this, cx| this.board_changed(&event.task_ids, cx))
                .ok();
        }));
        Self {
            win: win.clone(),
            target,
            board,
            repos,
            body: None,
            tabs: TabViews::default(),
            active: None,
            focus,
            _subscriptions: subscriptions,
        }
    }

    fn board_changed(&mut self, task_ids: &[String], cx: &mut Context<Self>) {
        let Some(body) = &self.body else {
            return;
        };
        if task_ids.is_empty() || task_ids.contains(&body.target.task_id) {
            client::invalidate(&Prefix::method(ADE_TASK_SERVICE_REVIEW_WINDOW_TARGET), cx);
        }
    }

    fn read_board(&mut self, cx: &mut Context<Self>) {
        let (Some(body), Some(board)) = (&self.body, &self.board) else {
            return;
        };
        let uncommitted = body.uncommitted.clone();
        let signature = board
            .state(cx)
            .data
            .and_then(|board| uncommitted.read(cx).signature(board));
        if let Some(signature) = signature {
            uncommitted.update(cx, |part, cx| part.board_read(signature, cx));
        }
    }

    fn read_target(&self, cx: &App) -> Option<ReviewWindowTarget> {
        self.target.data(cx).cloned().flatten()
    }

    /// Builds the panes of a new target; a changed one replaces every pane.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.read_target(cx) else {
            return;
        };
        if self
            .body
            .as_ref()
            .is_some_and(|body| same_target(&body.target, &target))
        {
            return;
        }
        let Some(build) = cx.try_global::<ReviewPaneSlot>().map(|slot| slot.0.clone()) else {
            return;
        };
        let root = root_of(&target, cx);
        let stores = self.win.stores.clone();
        stores.workspace.update(cx, |workspace, cx| {
            workspace.open_review_workspace(&target.code_repo_id, cx);
        });
        let pane = build(
            ReviewPaneRef {
                window_key: self.win.key.clone(),
                code_repo_id: target.code_repo_id.clone(),
                git_repo_id: target.git_repo_id.clone(),
                root: root.clone(),
                branch: target.branch.clone(),
                base: target.base.clone(),
                tabs: stores.tabs.clone(),
            },
            window,
            cx,
        );
        let Some(menu) = OverlayRegistry::of(window.window_handle().window_id(), cx)
            .map(|overlays| overlays.menu)
        else {
            return;
        };
        let strip =
            cx.new(|cx| TabStripView::new(stores.tabs, stores.workspace, menu, cx).without_add());
        let me = cx.weak_entity();
        let listed = pane.on_change(
            Box::new(move |cx| {
                me.update(cx, |this, cx| {
                    this.reveal(cx);
                    cx.notify();
                })
                .ok();
            }),
            cx,
        );
        let handle = window.window_handle();
        let uncommitted = cx.new(|cx| {
            working::Uncommitted::new(
                target.clone(),
                pane.clone(),
                self.win.stores.tabs.clone(),
                handle,
                cx,
            )
        });
        let send = cx.new(|cx| send_bar::SendBar::new(target.clone(), pane.clone(), cx));
        let asked_root = root.clone();
        let removed = self.removed(&target, root, cx);
        let requests = {
            let window = GitWindow::of(&self.win.key, cx);
            let asked = review_request::Target {
                root: asked_root,
                repo_id: target.git_repo_id.clone(),
                branch: target.branch.clone(),
                number: target.change_request,
            };
            cx.new(|cx| ReviewRequest::new(window, asked, cx))
        };
        let reviewed = WindowReview {
            code_repo_id: target.code_repo_id.clone(),
            branch_id: target.branch_id.clone(),
            branch: target.branch.clone(),
            requests: requests.downgrade(),
        };
        set_window_review(&self.win.key, reviewed, cx);
        let marked = [
            cx.observe(&uncommitted, |_, _, cx| cx.notify()),
            cx.observe(&requests, |_, _, cx| cx.notify()),
            // Uncommitted edits move reviewed lines too.
            cx.subscribe(&uncommitted, |this, _, _: &working::Moved, cx| {
                let Some(body) = &this.body else {
                    return;
                };
                let removed = body.removed.read(cx).state();
                removed.update(cx, |removed, cx| removed.reload_soon(cx));
            }),
        ];
        let sync = cx.new(|cx| sync::SyncStrip::new(target.clone(), requests.clone(), cx));
        // The header's base hint reads what the strip holds.
        let synced = cx.observe(&sync, |_, _, cx| cx.notify());
        let actions = {
            let (branch, requests) = (target.branch_id.clone(), requests.clone());
            cx.new(|cx| actions::Actions::new(branch, requests, window, cx))
        };
        route::set(self.win.stores.tabs.entity_id(), &target, cx);
        let board = queries::board(cx).ok();
        let key = self.win.key.clone();
        let agent = cx.new(|cx| agent::AgentPane::new(key, &target, board, window, cx));
        self.tabs = TabViews::default();
        self.body = Some(Body {
            target,
            pane,
            strip,
            uncommitted,
            removed,
            sync,
            actions,
            requests,
            agent,
            send,
            _listed: listed,
            _marked: marked,
            _synced: synced,
        });
        self.read_board(cx);
        self.follow(cx);
    }

    fn removed(
        &self,
        target: &ReviewWindowTarget,
        root: String,
        cx: &mut Context<Self>,
    ) -> Entity<removed::Removed> {
        let window = GitWindow::of(&self.win.key, cx);
        let asked = review_removed::Target {
            root,
            repo_id: target.git_repo_id.clone(),
            branch: target.branch.clone(),
            base: target.base.clone(),
        };
        let state = cx.new(|cx| ReviewRemoved::new(window, asked, cx));
        cx.new(|cx| removed::Removed::new(state, cx))
    }

    /// The list follows the centre: this branch's active diff tab moves the list cursor.
    fn follow(&mut self, cx: &mut Context<Self>) {
        self.active = self.active_diff(cx);
        self.reveal(cx);
        cx.notify();
    }

    fn reveal(&self, cx: &mut Context<Self>) {
        if let (Some(body), Some((origin, path))) = (&self.body, &self.active) {
            body.pane.reveal_file(*origin, path, cx);
        }
    }

    fn active_diff(&self, cx: &App) -> Option<(FileOrigin, String)> {
        let target = &self.body.as_ref()?.target;
        let slot = self.win.stores.workspace.read(cx).visible_workspace(cx);
        let tabs = self.win.stores.tabs.read(cx);
        let tab = tabs.tab(tabs.active_id(&slot)?)?;
        if tab.kind != REPO_DIFF || slot != target.code_repo_id {
            return None;
        }
        let state: RepoDiffState = serde_json::from_value(tab.state.clone()).ok()?;
        let origin = match (state.working, state.review) {
            (Some(working), _) if working.branch_id == target.branch_id => FileOrigin::Working,
            (None, Some(review)) if review.branch == target.branch => FileOrigin::Committed,
            _ => return None,
        };
        Some((origin, tab.path.clone()))
    }

    fn centre_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyView> {
        let slices = cx.try_global::<Slices>()?.clone();
        self.tabs.active(&slices, &self.win, window, cx)
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let body = self.body.as_ref()?;
        let (target, pane, strip) = (body.target.clone(), body.pane.clone(), body.strip.clone());
        let uncommitted = body.uncommitted.clone();
        let (removed, sync, actions) = (
            body.removed.clone(),
            body.sync.clone(),
            body.actions.clone(),
        );
        let agent = body.agent.clone();
        let send = body.send.clone();
        let face = self.face(&target, cx);
        let hue = face.as_ref().map(|(_, hue)| *hue);
        strip.update(cx, |strip, cx| strip.rail(hue, cx));
        let part = uncommitted.read(cx);
        let (refusal, dirty) = (part.refusal(cx), part.file_count());
        let head = header::head_pill(body.requests.read(cx).state(), cx);
        let dialog = actions.read(cx).dialog();
        let header = header::header(
            self,
            &target,
            face,
            dirty,
            header::Parts {
                sync,
                actions,
                head,
            },
            cx,
        );
        let centre = self.centre_view(window, cx);
        let left = panes::Left {
            files: pane.view(),
            banner: refusal,
            below: removed.into(),
        };
        let panes = panes::panes(left, strip.into(), agent.into(), centre, window, cx);
        Some(
            v_flex()
                .size_full()
                .child(header)
                .child(send)
                .child(panes)
                .child(dialog)
                .into_any_element(),
        )
    }

    fn face(&self, target: &ReviewWindowTarget, cx: &App) -> Option<(String, &'static str)> {
        let board = self.board.data(cx)?;
        kira_core::view::hue::task_face(board, &target.task_id, &header::untitled(cx))
    }

    fn repo_label(&self, code_repo_id: &str, cx: &App) -> String {
        let configured = self
            .repos
            .data(cx)
            .and_then(|repos| repo_label(&repos.repos, code_repo_id));
        configured
            .or_else(|| {
                let repos = Shared::<CodeRepos>::try_get(cx)?;
                repos.read(cx).record(code_repo_id).map(|r| r.name.clone())
            })
            .unwrap_or_else(|| code_repo_id.to_owned())
    }
}

/// The repository's root, else the branch's worktree when this machine lists no such record.
fn root_of(target: &ReviewWindowTarget, cx: &App) -> String {
    Shared::<CodeRepos>::try_get(cx)
        .and_then(|repos| {
            let repos = repos.read(cx);
            repos.record(&target.code_repo_id).map(|r| r.root.clone())
        })
        .unwrap_or_else(|| target.worktree.clone())
}

/// Whether two reads name the same review: any other change remounts the panes.
fn same_target(a: &ReviewWindowTarget, b: &ReviewWindowTarget) -> bool {
    a.git_repo_id == b.git_repo_id
        && a.branch == b.branch
        && a.base == b.base
        && a.worktree == b.worktree
        && a.change_request == b.change_request
}

impl Render for ReviewWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        let content = self.content(window, cx);
        // The step chords work from the diff too, which is outside the file list.
        let context = KeyScope::View.key_context().unwrap_or_default();
        let shell = div()
            .key_context(context)
            .track_focus(&self.focus)
            .size_full()
            .children(content);
        kira_ui::mark::mark("ade-review-window", shell)
    }
}
