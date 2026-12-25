//! What the data views share.

use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClipboardItem, Context, Entity,
    HighlightStyle, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Task, WeakEntity, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::announce::announce;
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::confirm::{Choice, Question};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::stores::Shared;
use kira_core::tabs::OpenTab;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::CallError;
use kira_studio::connections::Connections;
use kira_studio::engine::EngineError;
use kira_studio::glossary::{Described, describe};
use kira_studio::path;
use kira_ui::controls::{
    AlertVariant, Badge, ButtonSize, ButtonVariant, EmptyState, action_button, alert, empty_state,
};
use kira_ui::icon::engine_icon;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::overlay::{TextPrompt, text_prompt};
use kira_wire::Json;
use kira_wire::RowValues;
use kira_wire::model::TabRecord;

use kira_ui::tokens::{colours, lengths};
use kira_ui::{icon, mark, text};
use serde_json::Value;

pub(crate) fn connected(connection_id: &str, cx: &mut App) -> bool {
    Connections::shared(cx).read(cx).status(connection_id) == "connected"
}

/// The session a read was made under.
pub(crate) fn session(connection_id: &str, cx: &mut App) -> Option<i64> {
    let all = Connections::shared(cx);
    all.read(cx).state(connection_id).map(|s| s.since)
}

/// Rows read under `read_in` no longer reflect the connection: it dropped, or came back as a new
/// session.
pub(crate) fn outdated(connection_id: &str, read_in: Option<i64>, cx: &mut App) -> bool {
    !connected(connection_id, cx) || session(connection_id, cx) != read_in
}

/// A tab wears its connection's colour.
pub(crate) fn rail_colour(tab: &TabRecord, cx: &App) -> Option<SharedString> {
    let all = Shared::<Connections>::try_get(cx)?;
    let id = tab.connection_id.as_deref()?;
    let colour = all.read(cx).record(id)?.color.clone();
    (colour != "none").then(|| colour.into())
}

/// The call failed because the connection or the engine is gone.
pub(crate) fn is_disconnect(error: &CallError) -> bool {
    matches!(error, CallError::Remote(wire)
        if wire.code == "E_ENGINE_DOWN" || wire.code == "E_CONNECT")
}

/// Why a write is off; `None` when the connection takes it.
pub(crate) fn write_gate(
    connection_id: &str,
    capable: &str,
    stale: bool,
    cx: &mut App,
) -> Option<SharedString> {
    let all = Connections::shared(cx);
    let all = all.read(cx);
    let message = if stale {
        studio::COMMON_CONNECTION_LOST_TOOLTIP
    } else if !all.has_cap(connection_id, capable) {
        studio::COMMON_WRITE_UNSUPPORTED_TOOLTIP
    } else if all.record(connection_id).is_some_and(|r| r.read_only) {
        studio::COMMON_CONNECTION_READ_ONLY_TOOLTIP
    } else {
        return None;
    };
    Some(say(message, cx))
}

/// The cells of a mutation, by column name.
pub(crate) fn row_values(pairs: &[(&str, &str)]) -> RowValues {
    RowValues(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Some((*v).to_owned())))
            .collect(),
    )
}

/// Runs `confirmed` on the view once `question` is answered yes.
pub(crate) fn confirm<V: 'static>(
    question: Question,
    window: &mut Window,
    cx: &mut Context<V>,
    confirmed: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    let handle = window.window_handle();
    let Some(overlays) = OverlayRegistry::of(handle.window_id(), cx) else {
        return;
    };
    let view = cx.entity().downgrade();
    let reply = move |choice: Choice, cx: &mut App| {
        if choice == Choice::Confirm {
            on_view(view, handle, cx, confirmed);
        }
    };
    overlays
        .confirm
        .update(cx, |dialog, cx| dialog.ask(question, reply, cx));
}

