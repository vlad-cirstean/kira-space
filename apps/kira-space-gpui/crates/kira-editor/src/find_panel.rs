//! The find bar with its three toggles, shared by the editor and the diff.

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_i18n::messages::catalog::workbench;
use kira_ui::controls::tool_button;
use kira_ui::forms::form_input;
use kira_ui::mark::mark;
use kira_ui::panel::{FindLabels, FindOption, FindOptions, find_bar, find_row};
use kira_ui::scale::FIND_FIELD_W;

use crate::FindQuery;

/// The context of the find input, for the key that opens find.
pub(crate) const CONTEXT: &str = "KiraFind";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelEvent {
    Query,
    Next,
    Previous,
    Replace,
    ReplaceAll,
    Close,
}

/// The field and the three toggles of a find bar over editor text.
pub struct FindField {
    input: Entity<InputState>,
    options: FindOptions,
    _changes: Subscription,
}

impl FindField {
    /// `changed` runs on every edit of the text.
    pub fn new<V: 'static>(
        options: FindOptions,
        window: &mut Window,
        cx: &mut Context<V>,
        changed: fn(&mut V, &mut Context<V>),
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let changes = cx.subscribe(&input, move |view, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                changed(view, cx);
            }
        });
        Self {
            input,
            options,
            _changes: changes,
        }
    }

    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub fn options(&self) -> FindOptions {
        self.options
    }

    pub fn toggle(&mut self, option: FindOption) {
        self.options.toggle(option);
    }

    pub fn query(&self, cx: &App) -> FindQuery {
        FindQuery {
            text: self.input.read(cx).value().to_string(),
            match_case: self.options.match_case,
            whole_word: self.options.whole_word,
            regex: self.options.regex,
        }
    }
}

pub(crate) struct FindPanel {
    field: FindField,
    counter: SharedString,
    none: bool,
    /// The host's text can be written.
    replaceable: bool,
    /// The replace row is shown.
    replacing: bool,
    with: Entity<InputState>,
}

impl EventEmitter<PanelEvent> for FindPanel {}

impl FindPanel {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = FindField::new(FindOptions::default(), window, cx, |_, cx| {
            cx.emit(PanelEvent::Query)
        });
        let hint = t(cx, common::ACTION_REPLACE_LABEL, &[]);
        let with = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        Self {
            field,
            none: true,
            replaceable: false,
            replacing: false,
            with,
            counter: SharedString::default(),
        }
    }

    pub(crate) fn query(&self, cx: &App) -> FindQuery {
        self.field.query(cx)
    }

    /// Focuses the input, filled with a one line selection. With `replace` the replace row opens,
    /// and takes the focus once there is something to find.
    pub(crate) fn open(
        &mut self,
        selected: &str,
        replaceable: bool,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replaceable = replaceable;
        self.replacing = replaceable && (self.replacing || replace);
        let input = self.field.input().clone();
        if !selected.is_empty() && !selected.contains('\n') {
            let value = selected.to_owned();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        let found = !input.read(cx).value().is_empty();
        let focused = match self.replacing && replace && found {
            true => self.with.clone(),
            false => input,
        };
        focused.update(cx, |input, cx| input.focus(window, cx));
        cx.emit(PanelEvent::Query);
    }

    /// The text the replace row writes.
    pub(crate) fn replacement(&self, cx: &App) -> String {
        self.with.read(cx).value().to_string()
    }

    pub(crate) fn set_counter(&mut self, counter: String, none: bool, cx: &mut Context<Self>) {
        self.counter = counter.into();
        self.none = none;
        cx.notify();
    }

    fn toggle(&mut self, option: FindOption, cx: &mut Context<Self>) {
        self.field.toggle(option);
        cx.emit(PanelEvent::Query);
        cx.notify();
    }
}

