//! A searchable, capped option list: type to rank, Up and Down move, Enter picks, Escape clears
//! the text first and closes second, a long list shows `step` options and a show-more row.
//!
//! gpui-component's `Select` and `Combobox` own their popup and draw options without marks, and
//! neither caps a list or ranks by detail. This view is the body; the popup is `popover`.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, ElementId, Entity, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, RenderOnce,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::input::InputState;

use super::rank::{Capped, PickerGroup, PickerOption, Ranked, rank_options, sectionize};
use crate::mark::{Widget, mark, text};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};
use crate::widgets::{button, text_input};

type OnValue = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;
type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type Validate = Rc<dyn Fn(&str) -> Option<SharedString>>;

struct ComboState {
    input: Entity<InputState>,
    cap: Capped,
    query: SharedString,
    /// The highlighted row: none until a key or typing moves it, as on the web.
    active: Option<usize>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

#[derive(IntoElement)]
pub struct Combobox {
    testid: SharedString,
    placeholder: SharedString,
    options: Rc<Vec<PickerOption>>,
    groups: Vec<PickerGroup>,
    recent: Vec<SharedString>,
    step: usize,
    loading: Option<SharedString>,
    error: Option<SharedString>,
    empty: SharedString,
    more_label: SharedString,
    current_label: SharedString,
    custom_label: Option<SharedString>,
    validate: Option<Validate>,
    on_select: Option<OnValue>,
    on_custom: Option<OnValue>,
    on_close: Option<OnClose>,
}

/// A combobox over `options`. Its test id is the body's; rows are `<id>-option-<value>`, the search
/// is `<id>-search`, the show-more row `<id>-more`, the empty line `<id>-empty` and a failed list
/// `<id>-failed`.
pub fn combobox(testid: impl Into<SharedString>, options: Vec<PickerOption>) -> Combobox {
    Combobox {
        testid: testid.into(),
        placeholder: SharedString::default(),
        options: Rc::new(options),
        groups: Vec::new(),
        recent: Vec::new(),
        step: 50,
        loading: None,
        error: None,
        empty: SharedString::default(),
        more_label: "Show more".into(),
        current_label: "Current".into(),
        custom_label: None,
        validate: None,
        on_select: None,
        on_custom: None,
        on_close: None,
    }
}

impl Combobox {
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    #[must_use]
    pub fn groups(mut self, groups: Vec<PickerGroup>) -> Self {
        self.groups = groups;
        self
    }

    /// Values picked lately, newest first; an empty query lists them after the current one.
    #[must_use]
    pub fn recent(mut self, recent: Vec<SharedString>) -> Self {
        self.recent = recent;
        self
    }

    #[must_use]
    pub fn step(mut self, step: usize) -> Self {
        self.step = step.max(1);
        self
    }

    /// The loading line, shown while there is nothing to list.
    #[must_use]
    pub fn loading(mut self, text: impl Into<SharedString>) -> Self {
        self.loading = Some(text.into());
        self
    }

    #[must_use]
    pub fn error(mut self, text: impl Into<SharedString>) -> Self {
        self.error = Some(text.into());
        self
    }

    /// The line shown when no option is left.
    #[must_use]
    pub fn empty(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = text.into();
        self
    }

    #[must_use]
    pub fn more_label(mut self, text: impl Into<SharedString>) -> Self {
        self.more_label = text.into();
        self
    }

    /// The badge text of the current option.
    #[must_use]
    pub fn current_label(mut self, text: impl Into<SharedString>) -> Self {
        self.current_label = text.into();
        self
    }

    /// Offers the typed text as an option labelled `label`, unless an option has that label.
    #[must_use]
    pub fn custom(
        mut self,
        label: impl Into<SharedString>,
        validate: impl Fn(&str) -> Option<SharedString> + 'static,
        on_custom: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.custom_label = Some(label.into());
        self.validate = Some(Rc::new(validate));
        self.on_custom = Some(Rc::new(on_custom));
        self
    }

