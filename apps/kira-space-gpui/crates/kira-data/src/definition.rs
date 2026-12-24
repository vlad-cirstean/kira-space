//! The definition tab of a connection object: its structure and its source.

mod sections;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, ScrollHandle, SharedString, Subscription,
    Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::oplog::OpLog;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{OpenTab, TabIcon, TabKind};
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_i18n::Translator;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::{Connections, console_defaults, definition, path};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge, empty_state,
};
use kira_ui::forms::{ToggleItem, search_field, toggle_group};
use kira_ui::overlay::tooltip_card;
use kira_ui::timer::Interval;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::bridge::{TREE_SERVICE_DEFINITION, TREE_SERVICE_DESCRIBE, TreeDescribeArgs};
use kira_wire::model::{ObjectDefinition, ObjectMeta, TabRecord};
use serde_json::json;

use crate::run_state::run_state;
use crate::text_find::{self, TextFind, TextFindHost};
use crate::view::{self, node_kind_label, patch_tab, say, view_head};
use kira_core::dialogs::context_menu::MenuItem;
use kira_studio::tree::reveal_menu;

pub(crate) const KIND: &str = "definition";

pub(crate) struct DefinitionKind;

fn pane_of(state: &Json) -> &'static str {
    match state.get("pane").and_then(Json::as_str) {
        Some("source") => "source",
        _ => "structure",
    }
}

impl TabKind for DefinitionKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        Some(json!({ "pane": pane_of(&stored) }))
    }

    fn default_state(&self) -> Json {
        json!({ "pane": "structure" })
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        json!({ "pane": pane_of(&tab.state) })
    }

    fn menu_extras(&self, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
        reveal_menu(tab, cx)
    }

    fn title(&self, tab: &TabRecord, _cx: &App) -> SharedString {
        path::tail(&tab.path)
            .map_or_else(|| tab.path.clone(), |(_, name)| name)
            .into()
    }

    fn icon(&self, _tab: &TabRecord, _cx: &App) -> TabIcon {
        TabIcon::Named("code".into())
    }

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        let all = Shared::<Connections>::try_get(cx)?;
        let id = tab.connection_id.as_deref()?;
        let colour = all.read(cx).record(id)?.color.clone();
        (colour != "none").then(|| colour.into())
    }

    fn drop_resources(&self, _tab_id: &str, _cx: &mut App) {}

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

/// An object's definition with the description its structure needs.
struct Loaded {
    definition: ObjectDefinition,
    /// `cache` or `server`.
    source: String,
    /// `None` for engines that describe nothing, or a describe that failed.
    meta: Option<ObjectMeta>,
}

pub(crate) struct DefinitionView {
    tab_id: String,
    connection_id: String,
    path: String,
    tabs: Entity<TabsStore>,
    pane: &'static str,
    loaded: Option<Loaded>,
    error: Option<String>,
    loading: bool,
    reconnecting: bool,
    search_open: bool,
    filter: Entity<InputState>,
    source: Entity<Editor>,
    /// A loaded source the editor has not taken yet: it takes text only with a window.
    document: Option<String>,
    find: TextFind,
    selected_column: Option<String>,
    /// The structure's scroll position outlives a tab switch.
    scroll: ScrollHandle,
    tr: Translator,
    /// Redraws the elapsed time while an op of this tab runs.
    tick: Option<Interval>,
    refresh_key: Option<Registration>,
    find_key: Option<Registration>,
    _subscriptions: Vec<Subscription>,
}