/// The names of a find bar's buttons and option toggles; a host names its own close button.
pub fn find_labels(close: Message, cx: &App) -> FindLabels {
    FindLabels::new(
        t(cx, common::ACTION_PREVIOUS_MATCH_LABEL, &[]),
        t(cx, common::ACTION_NEXT_MATCH_LABEL, &[]),
        t(cx, close, &[]),
        t(cx, common::ACTION_FIND_LABEL, &[]),
        t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
    )
    .toggles(
        t(cx, workbench::SEARCH_MATCH_CASE_LABEL, &[]),
        t(cx, workbench::SEARCH_WHOLE_WORD_LABEL, &[]),
        t(cx, workbench::SEARCH_REGEX_LABEL, &[]),
    )
}

impl FindPanel {
    /// The field, replace one and replace all. Enter replaces, with Cmd/Ctrl+Alt all.
    fn replace_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        let send = move |event: PanelEvent| {
            let view = view.clone();
            move |_: &mut Window, cx: &mut App| {
                view.update(cx, |_, cx| cx.emit(event)).ok();
            }
        };
        let (one, all, close) = (
            send(PanelEvent::Replace),
            send(PanelEvent::ReplaceAll),
            send(PanelEvent::Close),
        );
        let (by_key, all_by_key) = (one.clone(), all.clone());
        let label = t(cx, common::ACTION_REPLACE_LABEL, &[]);
        mark(
            "editor-find-replace-bar",
            find_row()
                .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                    let keys = &event.keystroke;
                    let modified = keys.modifiers.secondary(cx) && keys.modifiers.alt;
                    match keys.key.as_str() {
                        "enter" if modified => all_by_key(window, cx),
                        "enter" if !keys.modifiers.modified() => by_key(window, cx),
                        "escape" => close(window, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                })
                .child(div().flex_none().w(px(FIND_FIELD_W)).child(
                    form_input("editor-find-replace-input", &self.with).label(label.clone()),
                ))
                .child(
                    tool_button("editor-find-replace-one", "replace", label)
                        .disabled(self.none)
                        .on_press(one),
                )
                .child(
                    tool_button(
                        "editor-find-replace-all",
                        "replace-all",
                        t(cx, common::ACTION_REPLACE_ALL_LABEL, &[]),
                    )
                    .disabled(self.none)
                    .on_press(all),
                ),
        )
    }
}

impl Render for FindPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let labels = find_labels(common::ACTION_CLOSE_LABEL, cx);
        let options = self.field.options();
        let replace_row = self.replacing.then(|| self.replace_row(cx));
        let toggle = self.replaceable.then(|| {
            let view = cx.entity().downgrade();
            let icon = match self.replacing {
                true => "chevron-down",
                false => "chevron-right",
            };
            let label = t(cx, common::ACTION_TOGGLE_REPLACE_LABEL, &[]);
            tool_button("editor-find-replace-toggle", icon, label)
                .pressed(self.replacing)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.replacing = !this.replacing;
                        cx.notify();
                    })
                    .ok();
                })
        });
        let send = |event: PanelEvent| {
            let panel = cx.entity().downgrade();
            move |_: &mut Window, cx: &mut App| {
                panel.update(cx, |_, cx| cx.emit(event)).ok();
            }
        };
        let panel = cx.entity().downgrade();
        let bar = find_bar(
            "editor-find",
            self.field.input(),
            self.counter.clone(),
            labels,
        )
        .invalid(self.field.query(cx).invalid())
        .no_matches(self.none)
        .options(options, move |option, _, cx| {
            panel.update(cx, |this, cx| this.toggle(option, cx)).ok();
        })
        .on_next(send(PanelEvent::Next))
        .on_previous(send(PanelEvent::Previous))
        .on_close(send(PanelEvent::Close));
        let bar = bar.when_some(toggle, |bar, toggle| bar.child(toggle));
        // Built only while open.
        let widget = div().key_context(CONTEXT).child(bar).children(replace_row);
        mark("find-widget", widget).data("visible", "true")
    }
}

/// A view that opens the find panel over itself and answers it.
pub(crate) trait FindHost: Sized + 'static {
    fn slot(&mut self) -> &mut Option<(Entity<FindPanel>, Subscription)>;
    fn query_changed(&mut self, query: FindQuery, cx: &mut Context<Self>);
    fn step(&mut self, forward: bool, cx: &mut Context<Self>);
    fn counter(&self) -> String;
    /// Whether nothing matches.
    fn none(&self) -> bool;
    fn replaceable(&self) -> bool;
    /// Writes `with` over the current match, or over `all` of them.
    fn replace(&mut self, with: &str, all: bool, window: &mut Window, cx: &mut Context<Self>);
    /// Drops the marks and takes the focus back.
    fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