/// Writes `patch` into the saved state of the tab a view shows.
pub(crate) fn patch_tab(
    tabs: &Entity<TabsStore>,
    tab_id: &str,
    kind: &str,
    patch: &Value,
    cx: &mut App,
) {
    tabs.update(cx, |tabs, cx| {
        tabs.patch_tab_state(tab_id, kind, patch, true, cx);
    });
}

/// `state` with what `stored` kept of its fields; the page size and index are read by the caller.
pub(crate) fn merge_stored(stored: &Json, mut state: Json) -> Option<Json> {
    let fields = state.as_object_mut()?;
    for (key, value) in stored.as_object()? {
        if fields.contains_key(key) && key != "pageSize" && key != "pageIndex" {
            fields.insert(key.clone(), value.clone());
        }
    }
    Some(state)
}

/// The methods of a `TabKind` whose tabs hold unsaved edits.
macro_rules! dirty_tab_methods {
    () => {
        fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
            dirty::is_dirty(tab_id, cx)
        }

        fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
            vec![dirty::watch(redraw, cx)]
        }

        fn drop_resources(&self, tab_id: &str, cx: &mut App) {
            dirty::set(tab_id, false, cx);
        }

        fn module(&self) -> Option<&'static str> {
            Some("studio")
        }
    };
}
pub(crate) use dirty_tab_methods;

/// The menu, title and rail colour every tab of a tree node shares, inside its `TabKind`.
macro_rules! node_tab_methods {
    () => {
        fn menu_extras(&self, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
            reveal_menu(tab, cx)
        }

        fn title(&self, tab: &TabRecord, _cx: &App) -> SharedString {
            kira_studio::path::tail(&tab.path)
                .map_or_else(|| tab.path.clone(), |(_, name)| name)
                .into()
        }

        fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
            crate::view::rail_colour(tab, cx)
        }
    };
}
pub(crate) use node_tab_methods;

/// Reconnects a view's connection with its `busy` flag up, then hands it the outcome.
pub(crate) fn reconnect<V: 'static>(
    connection_id: &str,
    busy: fn(&mut V) -> &mut bool,
    then: fn(&mut V, Result<(), String>, &mut Context<V>),
    view: &mut V,
    cx: &mut Context<V>,
) {
    *busy(view) = true;
    connect(connection_id, cx, move |view, result, cx| {
        *busy(view) = false;
        then(view, result, cx);
    });
}

/// Runs `run` on the view for the shortcut `id` while the registration is held.
pub(crate) fn command<V: 'static>(
    id: ShortcutId,
    run: fn(&mut V, &mut Window, &mut Context<V>),
    window: &Window,
    cx: &mut Context<V>,
) -> Registration {
    let view = cx.entity().downgrade();
    let handler = move |window: &mut Window, cx: &mut App| {
        view.update(cx, |view, cx| run(view, window, cx)).ok();
    };
    Commands::register(window, id, handler, cx)
}

/// Hands `reply` to the view in the window that sent it, then redraws.
pub(crate) fn answered<V: 'static, T: 'static>(
    reply: Task<T>,
    window: &Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) {
    let handle = window.window_handle();
    cx.spawn(async move |this, cx| {
        let reply = reply.await;
        handle
            .update(cx, |_, window, cx| {
                this.update(cx, |view, cx| {
                    then(view, reply, window, cx);
                    cx.notify();
                })
                .ok();
            })
            .ok();
    })
    .detach();
    cx.notify();
}

/// An input that opens holding `value`.
pub(crate) fn filled_input<V: 'static>(
    value: String,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

/// Runs `work` on the view once the window's current update ended: a menu item and a dialog answer
/// both arrive inside it. A closed window or view has nothing left to act on.
pub(crate) fn on_view<V: 'static>(
    view: WeakEntity<V>,
    handle: AnyWindowHandle,
    cx: &mut App,
    work: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    cx.defer(move |cx| {
        handle
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| work(view, window, cx)).ok();
            })
            .ok();
    });
}

