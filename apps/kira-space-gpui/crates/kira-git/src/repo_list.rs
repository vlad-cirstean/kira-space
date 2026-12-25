//! The Git module's side panel: the code repositories, opened by a click or Enter.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Subscription, Task,
    WeakEntity, Window, WindowId, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::announce::announce;
use kira_core::behaviour::query::Needle;
use kira_core::dialogs::context_menu::defer_shortcut;
use kira_core::log;
use kira_core::mode::ModeStore;
use kira_core::persisted::Persisted;
use kira_core::repos::CodeRepos;
use kira_core::repos::{remove_repo_question, set_repo_color};
use kira_core::shortcuts::{Shortcut, ShortcutId};
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::terminals::TerminalStore;
use kira_core::text::t;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_core::view::overlays::{self, OverlayRegistry};
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_core::view::toasts::toast_error;
use kira_core::view::tree_panel::{TreePanel, tree_scope};
use kira_core::workspace::{WorkspaceStore, repo_id_of_workspace};
use kira_git_state::client::GitWindow;
use kira_git_state::repo_heads::RepoHeads;
use kira_git_state::worktree::worktree_label;
use kira_git_state::worktrees::Worktrees;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::forms::{InlineEdit, search_field};
use kira_ui::list::{ListHandle, ListRow};
use kira_ui::mark::mark;
use kira_ui::overlay::text_prompt;
use kira_ui::tokens::lengths;
use kira_wire::bridge::{
    ADE_TASK_SERVICE_REPOS, CODE_WORKSPACE_SERVICE_IMPORT_REPO, CODE_WORKSPACE_SERVICE_LIST_REPOS,
    CODE_WORKSPACE_SERVICE_REMOVE_REPO, CODE_WORKSPACE_SERVICE_RENAME_REPO,
    CODE_WORKSPACE_SERVICE_SET_REPO_HIDDEN, CodeWorkspaceIdArgs, CodeWorkspaceImportArgs,
    CodeWorkspaceRenameArgs, CodeWorkspaceSetHiddenArgs,
};
use kira_wire::model::CodeRepo;

use crate::repo_rows::{Item, View, repo_row, state_row, worktree_row};
use crate::review::{Place, ReviewRequests, ReviewView};

/// Which of the two tabs is shown, as the web stores it.
const PANEL_TAB_KEY: &str = "kira.git.panelTab";
const REVIEW_TAB: &str = "review";

mod menu;

/// A repository whose worktrees show under its row.
struct Expanded {
    worktrees: Entity<Worktrees>,
    _hold: kira_git_state::client::RepoHold,
    /// Why the repository did not open, or the last switch failed.
    failure: Option<String>,
    _observed: Subscription,
    _opening: Task<()>,
}