    #[must_use]
    pub fn on_select(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Escape with no text typed.
    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

fn label_text(option: &PickerOption, ranked: &Ranked) -> impl IntoElement {
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };
    text(option.label.clone()).highlights(ranked.ranges.iter().map(|r| (r.clone(), bold)))
}

impl RenderOnce for Combobox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(self.testid.clone());
        let placeholder = self.placeholder.clone();
        let step = self.step;
        let state = window.use_keyed_state(id.clone(), cx, move |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            input.update(cx, |input, cx| input.focus(window, cx));
            ComboState {
                input,
                cap: Capped::new(step),
                query: SharedString::default(),
                active: None,
                scroll: ScrollHandle::new(),
                focus: cx.focus_handle(),
            }
        });
        let (input, query) = {
            let s = state.read(cx);
            (s.input.clone(), s.input.read(cx).value())
        };
        state.update(cx, |s, _| {
            if s.query != query {
                s.query = query.clone();
                s.cap.reset();
                s.active = (!query.trim().is_empty()).then_some(0);
            }
        });
        let typed = query.trim().to_owned();
        let ranked = rank_options(&self.options, &self.groups, &query, &self.recent);
        let total = ranked.ordered.len();
        let (cap, active, scroll) = {
            let s = state.read(cx);
            (s.cap, s.active, s.scroll.clone())
        };
        let shown: Vec<Ranked> = ranked.ordered.iter().take(cap.cap).cloned().collect();
        let hidden = cap.hidden(total);
        let show_custom = self.custom_label.is_some() && !typed.is_empty() && !ranked.exact;
        let custom_error = self
            .validate
            .as_ref()
            .filter(|_| show_custom)
            .and_then(|v| v(&typed));
        // Keyboard order: the shown options, then the custom row.
        let rows = shown.len() + usize::from(show_custom);
        let active = active.filter(|_| rows > 0).map(|at| at.min(rows - 1));

        let options = self.options.clone();
        let pick: Pick = {
            let (shown, options) = (shown.clone(), options.clone());
            let (on_select, on_custom) = (self.on_select.clone(), self.on_custom.clone());
            let (typed, error) = (typed.clone(), custom_error.is_some());
            Rc::new(move |at, window, cx| {
                if let Some(r) = shown.get(at) {
                    let option = &options[r.index];
                    if !option.disabled
                        && let Some(f) = &on_select
                    {
                        f(&option.value, window, cx);
                    }
                } else if !error && let Some(f) = &on_custom {
                    f(&typed, window, cx);
                }
            })
        };

