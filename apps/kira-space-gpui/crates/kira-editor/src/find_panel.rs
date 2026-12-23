//! The find bar with its three toggles, shared by the editor and the diff.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_i18n::messages::catalog::workbench;
use kira_ui::controls::action_button;
use kira_ui::panel::{FindLabels, find_bar};

use crate::FindQuery;

/// The context of the find input, for the key that opens find.
pub(crate) const CONTEXT: &str = "KiraFind";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelEvent {
    Query,
    Next,
    Previous,
    Close,
}

#[derive(Clone, Copy)]
enum Toggle {
    Case,
    Word,
    Regex,
}

pub(crate) struct FindPanel {
    input: Entity<InputState>,
    query: FindQuery,
    counter: SharedString,
    _changes: Subscription,
}

impl EventEmitter<PanelEvent> for FindPanel {}

impl FindPanel {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let changes = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.query.text = input.read(cx).value().to_string();
                cx.emit(PanelEvent::Query);
            }
        });
        Self {
            input,
            query: FindQuery::default(),
            counter: SharedString::default(),
            _changes: changes,
        }
    }

    pub(crate) fn query(&self) -> FindQuery {
        self.query.clone()
    }

    /// Focuses the input, filled with a one line selection.
    pub(crate) fn open(&mut self, selected: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !selected.is_empty() && !selected.contains('\n') {
            self.query.text = selected.to_owned();
            let value = self.query.text.clone();
            self.input
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.emit(PanelEvent::Query);
    }

    pub(crate) fn set_counter(&mut self, counter: String, cx: &mut Context<Self>) {
        self.counter = counter.into();
        cx.notify();
    }

    fn toggle(&mut self, toggle: Toggle, cx: &mut Context<Self>) {
        let on = match toggle {
            Toggle::Case => &mut self.query.match_case,
            Toggle::Word => &mut self.query.whole_word,
            Toggle::Regex => &mut self.query.regex,
        };
        *on = !*on;
        cx.emit(PanelEvent::Query);
        cx.notify();
    }
}

impl Render for FindPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let labels = FindLabels::new(
            t(cx, common::ACTION_PREVIOUS_MATCH_LABEL, &[]),
            t(cx, common::ACTION_NEXT_MATCH_LABEL, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        );
        let toggles = [
            (
                "case",
                Toggle::Case,
                self.query.match_case,
                workbench::SEARCH_MATCH_CASE_LABEL,
            ),
            (
                "word",
                Toggle::Word,
                self.query.whole_word,
                workbench::SEARCH_WHOLE_WORD_LABEL,
            ),
            (
                "regex",
                Toggle::Regex,
                self.query.regex,
                workbench::SEARCH_REGEX_LABEL,
            ),
        ];
        let buttons: Vec<_> = toggles
            .into_iter()
            .map(|(id, toggle, on, label)| {
                let panel = cx.entity().downgrade();
                action_button(format!("editor-find-{id}"))
                    .label(t(cx, label, &[]))
                    .pressed(on)
                    .on_press(move |_, cx| {
                        panel.update(cx, |this, cx| this.toggle(toggle, cx)).ok();
                    })
            })
            .collect();
        let send = |event: PanelEvent| {
            let panel = cx.entity().downgrade();
            move |_: &mut Window, cx: &mut gpui::App| {
                panel.update(cx, |_, cx| cx.emit(event)).ok();
            }
        };
        let bar = find_bar("editor-find", &self.input, self.counter.clone(), labels)
            .on_next(send(PanelEvent::Next))
            .on_previous(send(PanelEvent::Previous))
            .on_close(send(PanelEvent::Close));
        div()
            .key_context(CONTEXT)
            .flex()
            .items_center()
            .child(div().flex_1().child(bar))
            .children(buttons)
    }
}

/// A view that opens the find panel over itself and answers it.
pub(crate) trait FindHost: Sized + 'static {
    fn slot(&mut self) -> &mut Option<(Entity<FindPanel>, Subscription)>;
    fn query_changed(&mut self, query: FindQuery, cx: &mut Context<Self>);
    fn step(&mut self, forward: bool, cx: &mut Context<Self>);
    fn counter(&self) -> String;
    /// Drops the marks and takes the focus back.
    fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

/// Opens the host's panel with `selected` in it, or focuses the open one.
pub(crate) fn open_panel<H: FindHost>(
    host: &mut H,
    selected: &str,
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
    panel.update(cx, |panel, cx| panel.open(selected, window, cx));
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
            let query = panel.read(cx).query();
            host.query_changed(query, cx);
        }
        PanelEvent::Next => host.step(true, cx),
        PanelEvent::Previous => host.step(false, cx),
        PanelEvent::Close => {
            *host.slot() = None;
            return host.closed(window, cx);
        }
    }
    let counter = host.counter();
    panel.update(cx, |panel, cx| panel.set_counter(counter, cx));
}

/// Hosts the panel in `$view`, which holds a `panel` and a `walk` and has `find`, `reveal` and
/// `clear_find`. `$query` searches and `$focus` takes the keys back.
macro_rules! find_host {
    ($view:ty, $query:expr, $focus:expr) => {
        impl $view {
            /// Selects the next or previous match, wrapping.
            pub fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
                self.walk.step(forward);
                self.reveal(cx);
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

            fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
                self.clear_find(cx);
                let focus: fn(&mut Self, &mut Window, &mut Context<Self>) = $focus;
                focus(self, window, cx);
            }
        }
    };
}
pub(crate) use find_host;