/// A plain menu entry.
pub(crate) fn menu_item(
    id: &'static str,
    label: SharedString,
    run: impl Fn(&mut App) + 'static,
) -> MenuItem {
    let entry = Entry {
        id: id.into(),
        label,
        ..Entry::default()
    };
    MenuItem::item(entry, run)
}

/// A menu entry that runs `run` on the view of `cx`, in the window `handle`.
pub(crate) fn view_item<V: 'static>(
    id: &'static str,
    label: SharedString,
    handle: AnyWindowHandle,
    cx: &mut Context<V>,
    run: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> MenuItem {
    let entry = Entry {
        id: id.into(),
        label,
        ..Entry::default()
    };
    view_action(entry, false, handle, cx, run)
}

/// [`view_item`] for an entry with an icon or a disabled state, red when `danger`.
pub(crate) fn view_action<V: 'static>(
    entry: Entry,
    danger: bool,
    handle: AnyWindowHandle,
    cx: &mut Context<V>,
    run: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> MenuItem {
    let view = cx.entity().downgrade();
    let run = Rc::new(run);
    MenuItem::action(entry, None, danger, move |cx| {
        let run = run.clone();
        on_view(view.clone(), handle, cx, move |view, window, cx| {
            run(view, window, cx);
        });
    })
}

/// Where the identifier ending at `caret` starts.
pub(crate) fn word_start(text: &str, caret: usize) -> usize {
    text[..caret]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
        .map_or(0, |at| {
            at + text[at..].chars().next().map_or(1, char::len_utf8)
        })
}

/// Whether the server's error carries `flag` in its details.
pub(crate) fn detail(error: &EngineError, flag: &str) -> bool {
    error.details.as_ref().is_some_and(|d| d[flag] == true)
}

/// What a disconnected view with nothing to show offers.
pub(crate) fn disconnected_panel<V: 'static>(
    load_testid: &'static str,
    pending: bool,
    reconnect: fn(&mut V, &mut Context<V>),
    cx: &mut Context<V>,
) -> EmptyState {
    let view = cx.entity();
    let load = action_button(load_testid)
        .label(say(studio::COMMON_RECONNECT_AND_LOAD_LABEL, cx))
        .variant(ButtonVariant::DialogPrimary)
        .size(ButtonSize::default())
        .pending(pending)
        .on_press(move |_, cx| view.update(cx, reconnect));
    empty_state(say(studio::COMMON_DISCONNECTED_EMPTY, cx))
        .icon("plug")
        .child(load)
}