pub(crate) struct RepoList {
    repos: Entity<CodeRepos>,
    workspace: Entity<WorkspaceStore>,
    tabs: Entity<TabsStore>,
    heads: Entity<RepoHeads>,
    window_key: String,
    mode: Entity<ModeStore>,
    expanded: HashMap<String, Expanded>,
    open_before: Vec<String>,
    /// The rows of the last draw, by index.
    items: Rc<Vec<Item>>,
    renaming: Option<(String, Option<Entity<InlineEdit>>)>,
    /// The worktree record being renamed, and the prompt's input.
    naming: Option<(String, Entity<InputState>)>,
    layers: HostLayers,
    slot: LayerSlot,
    list: ListHandle,
    search: Entity<InputState>,
    /// The Review tab is the one shown.
    reviewing: bool,
    reviews: HashMap<String, Entity<ReviewView>>,
    searching: bool,
    show_hidden: bool,
    active: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl RepoList {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let repos = Shared::<CodeRepos>::get(cx);
        let workspace = win.stores.workspace.clone();
        let heads = cx.new(|cx| RepoHeads::new(&win.key, cx));
        let search = cx.new(|cx| InputState::new(window, cx));
        let terminals = TerminalStore::shared(cx);
        let subscriptions = vec![
            cx.observe(&repos, |this: &mut Self, repos, cx| {
                this.expanded
                    .retain(|id, _| repos.read(cx).record(id).is_some());
                this.list_heads(cx);
                this.hold_open(cx);
                cx.notify();
            }),
            cx.observe(&workspace, |this: &mut Self, _, cx| {
                this.drop_closed(cx);
                this.hold_open(cx);
                this.follow_active(cx);
                cx.notify();
            }),
            cx.observe(&heads, |_, _, cx| cx.notify()),
            cx.observe_global::<ReviewRequests>(|_, cx| cx.notify()),
            cx.observe(&terminals, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            repos,
            workspace,
            tabs: win.stores.tabs.clone(),
            heads,
            window_key: win.key.clone(),
            mode: win.stores.mode.clone(),
            expanded: HashMap::new(),
            open_before: Vec::new(),
            items: Rc::default(),
            renaming: None,
            naming: None,
            layers: HostLayers::of(window, cx),
            slot: LayerSlot::default(),
            list: ListHandle::new(),
            search,
            reviewing: Persisted::read::<String>(PANEL_TAB_KEY, cx).as_deref() == Some(REVIEW_TAB),
            reviews: HashMap::new(),
            searching: false,
            show_hidden: false,
            active: None,
            _subscriptions: subscriptions,
        };
        this.list_heads(cx);
        this.hold_open(cx);
        this.follow_active(cx);
        this
    }

    fn list_heads(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos.read(cx);
        if repos.listed().is_none() {
            return;
        }
        let known: Vec<String> = repos.records.iter().map(|r| r.id.clone()).collect();
        let listed = repos
            .records
            .iter()
            .filter(|r| self.show_hidden || !r.hidden)
            .map(|r| r.id.clone())
            .collect();
        self.heads
            .update(cx, |heads, cx| heads.set_repos(&known, listed, cx));
    }

    fn hold_open(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos.read(cx);
        let open: Vec<(String, String)> = self
            .workspace
            .read(cx)
            .open_repos()
            .iter()
            .filter_map(|id| Some((id.clone(), repos.record(id)?.root.clone())))
            .collect();
        self.heads.update(cx, |heads, cx| heads.set_open(&open, cx));
    }

    /// The roving row follows a workspace switched from elsewhere.
    fn follow_active(&mut self, cx: &mut Context<Self>) {
        let active = repo_id_of_workspace(self.workspace.read(cx).active()).map(str::to_owned);
        if active != self.active {
            if let Some(id) = &active {
                self.list.set_active(id.clone());
            }
            self.active = active;
        }
    }

    /// The top-level repositories, the hidden ones on request.
    fn shown(&self, cx: &App) -> Vec<CodeRepo> {
        let needle = Needle::new(&self.search.read(cx).value());
        let repos = self.repos.read(cx);
        repos
            .records
            .iter()
            .filter(|r| !repos.is_nested(&r.id))
            .filter(|r| self.show_hidden || !r.hidden)
            .filter(|r| !self.searching || needle.matches(&r.name))
            .cloned()
            .collect()
    }

    fn has_hidden(&self, cx: &App) -> bool {
        let repos = self.repos.read(cx);
        repos
            .records
            .iter()
            .any(|r| r.hidden && !repos.is_nested(&r.id))
    }

    fn drop_closed(&mut self, cx: &App) {
        let open = self.workspace.read(cx).open_repos().to_vec();
        for id in self.open_before.iter().filter(|id| !open.contains(id)) {
            self.expanded.remove(id);
            self.reviews.remove(id);
        }
        self.open_before = open;
    }

    fn set_expanded(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        cx.notify();
        if !open {
            self.expanded.remove(id);
            return;
        }
        let record = self.repos.read(cx).record(id);
        let Some((root, repo_id)) = record.map(|r| (r.root.clone(), r.repo_id.clone())) else {
            return;
        };
        if self.expanded.contains_key(id) {
            return;
        }
        let window = GitWindow::of(&self.window_key, cx);
        let worktrees = cx.new(|cx| Worktrees::new(window.clone(), cx));
        let hold = window.update(cx, |window, cx| window.hold(&root, cx));
        let opened = hold.opened();
        let key = id.to_owned();
        let opening = cx.spawn(async move |this, cx| {
            let Some(opened) = opened.await else {
                return;
            };
            this.update(cx, |this, cx| {
                let Some(entry) = this.expanded.get_mut(&key) else {
                    return;
                };
                // The record's id names the repository, whatever the open reported.
                match &opened {
                    Ok(_) => entry
                        .worktrees
                        .update(cx, |list, cx| list.set_repo_id(Some(repo_id), cx)),
                    Err(error) => entry.failure = Some(error_text(error)),
                }
                cx.notify();
            })
            .ok();
        });
        let observed = cx.observe(&worktrees, |_, _, cx| cx.notify());
        self.expanded.insert(
            id.to_owned(),
            Expanded {
                worktrees,
                _hold: hold,
                failure: None,
                _observed: observed,
                _opening: opening,
            },
        );
    }

    /// Open itself, or through one of its worktrees.
    fn is_open(&self, id: &str, cx: &App) -> bool {
        let repos = self.repos.read(cx);
        self.workspace
            .read(cx)
            .open_repos()
            .iter()
            .any(|open| open == id || repos.parent_of(open) == Some(id))
    }

    fn open_repo(&mut self, id: &str, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |w, cx| w.open_repo_workspace(id, cx));
    }