/// Opens the host's panel with `selected` in it, or focuses the open one.
pub(crate) fn open_panel<H: FindHost>(
    host: &mut H,
    selected: &str,
    replace: bool,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let panel = match host.slot() {
        Some((panel, _)) => panel.clone(),
        None => {
            let panel = cx.new(|cx| FindPanel::new(window, cx));
            let events = cx.subscribe_in(&panel, window, on_panel);
            *host.slot() = Some((panel.clone(), events));
            panel
        }
    };
    let replaceable = host.replaceable();
    panel.update(cx, |panel, cx| {
        panel.open(selected, replaceable, replace, window, cx)
    });
    cx.notify();
}

fn on_panel<H: FindHost>(
    host: &mut H,
    panel: &Entity<FindPanel>,
    event: &PanelEvent,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    match event {
        PanelEvent::Query => {
            let query = panel.read(cx).query(cx);
            host.query_changed(query, cx);
        }
        PanelEvent::Next => host.step(true, cx),
        PanelEvent::Previous => host.step(false, cx),
        PanelEvent::Replace | PanelEvent::ReplaceAll => {
            let with = panel.read(cx).replacement(cx);
            host.replace(&with, *event == PanelEvent::ReplaceAll, window, cx);
        }
        PanelEvent::Close => {
            *host.slot() = None;
            return host.closed(window, cx);
        }
    }
    let (counter, none) = (host.counter(), host.none());
    panel.update(cx, |panel, cx| panel.set_counter(counter, none, cx));
}

/// Hosts the panel in `$view`, which holds a `panel` and a `walk` and has `find`, `reveal` and
/// `clear_find`. `$query` searches and `$focus` takes the keys back.
macro_rules! find_host {
    ($view:ty, $query:expr, $focus:expr, $replaceable:expr, $replace:expr) => {
        impl $view {
            /// Selects the next or previous match, wrapping.
            pub fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
                self.walk.step(forward);
                self.reveal(cx);
            }

            /// Steps with the bar open, and counts there; false without a bar.
            pub(crate) fn step_open_bar(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
                let Some((panel, _)) = &self.panel else {
                    return false;
                };
                let panel = panel.clone();
                self.find_step(forward, cx);
                let (counter, none) = (self.find_counter(), self.walk.matches.is_empty());
                panel.update(cx, |panel, cx| panel.set_counter(counter, none, cx));
                true
            }

            /// The current match and the count, as "3/7".
            pub fn find_counter(&self) -> String {
                self.walk.counter()
            }
        }

        impl crate::find_panel::FindHost for $view {
            fn slot(&mut self) -> &mut Option<(Entity<FindPanel>, Subscription)> {
                &mut self.panel
            }

            fn query_changed(&mut self, query: FindQuery, cx: &mut Context<Self>) {
                let search: fn(&mut Self, FindQuery, &mut Context<Self>) = $query;
                search(self, query, cx);
            }

            fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
                self.find_step(forward, cx);
            }

            fn counter(&self) -> String {
                self.find_counter()
            }

            fn none(&self) -> bool {
                self.walk.matches.is_empty()
            }

            fn replaceable(&self) -> bool {
                let replaceable: fn(&Self) -> bool = $replaceable;
                replaceable(self)
            }

            fn replace(
                &mut self,
                with: &str,
                all: bool,
                window: &mut Window,
                cx: &mut Context<Self>,
            ) {
                let replace: fn(&mut Self, &str, bool, &mut Window, &mut Context<Self>) = $replace;
                replace(self, with, all, window, cx);
            }

            fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
                self.clear_find(cx);
                let focus: fn(&mut Self, &mut Window, &mut Context<Self>) = $focus;
                focus(self, window, cx);
            }
        }
    };
}
pub(crate) use find_host;
