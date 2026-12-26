//! The files of one branch row: the tree beside the viewer, the name filter and the launchers.

use kira_ui::Space;
use kira_ui::panel::{ToolbarKind, toolbar};
use kira_ui::scale::REVIEW_TREE_MIN_W;
use kira_ui::scale::REVIEW_TREE_W;
use kira_ui::scale::Width;
use kira_ui::spacer;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Axis, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Subscription, Window,
    div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::hosts::{HostList, pane_notice};
use kira_core::log;
use kira_core::persisted::Persisted;
use kira_core::tabs::repo::Reveal;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, git, space};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::{search_field, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{PANE_GAP, SplitPane, pane_frame, split_panes};
use kira_ui::tokens::colours;
use kira_ui::tree::{TreeNode, tree};
use kira_wire::Method;
use kira_wire::adewire::BranchArgs;
use kira_wire::bridge::{
    ADE_TASK_SERVICE_TASK_FILE_OPEN_IN_EDITOR, ADE_TASK_SERVICE_TASK_FILE_REVEAL,
    ADE_TASK_SERVICE_TASK_FILES, ADE_TASK_SERVICE_TASK_FILES_CLOSE,
    ADE_TASK_SERVICE_TASK_FILES_FIND, ADE_TASK_SERVICE_TASK_FILES_LAUNCHERS,
    ADE_TASK_SERVICE_TASK_FILES_STATUS, AdeTaskFileArgs, AdeTaskFileDir, AdeTaskFileStatus,
    AdeTaskFilesDirArgs, AdeTaskFilesFindArgs, AdeTaskLaunchers,
};
use kira_wire::codeworkspace::FileEntry;
use kira_wire::filesearch::{FoundPath, FoundPaths};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::search::{Search, SearchEvent};
use super::tree::{Status, found, listed, sort};
use super::viewer::Viewer;
use crate::review::sync::hinted;

/// Wait after typing in the filter before walking the worktree.
const SEARCH: Duration = Duration::from_millis(150);
const WIDTH_KEY: &str = "kira.ade.files.paneWidth";

fn query<A, R>(method: Method<(A,), R>, args: A, cx: &mut App) -> Option<Query<R>>
where
    A: Serialize + 'static,
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    Key::new(method, &(args,))
        .ok()
        .map(|key| Query::new(&key, Keep::Idle, cx))
}

/// The nodes drawn and the groups open, rebuilt only when what they come from changes.
struct Drawn {
    nodes: Rc<Vec<TreeNode>>,
    open: Vec<SharedString>,
}

pub(super) struct TaskFiles {
    branch_id: String,
    /// The row's worktree; empty when the repository's main one shows.
    worktree: String,
    filter: Entity<InputState>,
    wanted: String,
    debounce: Debounce<Self>,
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    dirs: HashMap<String, (Query<AdeTaskFileDir>, Subscription)>,
    listings: HashMap<String, Vec<FileEntry>>,
    status: Option<Query<AdeTaskFileStatus>>,
    find: Option<(Query<FoundPaths>, Subscription)>,
    /// The filter's last answer, drawn until the next one arrives.
    hits: Vec<FoundPath>,
    host_id: String,
    launchers: Option<Query<AdeTaskLaunchers>>,
    viewer: Entity<Viewer>,
    search: Entity<Search>,
    /// The left side shows the content search, not the tree.
    searching: bool,
    drawn: Option<Drawn>,
    launch_error: SharedString,
    _subscriptions: Vec<Subscription>,
}