impl DefinitionView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx));
        let options = EditorOptions {
            language: EditorLanguage::Sql,
            label: say(common::FIELD_SOURCE_LABEL, cx),
            readonly: true,
            flush: true,
            soft_wrap: false,
            ..EditorOptions::default()
        };
        let source = Editor::new(options, String::new(), window, cx);
        let connections = Connections::shared(cx);
        let mut subscriptions = vec![
            cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        if let Some(log) = Shared::<OpLog>::try_get(cx) {
            subscriptions.push(cx.observe(&log, |_, _, cx| cx.notify()));
        }
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            tabs,
            pane: pane_of(&tab.state),
            loaded: None,
            error: None,
            loading: false,
            reconnecting: false,
            search_open: false,
            filter,
            source,
            document: None,
            find: TextFind::default(),
            selected_column: None,
            scroll: ScrollHandle::new(),
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
            refresh_key: None,
            find_key: None,
            _subscriptions: subscriptions,
        };
        view.load_if_due(cx);
        view
    }

    fn connected(&self, cx: &mut App) -> bool {
        Connections::shared(cx).read(cx).status(&self.connection_id) == "connected"
    }

    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        let idle = self.loaded.is_none() && self.error.is_none() && !self.loading;
        if idle && self.connected(cx) {
            self.load(false, cx);
        }
        cx.notify();
    }

    fn args(&self, refresh: bool) -> TreeDescribeArgs {
        TreeDescribeArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            refresh,
            tab_id: Some(self.tab_id.clone()),
        }
    }

    fn load(&mut self, refresh: bool, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        let can_describe = Connections::shared(cx)
            .read(cx)
            .has_cap(&self.connection_id, "describe");
        let definition = client::call(TREE_SERVICE_DEFINITION, (self.args(refresh),), cx);
        let described =
            can_describe.then(|| client::call(TREE_SERVICE_DESCRIBE, (self.args(refresh),), cx));
        cx.spawn(async move |this, cx| {
            let definition = definition.wait().await;
            // A failed describe must not blank the tab.
            let meta = match described {
                Some(call) => call.wait().await.ok().map(|d| d.meta),
                None => None,
            };
            this.update(cx, |view, cx| {
                view.loading = false;
                match definition {
                    Ok(result) => view.show(
                        Loaded {
                            definition: result.definition,
                            source: result.source,
                            meta,
                        },
                        cx,
                    ),
                    Err(error) => view.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        let language = if loaded.definition.language == "json" {
            EditorLanguage::Json
        } else {
            EditorLanguage::Sql
        };
        let document = definition::text(&loaded.definition);
        self.loaded = Some(loaded);
        self.source
            .update(cx, |editor, cx| editor.set_language(language, cx));
        self.document = Some(document);
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        self.reconnecting = true;
        view::connect(&self.connection_id, cx, |view: &mut Self, result, cx| {
            view.reconnecting = false;
            match result {
                Ok(()) => view.load(false, cx),
                Err(error) => view.error = Some(error),
            }
        });
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.connected(cx) {
            self.load(true, cx);
        } else {
            self.reconnect(cx);
        }
    }

    fn set_pane(&mut self, pane: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.pane = pane;
        text_find::close(self, window, cx);
        let patch = json!({ "pane": pane });
        patch_tab(&self.tabs, &self.tab_id, KIND, &patch, cx);
        if self.search_open && pane == "source" {
            text_find::open(self, window, cx);
        }
        cx.notify();
    }

    /// Closing restores every hidden row.
    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        text_find::discard(self, cx);
        cx.notify();
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_open {
            self.close_search(window, cx);
            return;
        }
        self.search_open = true;
        if self.pane == "source" {
            text_find::open(self, window, cx);
        } else {
            self.filter.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn open_console(&mut self, cx: &mut Context<Self>) {
        let tab = OpenTab {
            kind: "console".to_owned(),
            connection_id: Some(self.connection_id.clone()),
            path: console_defaults::console_path(&self.connection_id, &self.path, cx),
            state: Json::Null,
            workspace_id: None,
            reuse: false,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        self.tabs.update(cx, |tabs, cx| {
            tabs.open(tab, cx);
        });
    }

    fn head(&self, cx: &App) -> AnyElement {
        let mut rest = Vec::new();
        if let Some((kind, name)) = path::tail(&self.path) {
            rest.push(mark("definition-target", div().child(text(name))).into_any_element());
            rest.push(
                badge("definition-kind-badge")
                    .label(node_kind_label(kind, cx))
                    .into_any_element(),
            );
        }
        let server = self
            .loaded
            .as_ref()
            .is_some_and(|l| l.definition.origin == "server");
        let read_only = if server {
            studio::DEFINITION_READ_ONLY_SERVER_STATUS
        } else {
            studio::DEFINITION_READ_ONLY_COMPOSED_STATUS
        };
        rest.push(
            badge("definition-read-only-badge")
                .variant(BadgeVariant::Default)
                .label(say(read_only, cx))
                .into_any_element(),
        );
        view_head(&self.connection_id, &self.path, "code", rest, cx)
    }

    fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let refresh = {
            let view = view.clone();
            action_button("definition-refresh")
                .icon("refresh")
                .variant(ButtonVariant::Toolbar)
                .name(say(common::ACTION_REFRESH_LABEL, cx))
                .tooltip(
                    tooltip_card(say(common::ACTION_REFRESH_LABEL, cx))
                        .shortcut(chord(ShortcutId::ViewRefresh, cx)),
                )
                .disabled(self.loading)
                .on_press(move |_, cx| view.update(cx, |view, cx| view.refresh(cx)))
        };
        let panes = vec![
            ToggleItem {
                value: "structure".into(),
                label: say(studio::DEFINITION_PANE_STRUCTURE_OPTION, cx),
                icon: None,
            },
            ToggleItem {
                value: "source".into(),
                label: say(common::FIELD_SOURCE_LABEL, cx),
                icon: None,
            },
        ];
        let pane = {
            let view = view.clone();
            toggle_group("definition-pane", panes, vec![self.pane.into()]).on_change(
                move |next, window, cx| {
                    let next = match next.first().map(SharedString::as_ref) {
                        Some("source") => "source",
                        Some(_) => "structure",
                        // A single-select group never empties.
                        None => return,
                    };
                    view.update(cx, |view, cx| view.set_pane(next, window, cx));
                },
            )
        };
        let search_tip = if self.pane == "source" {
            studio::DEFINITION_SEARCH_SOURCE_TOOLTIP
        } else {
            studio::DEFINITION_STRUCTURE_FILTER_PLACEHOLDER
        };
        let search = {
            let view = view.clone();
            action_button("definition-search-toggle")
                .icon("search")
                .variant(ButtonVariant::Toolbar)
                .name(say(common::ACTION_SEARCH_LABEL, cx))
                .tooltip(
                    tooltip_card(say(search_tip, cx)).shortcut(chord(ShortcutId::ViewFind, cx)),
                )
                .pressed(self.search_open)
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| view.toggle_search(window, cx));
                })
        };
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_2()
            .min_h(px(28.0))
            .child(refresh)
            .child(pane)
            .child(search)
            .child(run_state(&self.tab_id, &self.tr, &mut self.tick, cx));
        if self.pane == "source" {
            let view = view.clone();
            bar = bar.child(
                action_button("definition-copy")
                    .icon("copy")
                    .label(say(common::ACTION_COPY_LABEL, cx))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::default())
                    .tooltip(tooltip_card(say(studio::DEFINITION_COPY_TOOLTIP, cx)))
                    .on_press(move |_, cx| view.update(cx, |view, cx| view.copy(cx))),
            );
        }
        // Kafka and SQS have no console.
        if Connections::shared(cx)
            .read(cx)
            .has_cap(&self.connection_id, "sql")
        {
            let view = view.clone();
            bar = bar.child(
                action_button("definition-open-console")
                    .icon("terminal")
                    .label(say(studio::DEFINITION_OPEN_CONSOLE_LABEL, cx))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::default())
                    .tooltip(tooltip_card(say(
                        studio::DEFINITION_OPEN_CONSOLE_TOOLTIP,
                        cx,
                    )))
                    .on_press(move |_, cx| view.update(cx, |view, cx| view.open_console(cx))),
            );
        }
        bar.into_any_element()
    }

    fn copy(&self, cx: &mut App) {
        if let Some(loaded) = &self.loaded {
            let document = definition::text(&loaded.definition);
            cx.write_to_clipboard(ClipboardItem::new_string(document));
        }
    }

    fn body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.pane == "source" {
            let editor = div().flex_1().min_h_0().child(self.source.clone());
            return editor.into_any_element();
        }
        match &self.loaded {
            Some(_) => self.structure(cx),
            None => div().flex_1().into_any_element(),
        }
    }
}