    fn activate(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.item(key).cloned() {
            Some(Item::Repo(id)) => self.open_repo(&id, cx),
            Some(Item::Worktree { repo, path, main }) => self.switch_to(repo, path, main, cx),
            _ => {}
        }
    }

    fn item(&self, key: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.key() == key)
    }

    /// A worktree is its own workspace: the record is imported on first use.
    fn switch_to(&mut self, parent: String, path: String, main: bool, cx: &mut Context<Self>) {
        if let Some(entry) = self.expanded.get_mut(&parent) {
            entry.failure = None;
        }
        if let Some(id) = self
            .repos
            .read(cx)
            .record_for_path(&path)
            .map(|r| r.id.clone())
        {
            self.open_repo(&id, cx);
            return;
        }
        let args = CodeWorkspaceImportArgs { path: path.clone() };
        let call = client::call(CODE_WORKSPACE_SERVICE_IMPORT_REPO, (args,), cx);
        cx.spawn(async move |this, cx| {
            let mut imported = call.wait().await;
            // Another window imported this root since the lookup: take its record.
            if matches!(&imported, Err(kira_query::client::CallError::Remote(e)) if e.code == "E_ALREADY_IMPORTED")
            {
                let listed =
                    cx.update(|cx| client::call(CODE_WORKSPACE_SERVICE_LIST_REPOS, [], cx));
                if let Ok(repos) = listed.wait().await {
                    let mut found = CodeRepos::default();
                    repos.into_iter().for_each(|repo| found.upsert(repo));
                    if let Some(repo) = found.record_for_path(&path) {
                        imported = Ok(repo.clone());
                    }
                }
            }
            this.update(cx, |this, cx| match imported {
                Ok(repo) => {
                    let id = repo.id.clone();
                    this.repos.update(cx, |repos, cx| {
                        if !main {
                            repos.note_parent(id.clone(), parent.clone());
                        }
                        repos.upsert(repo);
                        cx.notify();
                    });
                    this.open_repo(&id, cx);
                }
                Err(error) => {
                    if let Some(entry) = this.expanded.get_mut(&parent) {
                        entry.failure = Some(error_text(&error));
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn prompt_name(
        &mut self,
        id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        self.naming = Some((id, input));
        cx.notify();
    }

    fn rename(
        &mut self,
        id: String,
        name: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), SharedString>> {
        let args = CodeWorkspaceRenameArgs {
            id,
            name: name.trim().to_owned(),
        };
        let call = client::call(CODE_WORKSPACE_SERVICE_RENAME_REPO, (args,), cx);
        cx.spawn(async move |this, cx| {
            let repo = call
                .wait()
                .await
                .map_err(|error| SharedString::from(error_text(&error)))?;
            this.update(cx, |this, cx| {
                this.renaming = None;
                this.repos.update(cx, |repos, cx| {
                    repos.upsert(repo);
                    cx.notify();
                });
            })
            .ok();
            Ok(())
        })
    }

    fn set_color(&mut self, id: String, color: &str, cx: &mut Context<Self>) {
        let call = set_repo_color(id, color, cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| match result {
                Ok(repo) => this.repos.update(cx, |repos, cx| {
                    repos.upsert(repo);
                    cx.notify();
                }),
                Err(error) => log::warn("git", "cannot set repo colour", Some(&error)),
            })
            .ok();
        })
        .detach();
    }

    /// Hiding also closes the repository's workspace.
    fn set_hidden(&mut self, id: String, hidden: bool, cx: &mut Context<Self>) {
        let args = CodeWorkspaceSetHiddenArgs { id, hidden };
        let call = client::call(CODE_WORKSPACE_SERVICE_SET_REPO_HIDDEN, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| match result {
                Ok(repo) => {
                    let id = repo.id.clone();
                    this.repos.update(cx, |repos, cx| {
                        repos.upsert(repo);
                        cx.notify();
                    });
                    if hidden {
                        this.workspace
                            .update(cx, |w, cx| w.close_repo_workspace(&id, cx));
                    }
                }
                Err(error) => log::warn("git", "cannot change repo visibility", Some(&error)),
            })
            .ok();
        })
        .detach();
    }

    /// Asks first; the folder that imported the repository is named, as a rescan brings it back.
    fn confirm_remove(
        &mut self,
        id: String,
        name: String,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let Some(overlays) = OverlayRegistry::of(window, cx) else {
            return;
        };
        let call = client::call(ADE_TASK_SERVICE_REPOS, [], cx);
        cx.spawn(async move |this, cx| {
            // An unreadable config only drops the folder from the wording.
            let folder = call.wait().await.ok().and_then(|found| {
                found
                    .repos
                    .into_iter()
                    .find(|repo| repo.code_repo_id == id)
                    .map(|repo| repo.source)
                    .filter(|source| !source.is_empty() && source != "added")
            });
            this.update(cx, |_, cx| {
                let view = cx.weak_entity();
                let mut question = remove_repo_question(name, folder, cx);
                question.run = Some(Box::new(move |cx| remove(view, id, cx)));
                overlays
                    .confirm
                    .update(cx, |dialog, cx| dialog.ask(question, |_, _| {}, cx));
            })
            .ok();
        })
        .detach();
    }

    fn header(&self, cx: &mut Context<Self>) -> gpui::Div {
        let view = cx.weak_entity();
        let tabs = [
            (
                false,
                "git-panel-tab-repos",
                common::MODULE_REPOSITORIES_LABEL,
            ),
            (true, "git-panel-tab-review", common::REVIEW_LABEL),
        ]
        .map(|(review, testid, label)| {
            action_button(testid)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .label(t(cx, label, &[]))
                .pressed(self.reviewing == review)
                .on_press(press(view.clone(), move |this, _, cx| {
                    this.set_reviewing(review, cx);
                }))
        });
        let search_label = if self.searching {
            common::ACTION_HIDE_SEARCH_LABEL
        } else {
            common::ACTION_SEARCH_LABEL
        };
        let search = action_button("toggle-search")
            .size(ButtonSize::KiraIcon)
            .icon("search")
            .name(t(cx, search_label, &[]))
            .pressed(self.searching)
            .on_press(press(view.clone(), |this, window, cx| {
                if this.reviewing {
                    let shown = this.active.as_ref().and_then(|id| this.reviews.get(id));
                    if let Some(review) = shown.cloned() {
                        review.update(cx, |review, cx| review.toggle_filter(window, cx));
                    }
                    return;
                }
                this.searching = !this.searching;
                this.search.update(cx, |search, cx| {
                    search.set_value("", window, cx);
                    if this.searching {
                        search.focus(window, cx);
                    }
                });
            }));
        let mut header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_2))
            .children(tabs)
            .child(div().flex_1());
        header = header.child(search);
        if self.reviewing {
            return header;
        }
        if self.show_hidden || self.has_hidden(cx) {
            let label = if self.show_hidden {
                space::REPO_PANEL_HIDE_HIDDEN_TOOLTIP
            } else {
                space::REPO_PANEL_SHOW_HIDDEN_TOOLTIP
            };
            header = header.child(
                action_button("repos-show-hidden")
                    .size(ButtonSize::KiraIcon)
                    .icon(if self.show_hidden {
                        "eye"
                    } else {
                        "eye-closed"
                    })
                    .name(t(cx, label, &[]))
                    .pressed(self.show_hidden)
                    .on_press(press(view, |this, _, cx| {
                        this.show_hidden = !this.show_hidden;
                        this.list_heads(cx);
                    })),
            );
        }
        header
    }

    /// Each repository, its worktrees under it, and what a list still has to say.
    fn build(&self, shown: &[CodeRepo], cx: &App) -> (Vec<Item>, Vec<ListRow>) {
        let mut items = Vec::new();
        let mut rows = Vec::new();
        for repo in shown {
            let expanded = self.expanded.get(&repo.id);
            let item = Item::Repo(repo.id.clone());
            let mut row = ListRow::new(item.key(), "repo-row");
            row.label = Some(repo.name.clone().into());
            row.has_children = true;
            row.expanded = expanded.is_some();
            items.push(item);
            rows.push(row);
            let Some(expanded) = expanded else { continue };
            let list = expanded.worktrees.read(cx);
            for entry in list.entries() {
                let item = Item::Worktree {
                    repo: repo.id.clone(),
                    path: entry.path.clone(),
                    main: entry.is_main,
                };
                let mut row = ListRow::new(item.key(), "repo-worktree-row");
                row.label = Some(worktree_label(entry).into());
                row.depth = 1;
                items.push(item);
                rows.push(row);
            }
            let failure = expanded
                .failure
                .clone()
                .or_else(|| list.error().map(str::to_owned));
            let state = match failure {
                Some(error) => Some(("repo-worktree-error", error)),
                None if !list.entries().is_empty() => None,
                None if list.is_loading() => Some((
                    "repo-worktree-loading",
                    t(cx, common::STATE_LOADING_LOADING, &[]),
                )),
                None => Some((
                    "repo-worktree-empty",
                    t(cx, space::REPO_PANEL_NO_WORKTREES_EMPTY, &[]),
                )),
            };
            if let Some((testid, message)) = state {
                let item = Item::State {
                    repo: repo.id.clone(),
                    testid,
                    message,
                };
                let mut row = ListRow::new(item.key(), testid);
                row.depth = 1;
                row.disabled = true;
                items.push(item);
                rows.push(row);
            }
        }
        (items, rows)
    }

    fn rows(&mut self, shown: Vec<CodeRepo>, cx: &mut Context<Self>) -> impl IntoElement {
        let (items, rows) = self.build(&shown, cx);
        self.items = Rc::new(items);
        let items = self.items.clone();
        let repos: HashMap<String, CodeRepo> =
            shown.into_iter().map(|r| (r.id.clone(), r)).collect();
        let view = View {
            list: self.list.clone(),
            panel: cx.weak_entity(),
            repos: self.repos.clone(),
            workspace: self.workspace.clone(),
            heads: self.heads.clone(),
            renaming: self.renaming.clone(),
        };
        let expanded: Vec<(String, Entity<Worktrees>)> = self
            .expanded
            .iter()
            .map(|(id, e)| (id.clone(), e.worktrees.clone()))
            .collect();
        tree_scope(
            "repo-list",
            rows,
            move |at, _, cx| match &items[at.index] {
                Item::Repo(id) => repo_row(
                    &view,
                    &repos[id],
                    expanded.iter().any(|(e, _)| e == id),
                    at.active,
                    cx,
                ),
                Item::Worktree { repo, path, .. } => {
                    let entry = expanded
                        .iter()
                        .find(|(id, _)| id == repo)
                        .and_then(|(_, list)| {
                            list.read(cx)
                                .entries()
                                .iter()
                                .find(|e| &e.path == path)
                                .cloned()
                        });
                    worktree_row(&view, &repos[repo], entry, at.active, cx)
                }
                Item::State {
                    testid, message, ..
                } => state_row(testid, message).into_any_element(),
            },
            self,
            cx,
        )
    }

    pub(crate) fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        let open = !self.expanded.contains_key(id);
        self.set_expanded(id, open, cx);
    }
}