impl TaskFiles {
    pub(super) fn new(
        branch_id: String,
        worktree: String,
        host_id: String,
        window_key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let status = query(
            ADE_TASK_SERVICE_TASK_FILES_STATUS,
            BranchArgs {
                branch_id: branch_id.clone(),
            },
            cx,
        );
        let launchers = Key::new(ADE_TASK_SERVICE_TASK_FILES_LAUNCHERS, &[])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let host_task = !host_id.is_empty();
        let viewer = cx.new(|cx| Viewer::new(branch_id.clone(), window_key.clone(), host_task, cx));
        let search = cx.new(|cx| Search::new(branch_id.clone(), window_key, window, cx));
        let mut subscriptions = vec![
            cx.observe(&viewer, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                SearchEvent::Open { path, at } => this.open(path, Some(*at), window, cx),
                SearchEvent::Menu { path, at } => this.menu(path, *at, window, cx),
            }),
            cx.subscribe(&filter, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.debounce.call(cx, |this, cx| this.filtered(cx));
                }
            }),
            cx.observe_window_activation(window, |this: &mut Self, window, cx| {
                if window.is_window_active() {
                    this.read_again(window, cx);
                }
            }),
        ];
        if host_task {
            let hosts = HostList::shared(cx);
            subscriptions.push(cx.observe(&hosts, |_, _, cx| cx.notify()));
        }
        if let Some(status) = &status {
            subscriptions.push(redraw_on(status, cx));
        }
        if let Some(launchers) = &launchers {
            subscriptions.push(launchers.observe(cx));
        }
        // The worktree session lives while the window shows it.
        subscriptions.push(cx.on_release(|this, cx| {
            let args = BranchArgs {
                branch_id: this.branch_id.clone(),
            };
            let call = client::call(ADE_TASK_SERVICE_TASK_FILES_CLOSE, (args,), cx);
            cx.background_executor().spawn(call.wait()).detach();
        }));
        let mut files = Self {
            branch_id,
            worktree,
            filter,
            wanted: String::new(),
            debounce: Debounce::new(SEARCH),
            expanded: HashSet::new(),
            selected: None,
            dirs: HashMap::new(),
            listings: HashMap::new(),
            status,
            find: None,
            hits: Vec::new(),
            host_id,
            launchers,
            viewer,
            search,
            searching: false,
            drawn: None,
            launch_error: SharedString::default(),
            _subscriptions: subscriptions,
        };
        files.list(String::new(), cx);
        files
    }

    /// Reads a folder, held until a refresh finds it collapsed.
    fn list(&mut self, dir: String, cx: &mut Context<Self>) {
        if self.dirs.contains_key(&dir) {
            return;
        }
        let args = AdeTaskFilesDirArgs {
            branch_id: self.branch_id.clone(),
            dir: dir.clone(),
        };
        let Some(read) = query(ADE_TASK_SERVICE_TASK_FILES, args, cx) else {
            return;
        };
        let observed = redraw_on(&read, cx);
        self.dirs.insert(dir, (read, observed));
        self.drawn = None;
    }

    fn filtered(&mut self, cx: &mut Context<Self>) {
        let wanted = self.filter.read(cx).value().trim().to_owned();
        if wanted == self.wanted {
            return;
        }
        self.wanted.clone_from(&wanted);
        self.find = if wanted.is_empty() {
            self.hits.clear();
            None
        } else {
            let args = AdeTaskFilesFindArgs {
                branch_id: self.branch_id.clone(),
                query: wanted,
            };
            query(ADE_TASK_SERVICE_TASK_FILES_FIND, args, cx).map(|find| {
                let observed = redraw_on(&find, cx);
                (find, observed)
            })
        };
        self.drawn = None;
        cx.notify();
    }

    fn draw(&mut self, cx: &mut Context<Self>) -> (Rc<Vec<TreeNode>>, Vec<SharedString>) {
        if let Some(drawn) = &self.drawn {
            return (drawn.nodes.clone(), drawn.open.clone());
        }
        let none = Status::new();
        let status = self
            .status
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(&none, |s| &s.status);
        let (nodes, open) = if self.wanted.is_empty() {
            for (dir, (read, _)) in &self.dirs {
                if let Some(data) = read.state(cx).data {
                    let mut entries = data.entries.clone();
                    sort(&mut entries);
                    self.listings.insert(dir.clone(), entries);
                }
            }
            let open = self.expanded.iter().cloned().collect();
            let nodes = listed(
                &self.listings,
                &|path| self.expanded.contains(path),
                status,
                "",
            );
            (nodes, open)
        } else {
            if let Some(data) = self.find.as_ref().and_then(|(q, _)| q.state(cx).data) {
                self.hits.clone_from(&data.paths);
            }
            found(&self.hits, status)
        };
        let nodes = Rc::new(nodes);
        self.drawn = Some(Drawn {
            nodes: nodes.clone(),
            open: open.clone(),
        });
        (nodes, open)
    }

    /// Whether the drawn row of `path` is a folder: one the name filter shows may not be listed.
    fn is_dir(&mut self, path: &str, cx: &mut Context<Self>) -> bool {
        fn find<'a>(nodes: &'a [TreeNode], path: &str) -> Option<&'a TreeNode> {
            nodes.iter().find_map(|node| {
                if node.key.as_ref() == path {
                    Some(node)
                } else {
                    find(&node.children, path)
                }
            })
        }
        let (nodes, _) = self.draw(cx);
        find(&nodes, path)
            .and_then(|node| node.extra.as_deref())
            .is_some_and(|extra| extra.group)
    }

    fn toggle(&mut self, path: &str, open: bool, cx: &mut Context<Self>) {
        // The filter's hits show their folders open.
        if !self.wanted.is_empty() {
            return;
        }
        if open {
            self.expanded.insert(path.to_owned().into());
            self.list(path.to_owned(), cx);
            // Folders left open inside it may have been dropped by a refresh meanwhile.
            let under = format!("{path}/");
            let inside = self.expanded.iter().filter(|dir| dir.starts_with(&under));
            for dir in inside.map(ToString::to_string).collect::<Vec<_>>() {
                self.list(dir, cx);
            }
        } else {
            self.expanded.remove(path);
        }
        self.drawn = None;
        cx.notify();
    }

    /// A click or Space: selects, then opens a file or toggles a folder.
    fn activate(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(path.to_owned().into());
        if self.is_dir(path, cx) {
            let open = !self.expanded.contains(path);
            self.toggle(path, open, cx);
        } else {
            self.open(path, None, window, cx);
        }
        cx.notify();
    }

    /// Shows `path` in the viewer, at `at` when given.
    pub(super) fn open(
        &mut self,
        path: &str,
        at: Option<Reveal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = path.to_owned();
        self.viewer
            .update(cx, |viewer, cx| viewer.open(path, at, window, cx));
        cx.notify();
    }

    pub(super) fn blame_byline(&self, cx: &App) -> Option<String> {
        self.viewer.read(cx).blame_byline(cx)
    }

    /// Listings, badges, hits and the shown file are read again, as a refresh or a returning
    /// window asks. A collapsed folder is dropped, to be read when it opens.
    fn read_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let expanded = &self.expanded;
        let shown = |dir: &str| {
            let mut ancestors = dir.match_indices('/').map(|(at, _)| &dir[..at]);
            dir.is_empty() || (expanded.contains(dir) && ancestors.all(|up| expanded.contains(up)))
        };
        self.dirs.retain(|dir, _| shown(dir));
        client::invalidate(&Prefix::method(ADE_TASK_SERVICE_TASK_FILES), cx);
        client::invalidate(&Prefix::method(ADE_TASK_SERVICE_TASK_FILES_STATUS), cx);
        client::invalidate(&Prefix::method(ADE_TASK_SERVICE_TASK_FILES_FIND), cx);
        self.viewer
            .update(cx, |viewer, cx| viewer.reread(window, cx));
    }

    /// Reveal and Open in VS Code act on the open file, else the worktree root.
    fn launch(&mut self, path: String, editor: bool, cx: &mut Context<Self>) {
        self.launch_error = SharedString::default();
        let args = AdeTaskFileArgs {
            branch_id: self.branch_id.clone(),
            path,
            if_stat: None,
        };
        let method = if editor {
            ADE_TASK_SERVICE_TASK_FILE_OPEN_IN_EDITOR
        } else {
            ADE_TASK_SERVICE_TASK_FILE_REVEAL
        };
        let call = client::call(method, (args,), cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = call.wait().await {
                this.update(cx, |this, cx| {
                    this.launch_error = error_text(&error).into();
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn reveal_label(&self, cx: &App) -> Option<SharedString> {
        let launchers = self.launchers.as_ref()?.state(cx).data?;
        let label = match launchers.reveal.as_str() {
            "finder" => space::ADE_FILES_REVEAL_FINDER_LABEL,
            "explorer" => space::ADE_FILES_REVEAL_EXPLORER_LABEL,
            "fileManager" => space::ADE_FILES_REVEAL_FILE_MANAGER_LABEL,
            _ => return None,
        };
        Some(t(cx, label, &[]).into())
    }

    fn has_editor(&self, cx: &App) -> bool {
        self.launchers
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .is_some_and(|l| l.editor)
    }

    fn root(&self, cx: &App) -> String {
        self.dirs
            .get("")
            .and_then(|(q, _)| q.state(cx).data)
            .map(|d| d.root.clone())
            .filter(|root| !root.is_empty())
            .unwrap_or_else(|| self.worktree.clone())
    }

    fn menu(&mut self, path: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(path.to_owned().into());
        let me = cx.weak_entity();
        let mut items = Vec::new();
        if self.is_dir(path, cx) {
            let open = self.expanded.contains(path);
            let label = if open {
                common::ACTION_COLLAPSE_LABEL
            } else {
                common::ACTION_EXPAND_LABEL
            };
            let (me, path) = (me.clone(), path.to_owned());
            let entry = Entry {
                id: "toggle".into(),
                label: t(cx, label, &[]).into(),
                ..Entry::default()
            };
            items.push(MenuItem::item(entry, move |cx| {
                me.update(cx, |this, cx| this.toggle(&path, !open, cx)).ok();
            }));
        }
        let absolute = format!("{}/{path}", self.root(cx));
        for (id, label, copied) in [
            ("copy-path", common::ACTION_COPY_PATH_LABEL, absolute),
            (
                "copy-rel-path",
                space::ADE_FILES_COPY_REL_PATH_LABEL,
                path.to_owned(),
            ),
        ] {
            let entry = Entry::new(id, t(cx, label, &[]), "copy");
            items.push(MenuItem::item(entry, move |cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            }));
        }
        let launches = [
            self.reveal_label(cx)
                .map(|label| ("reveal", label, "folder-opened", false)),
            self.has_editor(cx).then(|| {
                let label = t(cx, space::ADE_FILES_OPEN_IN_EDITOR_LABEL, &[]);
                ("open-in-editor", label.into(), "code", true)
            }),
        ];
        for (id, label, glyph, editor) in launches.into_iter().flatten() {
            let (me, path) = (me.clone(), path.to_owned());
            let entry = Entry::new(id, label, glyph);
            items.push(MenuItem::item(entry, move |cx| {
                me.update(cx, |this, cx| this.launch(path.clone(), editor, cx))
                    .ok();
            }));
        }
        open_menu(window, at, items, cx);
        cx.notify();
    }

    fn toolbar(&self, main: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let target = self.viewer.read(cx).path().unwrap_or_default().to_owned();
        let target_label = if target.is_empty() {
            common::WORKTREE_LABEL
        } else {
            space::ADE_FILES_TARGET_FILE_LABEL
        };
        let target_label = t(cx, target_label, &[]);
        let labelled = |first: &str, cx: &App| {
            let params = [
                ("first", kira_i18n::Arg::Text(first.to_owned())),
                ("second", kira_i18n::Arg::Text(target_label.clone())),
            ];
            t(cx, common::DASH_PAIR_LABEL, &params)
        };
        let button = |id: &'static str, glyph: &'static str| {
            action_button(id)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .icon(glyph)
        };
        let reveal = self.reveal_label(cx).map(|label| {
            let hint = labelled(&label, cx);
            let path = target.clone();
            let press = cx.listener(move |this, (): &(), _, cx| {
                this.launch(path.clone(), false, cx);
            });
            button("ade-files-reveal", "folder-opened")
                .label(label)
                .tooltip(tooltip_card(hint))
                .on_press(move |window, cx| press(&(), window, cx))
        });
        let editor = self.has_editor(cx).then(|| {
            let label = t(cx, space::ADE_FILES_OPEN_IN_EDITOR_LABEL, &[]);
            let hint = labelled(&label, cx);
            let path = target.clone();
            let press = cx.listener(move |this, (): &(), _, cx| {
                this.launch(path.clone(), true, cx);
            });
            button("ade-files-open-editor", "code")
                .label(label)
                .tooltip(tooltip_card(hint))
                .on_press(move |window, cx| press(&(), window, cx))
        });
        let refresh = cx.listener(|this, (): &(), window, cx| this.read_again(window, cx));
        let filter = search_field(
            "ade-files-filter",
            &self.filter,
            t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]),
            t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
        );
        toolbar()
            .kind(ToolbarKind::Panel)
            .wrap()
            .children(main.then(|| {
                hinted(
                    "ade-files-main",
                    BadgeVariant::Default,
                    t(cx, common::MAIN_WORKTREE_TOOLTIP, &[]),
                    t(cx, space::ADE_FILES_MAIN_TOOLTIP, &[]),
                )
            }))
            .child(self.mode(cx))
            .child(
                div()
                    .w(Width::W56.px())
                    .children((!self.searching).then_some(filter)),
            )
            .child(spacer())
            .children(reveal)
            .children(editor)
            .child(
                action_button("ade-files-refresh")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("refresh")
                    .tooltip(tooltip_card(t(cx, space::ADE_FILES_REFRESH_TOOLTIP, &[])))
                    .on_press(move |window, cx| refresh(&(), window, cx)),
            )
    }

    fn mode(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let value = if self.searching { "search" } else { "files" };
        let picked = cx.listener(|this, value: &Vec<SharedString>, _, cx| {
            if let Some(value) = value.first() {
                this.searching = value == "search";
                cx.notify();
            }
        });
        toggle_group("ade-files-mode", mode_items(cx), vec![value.into()])
            .variant(kira_ui::forms::ToggleVariant::Outline)
            .size(kira_ui::forms::ToggleSize::Kira)
            .on_change(move |value, window, cx| picked(&value, window, cx))
    }

    fn notices(&self, cx: &App) -> Vec<AnyElement> {
        let notice = |id: &'static str, variant: AlertVariant, message: SharedString| {
            mark(
                id,
                div().child(alert(variant).strip(true).child(text(message))),
            )
            .into_any_element()
        };
        let mut notices = Vec::new();
        if !self.launch_error.is_empty() {
            let message = self.launch_error.clone();
            notices.push(notice(
                "ade-files-launch-error",
                AlertVariant::Error,
                message,
            ));
        }
        let listing = self.dirs.get("").map(|(q, _)| q.state(cx));
        if let Some(error) = listing.as_ref().and_then(|s| s.error) {
            let message = error_text(error).into();
            notices.push(notice("ade-files-error", AlertVariant::Error, message));
        } else if self
            .dirs
            .values()
            .any(|(q, _)| q.state(cx).data.is_some_and(|d| d.truncated))
        {
            let message = t(cx, space::ADE_FILES_TRUNCATED_HINT, &[]).into();
            notices.push(notice("ade-files-truncated", AlertVariant::Info, message));
        }
        notices
    }
}

