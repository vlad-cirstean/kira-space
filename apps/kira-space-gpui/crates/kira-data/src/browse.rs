//! The browse tab of a key database or a bucket: one level of its listing, with the selected
//! leaf previewed beside it.

mod list;
mod menu;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Axis, Context, Entity, SharedString, Subscription, Task, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::commands::Registration;
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::layout::LayoutStore;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{TabIcon, TabKind};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::Connections;
use kira_studio::glossary::node_icon;
use kira_studio::path;
use kira_studio::tree::reveal_menu;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert, empty_state};
use kira_ui::forms::search_field;
use kira_ui::list::ListHandle;
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::timer::Debounce;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::bridge::{
    TREE_SERVICE_CHILDREN, TREE_SERVICE_KEY_TYPES, TreeChildrenArgs, TreeKeyTypesArgs,
};
use kira_wire::model::{TabRecord, TreeNode};
use serde_json::json;

use crate::keyvalue::{Host, KeyValuePane};
use crate::view::{self, patch_tab, say};

pub(crate) const KIND: &str = "browse";

/// The list's width when the tab saved none.
const LIST_WIDTH: f64 = 320.0;
/// One call asks for at most this many key types; a level can hold 200 000 keys.
const KEY_TYPE_BATCH: usize = 200;
const KEY_TYPE_DELAY: Duration = Duration::from_millis(150);

pub(crate) struct BrowseKind;

fn state_of(level: &str, width: f64) -> Json {
    json!({ "levelPath": level, "listWidth": width })
}

impl TabKind for BrowseKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        let level = stored.get("levelPath").and_then(Json::as_str).unwrap_or("");
        let width = stored
            .get("listWidth")
            .and_then(Json::as_f64)
            .unwrap_or(0.0);
        Some(state_of(level, width))
    }

    fn default_state(&self) -> Json {
        state_of("", 0.0)
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        tab.state.clone()
    }

    fn menu_extras(&self, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
        reveal_menu(tab, cx)
    }

    fn title(&self, tab: &TabRecord, _cx: &App) -> SharedString {
        path::tail(&tab.path)
            .map_or_else(|| tab.path.clone(), |(_, name)| name)
            .into()
    }

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        view::rail_colour(tab, cx)
    }

    fn icon(&self, tab: &TabRecord, _cx: &App) -> TabIcon {
        let kind = path::tail(&tab.path).map_or("database", |(kind, _)| kind);
        TabIcon::Named(node_icon(kind).into())
    }

    fn drop_resources(&self, _: &str, _: &mut App) {}

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

pub(crate) struct BrowseView {
    tab_id: String,
    connection_id: String,
    /// The tab's own container; the level never leaves it.
    path: String,
    level: String,
    width: f64,
    tabs: Entity<TabsStore>,
    layout: Entity<LayoutStore>,
    nodes: Rc<Vec<TreeNode>>,
    /// The listing stopped at the engine's round budget.
    truncated: bool,
    loaded: bool,
    error: Option<String>,
    action_error: Option<String>,
    filter: Entity<InputState>,
    filter_open: bool,
    selected: Option<String>,
    preview: Option<Entity<KeyValuePane>>,
    /// The page size picked in the preview, kept across selections.
    preview_size: Option<i64>,
    list: ListHandle,
    key_types: HashMap<String, String>,
    asked: HashSet<String>,
    types_due: Debounce<BrowseView>,
    reconnecting: bool,
    refresh_key: Option<Registration>,
    /// Dropping it discards a listing a newer one replaced.
    loading: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl BrowseView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let level = tab.state.get("levelPath").and_then(Json::as_str);
        let level = level.filter(|l| !l.is_empty()).unwrap_or(&tab.path);
        let width = tab.state.get("listWidth").and_then(Json::as_f64);
        let filter = cx.new(|cx| InputState::new(window, cx));
        let connections = Connections::shared(cx);
        let subscriptions = vec![
            cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
            cx.subscribe(&filter, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            level: level.to_owned(),
            width: width.filter(|w| *w > 0.0).unwrap_or(LIST_WIDTH),
            tabs,
            layout,
            nodes: Rc::default(),
            truncated: false,
            loaded: false,
            error: None,
            action_error: None,
            filter,
            filter_open: false,
            selected: None,
            preview: None,
            preview_size: None,
            list: ListHandle::new(),
            key_types: HashMap::new(),
            asked: HashSet::new(),
            types_due: Debounce::new(KEY_TYPE_DELAY),
            reconnecting: false,
            refresh_key: None,
            loading: None,
            _subscriptions: subscriptions,
        };
        view.load_if_due(cx);
        view
    }

    fn connected(&self, cx: &mut App) -> bool {
        Connections::shared(cx).read(cx).status(&self.connection_id) == "connected"
    }