impl TreePanel for RepoList {
    const REORDERS: bool = true;
    const DRAG_ONLY: bool = true;

    fn list(&self) -> &ListHandle {
        &self.list
    }

    fn key_at(&self, index: usize) -> Option<SharedString> {
        self.items.get(index).map(|item| item.key())
    }

    fn select(&mut self, key: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.activate(key, cx);
    }

    fn open(&mut self, key: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.activate(key, cx);
    }

    fn set_open(&mut self, key: &str, open: bool, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Item::Repo(id)) = self.item(key).cloned() {
            self.set_expanded(&id, open, cx);
        }
    }

    fn row_menu(
        &mut self,
        key: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.items_of(key, window.window_handle().window_id(), cx);
        if !items.is_empty() {
            overlays::open_menu(window, at, items, cx);
        }
    }

    fn background_menu(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) {}

    fn chord(&mut self, chord: &Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.list.active() else {
            cx.propagate();
            return;
        };
        let id = chord.id;
        if id == ShortcutId::TreeCopyName {
            let name = match self.item(&key) {
                Some(Item::Repo(repo)) => self.repos.read(cx).record(repo).map(|r| r.name.clone()),
                Some(Item::Worktree { repo, path, .. }) => self.expanded.get(repo).and_then(|e| {
                    let entries = e.worktrees.read(cx).entries();
                    entries.iter().find(|w| &w.path == path).map(worktree_label)
                }),
                _ => None,
            };
            if let Some(name) = name {
                cx.write_to_clipboard(ClipboardItem::new_string(name));
                announce(t(cx, common::COPY_COPIED_ANNOUNCE, &[]), cx);
            }
            return;
        }
        let items = self.items_of(&key, window.window_handle().window_id(), cx);
        defer_shortcut(items, id, cx);
    }

    /// Drag reorders the top-level repositories; a search shows a subset, so it pauses.
    fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let repo_of = |at: usize| self.items.get(at).map(|item| item.repo().to_owned());
        if self.searching || !matches!(self.items.get(from), Some(Item::Repo(_))) {
            return;
        }
        if let (Some(from), Some(to)) = (repo_of(from), repo_of(to))
            && from != to
        {
            self.repos
                .update(cx, |repos, cx| repos.reorder(&from, &to, cx));
        }
    }
}