        let body = {
            let sections = sectionize(&shown, &options, &self.groups);
            let mut list = div()
                .id(ElementId::Name(format!("{}-list", self.testid).into()))
                .flex()
                .flex_col()
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(&scroll);
            let mut at = 0;
            for section in sections {
                if let Some(label) = section.label.filter(|_| ranked.grouped) {
                    list = list.child(
                        div()
                            .px(px(lengths::S_4))
                            .h(px(lengths::H_SM))
                            .text_scale(TextSize::Xs)
                            .text_color(colours::FG_SUBTLE.hsla())
                            .child(text(label)),
                    );
                }
                for r in section.options {
                    let option = &options[r.index];
                    let index = at;
                    at += 1;
                    let on = active == Some(index);
                    let pick = pick.clone();
                    let mut row = div()
                        .id(ElementId::Name(
                            format!("{}-opt-{}", self.testid, r.index).into(),
                        ))
                        .role(gpui::Role::ListBoxOption)
                        .aria_selected(on)
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_3))
                        .h(px(lengths::ROW_HEIGHT))
                        .px(px(lengths::S_4))
                        .text_scale(TextSize::Md)
                        .text_color(if option.disabled {
                            colours::FG_SUBTLE.hsla()
                        } else {
                            colours::FG.hsla()
                        })
                        .child(div().truncated(Truncate::End).child(label_text(option, &r)));
                    if let Some(detail) = &option.detail {
                        row = row.child(
                            div()
                                .truncated(Truncate::End)
                                .flex_1()
                                .text_scale(TextSize::Sm)
                                .text_color(colours::FG_MUTED.hsla())
                                .child(text(detail.clone())),
                        );
                    }
                    if option.current {
                        row = row.child(
                            div()
                                .flex_none()
                                .text_scale(TextSize::Sm)
                                .text_color(colours::FG_MUTED.hsla())
                                .child(text(self.current_label.clone())),
                        );
                    }
                    if on {
                        row = row.bg(colours::SELECT.hsla());
                    }
                    list = list.child(
                        mark(
                            format!("{}-option-{}", self.testid, option.value),
                            row.on_click(move |_, window, cx| pick(index, window, cx)),
                        )
                        .data("value", option.value.clone())
                        .highlighted(on)
                        .selected(on)
                        .flag("current", option.current)
                        .flag("disabled", option.disabled)
                        .widget(Widget {
                            disabled: option.disabled,
                            role: Some(gpui::Role::ListBoxOption),
                            ..Widget::default()
                        }),
                    );
                }
            }
            if show_custom {
                let on = active == Some(at);
                let pick = pick.clone();
                let index = at;
                let label = self.custom_label.clone().unwrap_or_default();
                let mut row = div()
                    .id(ElementId::Name(format!("{}-custom", self.testid).into()))
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_3))
                    .h(px(lengths::ROW_HEIGHT))
                    .px(px(lengths::S_4))
                    .text_scale(TextSize::Md)
                    .child(text(format!("{label} “{typed}”")));
                if on {
                    row = row.bg(colours::SELECT.hsla());
                }
                if let Some(error) = &custom_error {
                    row = row
                        .text_color(colours::ERROR.hsla())
                        .child(mark(format!("{}-error", self.testid), text(error.clone())));
                }
                list = list.child(
                    mark(
                        format!("{}-custom", self.testid),
                        row.on_click(move |_, window, cx| pick(index, window, cx)),
                    )
                    .selected(on),
                );
            }
            list
        };

        let mut frame = div()
            .id(ElementId::Name(format!("{}-frame", self.testid).into()))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .p(px(lengths::S_3))
                    .child(text_input(format!("{}-search", self.testid), &input)),
            )
            .child(body);
        let status = |name: &str, text_: SharedString, tone: gpui::Hsla| {
            mark(
                format!("{}-{name}", self.testid),
                div()
                    .p(px(lengths::S_4))
                    .text_color(tone)
                    .child(text(text_)),
            )
        };
        if let Some(message) = &self.error {
            frame = frame.child(status("failed", message.clone(), colours::ERROR.hsla()));
        } else if rows == 0 {
            if let Some(loading) = &self.loading {
                frame = frame.child(status("loading", loading.clone(), colours::FG_MUTED.hsla()));
            } else if !self.empty.is_empty() {
                frame = frame.child(status(
                    "empty",
                    self.empty.clone(),
                    colours::FG_MUTED.hsla(),
                ));
            }
        }
        if hidden > 0 {
            let more = state.clone();
            frame = frame.child(
                div().p(px(lengths::S_3)).child(
                    button(format!("{}-more", self.testid), self.more_label.clone())
                        .data("hidden", hidden.to_string())
                        .on_click(move |_, _, cx| {
                            more.update(cx, |s, cx| {
                                s.cap.show_more();
                                cx.notify();
                            });
                        }),
                ),
            );
        }

        let keys = Keys {
            state: state.clone(),
            rows,
            pick,
            query: typed.is_empty(),
            input: input.clone(),
            on_close: self.on_close.clone(),
        };
        let focus = state.read(cx).focus.clone();
        mark(
            self.testid.clone(),
            frame
                .track_focus(&focus)
                .capture_key_down(move |event, window, cx| keys.key_down(event, window, cx)),
        )
        .widget(Widget {
            role: Some(gpui::Role::ComboBox),
            ..Widget::default()
        })
    }
}

struct Keys {
    state: Entity<ComboState>,
    rows: usize,
    pick: Pick,
    /// No text typed.
    query: bool,
    input: Entity<InputState>,
    on_close: Option<OnClose>,
}

impl Keys {
    fn key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let stroke = &event.keystroke;
        if stroke.modifiers.control || stroke.modifiers.platform || stroke.modifiers.alt {
            return;
        }
        match stroke.key.as_str() {
            "down" | "up" if self.rows > 0 => {
                let down = stroke.key == "down";
                self.state.update(cx, |s, cx| {
                    let at = match (s.active, down) {
                        (None, _) => 0,
                        (Some(at), true) => (at + 1).min(self.rows - 1),
                        (Some(at), false) => at.saturating_sub(1),
                    };
                    s.active = Some(at);
                    s.scroll.scroll_to_item(at);
                    cx.notify();
                });
                cx.stop_propagation();
            }
            "enter" if self.rows > 0 => {
                if let Some(at) = self.state.read(cx).active {
                    (self.pick)(at.min(self.rows - 1), window, cx);
                    cx.stop_propagation();
                }
            }
            "escape" => {
                if self.query {
                    if let Some(close) = &self.on_close {
                        close(window, cx);
                    }
                } else {
                    self.input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}