impl TextFindHost for DefinitionView {
    fn text_find(&self) -> &TextFind {
        &self.find
    }

    fn text_find_mut(&mut self) -> &mut TextFind {
        &mut self.find
    }

    fn found_in(&self) -> Entity<Editor> {
        self.source.clone()
    }

    /// Closing the source's bar closes the search.
    fn find_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.source
            .update(cx, |editor, cx| editor.focus(window, cx));
    }
}

impl Render for DefinitionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only the drawn tab renders, so it is the one that holds the key.
        let view = cx.entity().downgrade();
        let find = view.clone();
        self.refresh_key = Some(Commands::register(
            window,
            ShortcutId::ViewRefresh,
            move |_, cx| {
                view.update(cx, |view, cx| view.refresh(cx)).ok();
            },
            cx,
        ));
        self.find_key = Some(Commands::register(
            window,
            ShortcutId::ViewFind,
            move |window, cx| {
                find.update(cx, |view, cx| view.toggle_search(window, cx))
                    .ok();
            },
            cx,
        ));
        if let Some(document) = self.document.take() {
            self.source
                .update(cx, |editor, cx| editor.set_text(document, window, cx));
            text_find::search(self, cx);
        }
        let connected = self.connected(cx);
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(self.head(cx))
            .child(self.toolbar(cx));
        if let Some(error) = &self.error {
            let strip = alert(AlertVariant::Error)
                .strip(true)
                .child(text(error.clone()));
            root = root.child(mark("definition-error", strip));
        }
        let notes = self.loaded.as_ref().map(|l| l.definition.notes.clone());
        if let Some(notes) = notes.filter(|n| self.pane == "source" && !n.is_empty()) {
            let lines = div()
                .flex()
                .flex_col()
                .children(notes.into_iter().map(text));
            let strip = alert(AlertVariant::Info).strip(true).child(lines);
            root = root.child(mark("definition-notes", strip));
        }
        if self.search_open && self.pane == "structure" {
            let field = search_field(
                "definition-structure-filter",
                &self.filter,
                say(studio::DEFINITION_STRUCTURE_FILTER_PLACEHOLDER, cx),
                say(common::ACTION_CLOSE_LABEL, cx),
            );
            root = root.child(div().flex_none().px_2().pb_1().child(field));
        }
        if !connected && self.loaded.is_some() {
            root = root.child(view::stale_strip(
                "definition-stale",
                "definition-stale-reconnect",
                studio::COMMON_RECONNECT_AND_LOAD_LABEL,
                self.reconnecting,
                Self::reconnect,
                cx,
            ));
        }
        if !connected && self.loaded.is_none() {
            let view = cx.entity();
            let load = action_button("definition-reconnect-load")
                .label(say(studio::COMMON_RECONNECT_AND_LOAD_LABEL, cx))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::default())
                .pending(self.reconnecting)
                .on_press(move |_, cx| view.update(cx, |view, cx| view.reconnect(cx)));
            let panel = empty_state(say(studio::COMMON_DISCONNECTED_EMPTY, cx))
                .icon("plug")
                .child(load);
            root = root.child(mark("definition-reconnect", div().flex_1().child(panel)));
        } else {
            root = root.child(self.body(cx)).children(text_find::bar(self, cx));
        }
        let origin = self
            .loaded
            .as_ref()
            .map_or_else(String::new, |l| l.definition.origin.clone());
        let source = self
            .loaded
            .as_ref()
            .map_or_else(String::new, |l| l.source.clone());
        mark("definition-view", root)
            .data("path", self.path.clone())
            .data("origin", origin)
            .data("source", source)
            .data("read-only-reason", "definition-not-editable")
    }
}