/// The side panel's centred "nothing here" view.
fn panel_empty(hint: Message, cx: &App) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .child(
            empty_state(t(cx, hint, &[]))
                .icon("source-control")
                .fill(true),
        )
        .into_any_element()
}

fn remove(view: WeakEntity<RepoList>, id: String, cx: &mut App) -> Task<Result<(), String>> {
    let args = CodeWorkspaceIdArgs { id: id.clone() };
    let call = client::call(CODE_WORKSPACE_SERVICE_REMOVE_REPO, (args,), cx);
    cx.spawn(async move |cx| {
        call.wait().await.map_err(|error| error_text(&error))?;
        view.update(cx, |this, cx| {
            this.workspace
                .update(cx, |w, cx| w.close_repo_workspace(&id, cx));
            this.repos.update(cx, |repos, cx| {
                repos.remove(&id);
                cx.notify();
            });
        })
        .ok();
        Ok(())
    })
}

/// A button's handler over the list, which redraws after it.
fn press(
    view: WeakEntity<RepoList>,
    f: impl Fn(&mut RepoList, &mut Window, &mut Context<RepoList>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        view.update(cx, |this, cx| {
            f(this, window, cx);
            cx.notify();
        })
        .ok();
    }
}

impl PanelSearch for RepoList {
    fn search_input(&self) -> &Entity<InputState> {
        &self.search
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        if self.repos.read(cx).records.is_empty() {
            return false;
        }
        self.searching = true;
        true
    }
}