    /// The shown level no longer reflects a live connection.
    fn stale(&self, cx: &mut App) -> bool {
        !self.nodes.is_empty() && !self.connected(cx)
    }

    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        let due = !self.loaded && self.loading.is_none() && self.error.is_none();
        if due && self.connected(cx) {
            self.load(false, cx);
        }
        cx.notify();
    }

    fn load(&mut self, refresh: bool, cx: &mut Context<Self>) {
        self.error = None;
        self.action_error = None;
        self.truncated = false;
        let args = TreeChildrenArgs {
            connection_id: self.connection_id.clone(),
            path: self.level.clone(),
            refresh,
        };
        let call = client::call(TREE_SERVICE_CHILDREN, (args,), cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |view, cx| {
                view.landed(result, cx);
                view.loading = None;
            })
            .ok();
        }));
        cx.notify();
    }

    fn landed(
        &mut self,
        result: Result<kira_wire::tree::ChildrenResult, kira_query::client::CallError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(answer) => {
                self.nodes = Rc::new(answer.nodes);
                self.truncated = answer.truncated;
                self.loaded = true;
            }
            // A lost connection draws as its own gate or strip, not as a failed listing.
            Err(error) if view::is_disconnect(&error) => {}
            Err(error) => {
                self.error = Some(kira_query::error::error_text(&error));
                // Old rows would be listed under the new level and aim a Delete at it.
                self.nodes = Rc::default();
                self.loaded = true;
            }
        }
        cx.notify();
    }

    fn save(&self, cx: &mut Context<Self>) {
        let level = if self.level == self.path {
            ""
        } else {
            &self.level
        };
        let patch = state_of(level, self.width);
        patch_tab(&self.tabs, &self.tab_id, KIND, &patch, cx);
    }

    /// Moves to `level`: the filter, the selection and the key types belong to the level left.
    fn set_level(&mut self, level: String, window: &mut Window, cx: &mut Context<Self>) {
        self.level = level;
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.selected = None;
        self.preview = None;
        self.nodes = Rc::default();
        self.loaded = false;
        self.key_types.clear();
        self.asked.clear();
        self.save(cx);
        self.load(false, cx);
    }

    fn ascend(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.level != self.path
            && let Some((parent, _)) = self.level.rsplit_once('/')
        {
            let parent = parent.to_owned();
            self.set_level(parent, window, cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.connected(cx) {
            self.load(true, cx);
        } else {
            self.reconnect(cx);
        }
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        let id = self.connection_id.clone();
        view::reconnect(
            &id,
            |view| &mut view.reconnecting,
            Self::reconnected,
            self,
            cx,
        );
    }

    fn reconnected(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => self.load(false, cx),
            Err(error) => self.error = Some(error),
        }
    }

    fn node(&self, path: &str) -> Option<&TreeNode> {
        self.nodes.iter().find(|n| n.path == path)
    }

    /// Selects a row and previews a leaf.
    fn select(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        if let Some(pane) = &self.preview {
            let size = pane.read(cx).page_size();
            self.preview_size = Some(size);
        }
        let leaf = self.node(&path).is_some_and(|n| !n.has_children);
        self.preview = leaf.then(|| {
            let host = Host {
                view_key: format!("{}::preview", self.tab_id),
                connection_id: self.connection_id.clone(),
                path: path.clone(),
                tabs: self.tabs.clone(),
                preview: true,
            };
            let (layout, size) = (self.layout.clone(), self.preview_size);
            cx.new(|cx| KeyValuePane::preview(host, size, layout, window, cx))
        });
        self.selected = Some(path);
        cx.notify();
    }

    /// A container descends; a leaf previews.
    fn open(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.node(&path).is_some_and(|n| n.has_children) {
            self.set_level(path, window, cx);
        } else {
            self.select(path, window, cx);
        }
    }

    /// The nodes the filter leaves.
    fn shown(&self, cx: &App) -> Vec<usize> {
        let query = self.filter.read(cx).value();
        (0..self.nodes.len())
            .filter(|&at| kira_core::behaviour::query::matches_query(&self.nodes[at].name, &query))
            .collect()
    }

    /// Asks for the types of the redis keys on screen that are not known or asked for.
    fn visible(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.types_due.call(cx, move |view, cx| {
            let need: Vec<String> = paths
                .into_iter()
                .filter(|p| !view.key_types.contains_key(p) && !view.asked.contains(p))
                .take(KEY_TYPE_BATCH)
                .collect();
            if need.is_empty() {
                return;
            }
            view.asked.extend(need.iter().cloned());
            let args = TreeKeyTypesArgs {
                connection_id: view.connection_id.clone(),
                paths: need.clone(),
            };
            let call = client::call(TREE_SERVICE_KEY_TYPES, (args,), cx);
            let level = view.level.clone();
            cx.spawn(async move |this, cx| {
                let types = call.wait().await;
                this.update(cx, |view, cx| {
                    // A batch for a level since left writes nothing.
                    if view.level != level {
                        return;
                    }
                    for path in &need {
                        view.asked.remove(path);
                    }
                    // A decorative badge never raises the error strip a failed listing owns.
                    if let Ok(types) = types {
                        view.key_types.extend(need.into_iter().zip(types));
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        });
    }

    fn head(&self, cx: &App) -> AnyElement {
        let (kind, name) = path::tail(&self.path).map_or_else(
            || ("database".to_owned(), self.path.clone()),
            |(kind, name)| (kind.to_owned(), name),
        );
        let target = mark("browse-target", div().child(text(name))).into_any_element();
        view::view_head(
            &self.connection_id,
            &self.path,
            node_icon(&kind),
            vec![target],
            cx,
        )
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let refresh = view.clone();
        let refresh = action_button("browse-refresh")
            .icon("refresh")
            .variant(ButtonVariant::Toolbar)
            .tooltip(tooltip_card(say(common::ACTION_REFRESH_LABEL, cx)))
            .shortcut(chord(ShortcutId::ViewRefresh, cx))
            .on_press(move |_, cx| refresh.update(cx, Self::refresh));
        let filter = action_button("browse-filter-toggle")
            .icon("search")
            .variant(ButtonVariant::Toolbar)
            .pressed(self.filter_open)
            .tooltip(tooltip_card(say(common::ACTION_FILTER_LABEL, cx)))
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.toggle_filter(window, cx));
            });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .h(px(30.0))
            .child(refresh)
            .child(filter)
            .into_any_element()
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter_open = !self.filter_open;
        // Closing restores every hidden row.
        if !self.filter_open {
            self.filter
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }

    fn strips(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut strips = Vec::new();
        if self.stale(cx) {
            strips.push(view::stale_strip(
                "browse-stale",
                "browse-stale-reconnect",
                studio::COMMON_RECONNECT_AND_LOAD_LABEL,
                self.reconnecting,
                Self::reconnect,
                cx,
            ));
        }
        let truncated = self
            .truncated
            .then(|| say(studio::BROWSE_TRUNCATED_BODY, cx).to_string());
        for (testid, variant, message) in [
            ("browse-error", AlertVariant::Error, self.error.clone()),
            (
                "browse-action-error",
                AlertVariant::Error,
                self.action_error.clone(),
            ),
            ("browse-truncated", AlertVariant::Warn, truncated),
        ] {
            if let Some(message) = message {
                let strip = alert(variant).strip(true).child(text(message));
                strips.push(mark(testid, strip).into_any_element());
            }
        }
        strips
    }

    fn detail(&self, cx: &App) -> AnyElement {
        let body = match &self.preview {
            Some(pane) => pane.clone().into_any_element(),
            None => {
                let bucket = path::tail(&self.path).is_some_and(|(kind, _)| kind == "bucket");
                let (message, icon) = if bucket {
                    (studio::BROWSE_DETAIL_SELECT_OBJECT_EMPTY, "file")
                } else {
                    (studio::BROWSE_DETAIL_SELECT_KEY_EMPTY, "tag")
                };
                let panel = empty_state(say(message, cx)).icon(icon).fill(true);
                mark("browse-preview-empty", div().size_full().child(panel)).into_any_element()
            }
        };
        mark("browse-detail-pane", div().size_full().child(body)).into_any_element()
    }
}

impl Render for BrowseView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh_key = Some(view::command(
            ShortcutId::ViewRefresh,
            |view: &mut Self, _, cx| view.refresh(cx),
            window,
            cx,
        ));
        let mut root = div()
            .key_context("KiraView")
            .flex()
            .flex_col()
            .size_full()
            .child(self.head(cx))
            .child(self.toolbar(cx));
        if self.filter_open {
            let field = search_field(
                "browse-filter",
                &self.filter,
                say(studio::BROWSE_FILTER_PLACEHOLDER, cx),
                say(common::ACTION_CLEAR_LABEL, cx),
            );
            root = root.child(div().flex_none().px_1p5().py_1().child(field));
        }
        root = root.children(self.strips(cx));
        let body = if !self.connected(cx) && self.nodes.is_empty() {
            let panel = view::disconnected_panel(
                "browse-reconnect-load",
                self.reconnecting,
                Self::reconnect,
                cx,
            );
            mark("browse-reconnect", div().size_full().child(panel)).into_any_element()
        } else {
            let view = cx.entity().downgrade();
            let panes = vec![
                SplitPane::new(self.list_pane(cx))
                    .size(self.width as f32)
                    .range(220.0, 900.0)
                    .divider_label(say(studio::COMMON_RESIZE_LIST_ARIA, cx)),
                SplitPane::new(self.detail(cx)),
            ];
            split_panes("browse-split", Axis::Horizontal, panes)
                .on_resize(move |sizes, _, cx| {
                    if let Some(&width) = sizes.first() {
                        view.update(cx, |view, cx| {
                            view.width = f64::from((width + 0.01).floor());
                            view.save(cx);
                        })
                        .ok();
                    }
                })
                .into_any_element()
        };
        let root = root.child(div().flex_1().min_h_0().child(body));
        mark("browse-view", root)
            .data("path", self.path.clone())
            .data("level", self.level.clone())
    }
}