fn mode_items(cx: &App) -> Vec<kira_ui::forms::ToggleItem> {
    [
        ("files", common::MODULE_FILES_LABEL),
        ("search", common::ACTION_SEARCH_LABEL),
    ]
    .into_iter()
    .map(|(value, label)| kira_ui::forms::ToggleItem {
        value: value.into(),
        label: t(cx, label, &[]).into(),
        icon: None,
    })
    .collect()
}

fn redraw_on<R>(query: &Query<R>, cx: &mut Context<TaskFiles>) -> Subscription
where
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    query.on_change(cx, |this: &mut TaskFiles, cx| {
        this.drawn = None;
        cx.notify();
    })
}

impl Render for TaskFiles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (nodes, open) = self.draw(cx);
        let listing = self.dirs.get("").and_then(|(q, _)| q.state(cx).data);
        let main = listing.map_or(self.worktree.is_empty(), |d| d.main);
        let me = cx.entity().downgrade();
        let act = {
            let me = me.clone();
            move |path: &str, window: &mut Window, cx: &mut App| {
                let path = path.to_owned();
                me.update(cx, |this, cx| this.activate(&path, window, cx))
                    .ok();
            }
        };
        let moved = {
            let me = me.clone();
            move |path: &str, _: &mut Window, cx: &mut App| {
                let path = path.to_owned();
                me.update(cx, |this, cx| {
                    this.selected = Some(path.into());
                    cx.notify();
                })
                .ok();
            }
        };
        let toggled = {
            let me = me.clone();
            move |path: &str, open: bool, _: &mut Window, cx: &mut App| {
                me.update(cx, |this, cx| this.toggle(path, open, cx)).ok();
            }
        };
        let menu = {
            let me = me.clone();
            move |path: &str, at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                me.update(cx, |this, cx| this.menu(path, at, window, cx))
                    .ok();
            }
        };
        let rows = tree("ade-files", nodes)
            .expanded(open)
            .selected(self.selected.clone())
            .on_select(act.clone())
            .on_open(act)
            .on_move(moved)
            .on_toggle(toggled)
            .on_menu(menu)
            .focus_rows();
        let left = if self.searching {
            div()
                .size_full()
                .min_h_0()
                .child(self.search.clone())
                .into_any_element()
        } else {
            mark("ade-files-tree", div().size_full().min_h_0().child(rows)).into_any_element()
        };
        let right = div().size_full().min_h_0().child(self.viewer.clone());
        let width = Persisted::read::<f64>(WIDTH_KEY, cx).map_or(REVIEW_TREE_W, |w| w as f32);
        let room = f32::from(window.viewport_size().width);
        let min_viewer = f32::from(Width::W40.px());
        let max = (room - min_viewer).max(REVIEW_TREE_MIN_W);
        let shown = width.clamp(REVIEW_TREE_MIN_W, max);
        let panes = split_panes(
            "ade-files-split",
            Axis::Horizontal,
            vec![
                SplitPane::new(left)
                    .size(shown)
                    .range(REVIEW_TREE_MIN_W, max)
                    .fixed()
                    .divider_label(t(cx, space::ADE_FILES_RESIZE_LABEL, &[]))
                    .divider_testid("ade-files-resize-handle"),
                SplitPane::new(right).min_size(min_viewer),
            ],
        )
        .on_resize(move |sizes, _, cx| {
            let Some(width) = sizes.first().filter(|w| (**w - shown).abs() >= 1.0) else {
                return;
            };
            if let Err(error) = Persisted::write(WIDTH_KEY, &(width.round() as i64), cx) {
                log::warn("files", "cannot save the pane width", Some(&error));
            }
        });
        let card = div()
            .flex()
            .flex_col()
            .size_full()
            .children((!self.host_id.is_empty()).then(|| pane_notice(&self.host_id, cx)))
            .child(self.toolbar(main, cx))
            .children(self.notices(cx))
            .child(div().flex_1().min_h_0().child(panes));
        mark(
            "ade-files-body",
            div()
                .size_full()
                .min_h_0()
                .px(px(PANE_GAP))
                .pb(Space::S1.px())
                .bg(colours::BG_CHROME.hsla())
                .text_color(colours::FG.hsla())
                .child(pane_frame(card)),
        )
    }
}

/// Nothing to show: the task has no such branch row.
pub(super) fn no_repo(cx: &App) -> AnyElement {
    empty_state(t(cx, space::ADE_FILES_NO_REPO_EMPTY, &[]))
        .icon("folder")
        .fill(true)
        .testid("ade-files-empty")
        .into_any_element()
}