impl Render for RepoList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.edit_name(window, cx);
        self.layers
            .sync(&mut self.slot, self.naming.is_some(), window, cx);
        self.take_review(window, cx);
        let content = if self.reviewing {
            self.review_tab(window, cx)
        } else {
            self.content(cx)
        };
        let prompt = self.name_prompt(cx);
        panel_search(div().size_full(), cx)
            .child(content)
            .children(prompt)
    }
}

impl RepoList {
    /// The review of the open repository, made on first show.
    fn review_of(
        &mut self,
        code_repo_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<ReviewView>> {
        if let Some(view) = self.reviews.get(code_repo_id) {
            return Some(view.clone());
        }
        let record = self.repos.read(cx).record(code_repo_id)?;
        let (root, git_id) = (record.root.clone(), record.repo_id.clone());
        let (key, tabs) = (self.window_key.clone(), self.tabs.clone());
        let view = cx.new(|cx| {
            let place = Place {
                window_key: &key,
                code_repo_id,
                known_repo_id: &git_id,
                root: &root,
            };
            ReviewView::new(place, tabs, None, window, cx)
        });
        self.reviews.insert(code_repo_id.to_owned(), view.clone());
        Some(view)
    }

    fn set_reviewing(&mut self, reviewing: bool, cx: &mut Context<Self>) {
        self.reviewing = reviewing;
        let tab = if reviewing { REVIEW_TAB } else { "repos" };
        if let Err(error) = Persisted::write(PANEL_TAB_KEY, &tab, cx) {
            log::warn("git", "saving the panel tab failed", Some(&error));
        }
        cx.notify();
    }

    fn take_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((code_repo_id, branch)) = ReviewRequests::take(&self.window_key, cx) else {
            return;
        };
        if let Some(view) = self.review_of(&code_repo_id, window, cx) {
            self.set_reviewing(true, cx);
            view.update(cx, |view, cx| view.request(branch, cx));
        }
    }