/// Connects, hands the outcome to the view and redraws it.
pub(crate) fn connect<V: 'static>(
    connection_id: &str,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, Result<(), String>, &mut Context<V>) + 'static,
) {
    let done = Connections::shared(cx).update(cx, |all, cx| all.connect(connection_id, cx));
    cx.spawn(async move |this, cx| {
        let result = done.await.map_err(|error| error.to_string());
        this.update(cx, |view, cx| {
            then(view, result, cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
    cx.notify();
}

/// The head of a connection view: a band in the connection's colour, the tinted `glyph`, the title,
/// then what the view says about it. A title `.prefixed()` shows the path above the target.
pub(crate) struct Title {
    testid: &'static str,
    name: String,
    prefixed: bool,
}

impl Title {
    pub(crate) fn new(testid: &'static str, name: impl Into<String>) -> Self {
        Self {
            testid,
            name: name.into(),
            prefixed: false,
        }
    }

    pub(crate) fn prefixed(mut self) -> Self {
        self.prefixed = true;
        self
    }
}

/// The web's `ViewToolbar`: the band every view's controls sit in.
pub(crate) fn toolbar_row() -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .h(px(lengths::BAR_H))
}

pub(crate) fn view_head(
    connection_id: &str,
    path: &str,
    glyph: &'static str,
    title: Title,
    rest: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let mut head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px_2()
        .h(px(lengths::BAR_H));
    let all = Shared::<Connections>::try_get(cx);
    let record = all
        .as_ref()
        .and_then(|all| all.read(cx).record(connection_id));
    let connection = record.map(|r| r.name.clone());
    let tinted = record.and_then(|r| {
        let (rest, _) = band(&r.color)?;
        Some((r.color.clone(), hue(&r.color)?, rest))
    });
    let brand = record.and_then(|r| engine_icon(&r.kind));
    head = head.children(brand.map(|brand| {
        div()
            .flex()
            .flex_none()
            .size(px(16.0))
            .items_center()
            .justify_center()
            .child(mark(
                "kind-icon",
                div().size(px(13.0)).child(brand.size(13.0)),
            ))
    }));
    let slot = |colour: gpui::Hsla| {
        div()
            .flex()
            .flex_none()
            .size(px(16.0))
            .items_center()
            .justify_center()
            .text_color(colour)
            .child(icon(glyph).size(13.0))
    };
    match &tinted {
        Some((name, colour, rest)) => {
            head = head
                .bg(rest.hsla())
                .child(mark(format!("hue-icon-{name}"), slot(colour.hsla())));
        }
        None => head = head.child(slot(colours::FG_MUTED.hsla())),
    }
    let parts: Vec<String> = connection.into_iter().chain(path::parents(path)).collect();
    let prefix = match title.prefixed && !parts.is_empty() {
        true => format!("{} / ", parts.join(" / ")),
        false => String::new(),
    };
    let subtle = HighlightStyle {
        color: Some(colours::FG_SUBTLE.hsla()),
        ..HighlightStyle::default()
    };
    let shown = text(format!("{prefix}{}", title.name)).highlights([(0..prefix.len(), subtle)]);
    head = head
        .child(mark(title.testid, div().min_w_0().truncate().child(shown)))
        .children(rest);
    if !actions.is_empty() {
        head = head.child(
            div()
                .ml_auto()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .children(actions),
        );
    }
    let hue = tinted.map_or_else(String::new, |(name, ..)| name);
    mark("view-head", head).data("hue", hue).into_any_element()
}

pub(crate) fn node_kind_label(kind: &str, cx: &App) -> SharedString {
    let message = match kind {
        "connection" => common::FIELD_CONNECTION_LABEL,
        "database" => studio::PROJECT_CONNECTION_DIALOG_DATABASE_LABEL,
        "schema" => studio::COMMON_NODE_KIND_SCHEMA_LABEL,
        "table" => studio::DEFINITION_TABLE_LABEL,
        "view" => common::VIEW_LABEL,
        "matview" => studio::COMMON_NODE_KIND_MATVIEW_LABEL,
        "function" => studio::COMMON_NODE_KIND_FUNCTION_LABEL,
        "sequence" => studio::COMMON_NODE_KIND_SEQUENCE_LABEL,
        "column" => studio::PROJECT_CONNECTION_DIALOG_COLUMN_PLACEHOLDER,
        "collection" => common::COLLECTION_LABEL,
        "namespace" => studio::COMMON_NODE_KIND_NAMESPACE_LABEL,
        "key" => common::FIELD_KEY_LABEL,
        "topic" => studio::COMMON_NODE_KIND_TOPIC_LABEL,
        "partition" => studio::COMMON_NODE_KIND_PARTITION_LABEL,
        "consumerGroup" => studio::COMMON_NODE_KIND_CONSUMER_GROUP_LABEL,
        "queue" => studio::COMMON_NODE_KIND_QUEUE_LABEL,
        "bucket" => studio::COMMON_NODE_KIND_BUCKET_LABEL,
        "prefix" => studio::COMMON_NODE_KIND_PREFIX_LABEL,
        "object" => studio::COMMON_NODE_KIND_OBJECT_LABEL,
        other => return other.to_owned().into(),
    };
    say(message, cx)
}

/// The shown data outlived its connection; `testid-reconnect` brings it back.
pub(crate) fn stale_strip<V: 'static>(
    testid: &'static str,
    reconnect_testid: &'static str,
    label: Message,
    pending: bool,
    reconnect: fn(&mut V, &mut Context<V>),
    cx: &mut Context<V>,
) -> AnyElement {
    let view = cx.entity().downgrade();
    let button = action_button(reconnect_testid)
        .label(say(label, cx))
        .variant(ButtonVariant::DialogPrimary)
        .pending(pending)
        .on_press(move |_, cx| {
            view.update(cx, reconnect).ok();
        });
    let body = text(say(studio::COMMON_CONNECTION_LOST_DESCRIPTION, cx));
    let strip = alert(AlertVariant::Warn)
        .strip(true)
        .child(body)
        .child(button);
    mark(testid, strip).into_any_element()
}

/// The prompt that asks what to save something as.
pub(crate) fn save_prompt(title: Message, input: &Entity<InputState>, cx: &App) -> TextPrompt {
    text_prompt(
        say(title, cx),
        input,
        say(common::ACTION_CANCEL_LABEL, cx),
        say(common::ACTION_SAVE_LABEL, cx),
        say(common::ACTION_CLOSE_LABEL, cx),
    )
}

pub(crate) fn say(message: Message, cx: &App) -> SharedString {
    t(cx, message, &[]).into()
}

/// The "cut" badge of a value the engine cut, saying at what size.
pub(crate) fn truncated_badge(
    testid: &'static str,
    at: usize,
    badge: Badge,
    cx: &App,
) -> AnyElement {
    let tip = kira_grid::truncated_tip(cx);
    let badge = badge.label(say(studio::COMMON_TRUNCATED_STATUS, cx));
    div()
        .id((testid, at))
        .flex_none()
        .delayed_tooltip(tooltip(tip, None))
        .child(badge)
        .into_any_element()
}

/// The text of a message with one `count` parameter.
pub(crate) fn counted(message: Message, count: i64, cx: &App) -> SharedString {
    t(cx, message, &[("count", Arg::from(count))]).into()
}

/// The catalog text of `message` with its parameters.
pub(crate) fn say_with(message: Message, args: &[(&str, Arg)], cx: &App) -> String {
    t(cx, message, args)
}

/// The glossary line of a column's data type.
pub(crate) fn type_text(data_type: &str, cx: &App) -> Option<String> {
    Some(match describe(data_type)? {
        Described::Type(message) => say(message, cx).to_string(),
        Described::Array {
            element,
            of: Some(of),
        } => {
            let description = say(of, cx);
            let args = [
                ("element", Arg::from(element.as_str())),
                ("description", Arg::from(description.trim_end_matches('.'))),
            ];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_WITH_DESCRIPTION, &args, cx)
        }
        Described::Array { element, of: None } => {
            let args = [("element", Arg::from(element.as_str()))];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_DESCRIPTION, &args, cx)
        }
    })
}

/// A menu entry that puts `text` on the clipboard and says `said`.
/// `value` is built on the click, not as the menu opens.
pub(crate) fn copy_item(
    id: &'static str,
    label: Message,
    said: Message,
    value: impl Fn() -> String + 'static,
    cx: &App,
) -> MenuItem {
    let said = say(said, cx);
    menu_item(id, say(label, cx), move |cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(value()));
        announce(said.clone(), cx);
    })
}

/// Opens a tab of `kind` on a connection, or goes to the open one.
pub(crate) fn open_tab(
    tabs: &Entity<TabsStore>,
    kind: String,
    connection_id: String,
    path: String,
    cx: &mut App,
) {
    let tab = OpenTab {
        kind,
        connection_id: Some(connection_id),
        path,
        state: Json::Null,
        workspace_id: None,
        reuse: false,
        preview: false,
        preview_cohort: false,
        replace: None,
    };
    tabs.update(cx, |tabs, cx| {
        tabs.open(tab, cx);
    });
}