    fn review_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let view = self
            .active
            .clone()
            .and_then(|id| self.review_of(&id, window, cx));
        let header = self.header(cx);
        let body = if self.repos.read(cx).records.is_empty() {
            panel_empty(space::REPO_PANEL_IMPORT_PROMPT_EMPTY_HINT, cx)
        } else {
            view.map_or_else(
                || panel_empty(space::REPO_NO_REPO_OPEN_EMPTY, cx),
                IntoElement::into_any_element,
            )
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
    }

    /// Opens the field of a pending rename; the menu that asked for it has closed by now.
    fn edit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, None)) = &self.renaming else {
            return;
        };
        let id = id.clone();
        let Some(name) = self.repos.read(cx).record(&id).map(|r| r.name.clone()) else {
            self.renaming = None;
            return;
        };
        let (commits, cancels, repo) = (cx.weak_entity(), cx.weak_entity(), id.clone());
        let label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let editor = cx.new(|cx| {
            InlineEdit::new(
                "repo-rename-input",
                label,
                &name,
                move |name, _, cx| {
                    let (repo, name) = (repo.clone(), name.to_owned());
                    commits
                        .update(cx, |this, cx| this.rename(repo, name, cx))
                        .unwrap_or_else(|_| Task::ready(Ok(())))
                },
                move |_, cx| {
                    cancels
                        .update(cx, |this, cx| {
                            this.renaming = None;
                            cx.notify();
                        })
                        .ok();
                },
                window,
                cx,
            )
        });
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        self.renaming = Some((id, Some(editor)));
    }

    fn name_prompt(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (id, input) = self.naming.clone()?;
        let (submit, close) = (cx.weak_entity(), cx.weak_entity());
        let top = self.layers.is_top(&self.slot, cx);
        let value = input.clone();
        Some(
            text_prompt(
                t(cx, space::REPO_PANEL_RENAME_TITLE, &[]),
                &input,
                t(cx, common::ACTION_CANCEL_LABEL, &[]),
                t(cx, common::ACTION_SAVE_LABEL, &[]),
                t(cx, common::ACTION_CLOSE_LABEL, &[]),
            )
            .top(top)
            .on_submit(move |window, cx| {
                let window_id = window.window_handle().window_id();
                let name = value.read(cx).value().to_string();
                let id = id.clone();
                submit
                    .update(cx, |this, cx| {
                        this.naming = None;
                        if !name.trim().is_empty() {
                            let renaming = this.rename(id, name, cx);
                            // The prompt is gone by the time a refusal answers.
                            cx.spawn(async move |_, cx| {
                                let Err(error) = renaming.await else { return };
                                cx.update(|cx| toast_error(window_id, error, cx));
                            })
                            .detach();
                        }
                        cx.notify();
                    })
                    .ok();
            })
            .on_close(move |_, cx| {
                close
                    .update(cx, |this, cx| {
                        this.naming = None;
                        cx.notify();
                    })
                    .ok();
            })
            .into_any_element(),
        )
    }

    fn content(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let shown = self.shown(cx);
        let records = self.repos.read(cx).records.is_empty();
        let mut panel = div()
            .flex()
            .flex_col()
            .size_full()
            .text_size(px(lengths::FONT_SIZE))
            .child(self.header(cx));
        if records {
            return panel.child(panel_empty(space::REPO_PANEL_IMPORT_PROMPT_EMPTY_HINT, cx));
        }
        if self.searching {
            panel = panel.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
                "tree-search",
                &self.search,
                t(cx, common::ACTION_SEARCH_LABEL, &[]),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            )));
        }
        // Every repository hidden: empty by choice, not for lack of imports.
        if shown.is_empty() && !self.searching && self.has_hidden(cx) {
            return panel.child(
                empty_state(t(cx, space::REPO_PANEL_ALL_HIDDEN_TITLE, &[]))
                    .icon("eye-closed")
                    .description(t(cx, space::REPO_PANEL_ALL_HIDDEN_DESCRIPTION, &[]))
                    .testid("repos-all-hidden"),
            );
        }
        let label = t(cx, common::MODULE_REPOSITORIES_LABEL, &[]);
        panel.child(
            div().flex_1().min_h_0().child(
                mark(
                    "repo-section",
                    div().size_full().child(self.rows(shown, cx)),
                )
                .data("name", label),
            ),
        )
    }
}
