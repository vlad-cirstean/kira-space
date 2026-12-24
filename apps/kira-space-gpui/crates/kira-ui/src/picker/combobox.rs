//! A searchable, capped option list: type to rank, Up and Down move, Enter picks, Escape clears
//! the text first and closes second, a long list shows `step` options and a show-more row.
//!
//! gpui-component's `Select` and `Combobox` own their popup and draw options without marks, and
//! neither caps a list or ranks by detail. This view is the body; the popup is `popover`.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ElementId, Entity, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, RenderOnce,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::dialog::Cancel;
use gpui_component::input::InputState;

use super::rank::{
    Capped, PickerGroup, PickerOption, Ranked, RankedOptions, rank_options, sectionize,
};
use crate::controls::{ButtonSize, ButtonVariant, action_button};
use crate::forms::form_input;
use crate::list::{NavAction, NavRow, navigate};
use crate::mark::{Widget, mark, text};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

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
    /// The last ranking, kept until the query or what it ranks changes.
    ranked: Option<Ranking>,
}

struct Ranking {
    options: Rc<Vec<PickerOption>>,
    groups: Vec<PickerGroup>,
    recent: Vec<SharedString>,
    query: SharedString,
    result: Rc<RankedOptions>,
}

/// Texts of the widget's own controls.
#[derive(Clone, Debug)]
pub struct ComboboxLabels {
    /// The show-more row.
    pub more: SharedString,
    /// The badge of the current option.
    pub current: SharedString,
}

impl ComboboxLabels {
    pub fn new(more: impl Into<SharedString>, current: impl Into<SharedString>) -> Self {
        Self {
            more: more.into(),
            current: current.into(),
        }
    }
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
    labels: ComboboxLabels,
    custom_label: Option<SharedString>,
    validate: Option<Validate>,
    on_select: Option<OnValue>,
    on_custom: Option<OnValue>,
    on_close: Option<OnClose>,
    on_query: Option<OnValue>,
    top: Option<AnyElement>,
}

/// A combobox over `options`. Its test id is the body's; rows are `<id>-option-<value>`, the search
/// is `<id>-search`, the show-more row `<id>-more`, the empty line `<id>-empty` and a failed list
/// `<id>-failed`.
///
/// Pass options as a shared `Rc` that changes only when they do: the ranking is kept per `Rc`.
pub fn combobox(
    testid: impl Into<SharedString>,
    options: impl Into<Rc<Vec<PickerOption>>>,
    labels: ComboboxLabels,
) -> Combobox {
    Combobox {
        testid: testid.into(),
        placeholder: SharedString::default(),
        options: options.into(),
        groups: Vec::new(),
        recent: Vec::new(),
        step: 50,
        loading: None,
        error: None,
        empty: SharedString::default(),
        labels,
        custom_label: None,
        validate: None,
        on_select: None,
        on_custom: None,
        on_close: None,
        on_query: None,
        top: None,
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

    /// Hears each change of the typed query.
    #[must_use]
    pub fn on_query(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_query = Some(Rc::new(f));
        self
    }

    /// Drawn between the search and the list.
    #[must_use]
    pub fn top(mut self, element: impl IntoElement) -> Self {
        self.top = Some(element.into_any_element());
        self
    }

    on_select_method!();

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
    text(option.label.clone())
        .highlights(ranked.ranges.iter().map(|r| (r.clone(), bold)))
        .mark_highlights("text-mark")
}

/// The frame of one suggestion row.
fn row_frame(id: ElementId) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(lengths::S_3))
        .h(px(lengths::ROW_HEIGHT))
        .px(px(lengths::S_4))
        .text_scale(TextSize::Md)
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
                ranked: None,
            }
        });
        let (input, query) = {
            let s = state.read(cx);
            (s.input.clone(), s.input.read(cx).value())
        };
        if let Some(f) = self.on_query.clone()
            && state.read(cx).query != query
        {
            let query = query.clone();
            window.defer(cx, move |window, cx| f(&query, window, cx));
        }
        let ranked = state.update(cx, |s, _| {
            if s.query != query {
                s.query = query.clone();
                s.cap.reset();
                s.active = (!query.trim().is_empty()).then_some(0);
            }
            if let Some(kept) = &s.ranked
                && Rc::ptr_eq(&kept.options, &self.options)
                && kept.query == query
                && kept.groups == self.groups
                && kept.recent == self.recent
            {
                return kept.result.clone();
            }
            let result = Rc::new(rank_options(
                &self.options,
                &self.groups,
                &query,
                &self.recent,
            ));
            s.ranked = Some(Ranking {
                options: self.options.clone(),
                groups: self.groups.clone(),
                recent: self.recent.clone(),
                query: query.clone(),
                result: result.clone(),
            });
            result
        });
        let typed = query.trim().to_owned();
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
        // Keyboard order: the shown options, then the custom row. Keys skip a disabled option.
        let mut order: Vec<NavRow> = shown
            .iter()
            .map(|r| NavRow {
                disabled: self.options[r.index].disabled,
                ..NavRow::default()
            })
            .collect();
        order.extend(show_custom.then(NavRow::default));
        let rows = order.len();
        let active = active.filter(|_| rows > 0).map(|at| {
            let at = at.min(rows - 1);
            if order[at].disabled {
                order.iter().position(|r| !r.disabled).unwrap_or(at)
            } else {
                at
            }
        });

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

        // The list child each row is: group headings are children too.
        let mut children = Vec::with_capacity(rows);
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
            let mut child = 0;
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
                    child += 1;
                }
                for r in section.options {
                    let option = &options[r.index];
                    let index = at;
                    at += 1;
                    children.push(child);
                    child += 1;
                    let on = active == Some(index);
                    let pick = pick.clone();
                    let mut row = row_frame(ElementId::Name(
                        format!("{}-opt-{}", self.testid, r.index).into(),
                    ))
                    .role(gpui::Role::ListBoxOption)
                    .aria_selected(on)
                    .text_color(if option.disabled {
                        colours::FG_SUBTLE.hsla()
                    } else {
                        colours::FG.hsla()
                    })
                    .child(mark(
                        format!("{}-name", self.testid),
                        div().truncated(Truncate::End).child(label_text(option, &r)),
                    ));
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
                                .child(text(self.labels.current.clone())),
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
                children.push(child);
                let on = active == Some(at);
                let pick = pick.clone();
                let index = at;
                let label = self.custom_label.clone().unwrap_or_default();
                let mut row = row_frame(ElementId::Name(format!("{}-custom", self.testid).into()))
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
                    .child(form_input(format!("{}-search", self.testid), &input)),
            )
            .children(self.top)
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
                    action_button(format!("{}-more", self.testid))
                        .label(self.labels.more.clone())
                        .variant(ButtonVariant::LinkMeta)
                        .size(ButtonSize::Inline)
                        .data("hidden", hidden.to_string())
                        .on_press(move |_, cx| {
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
            order,
            children,
            active,
            pick,
            query: typed.is_empty(),
            input: input.clone(),
            on_close: self.on_close.clone(),
        };
        let focus = state.read(cx).focus.clone();
        let cancel = (!typed.is_empty()).then(|| input.clone());
        mark(
            self.testid.clone(),
            frame
                // A popover or dialog binds Escape to `Cancel`: typed text goes first.
                .on_action(move |_: &Cancel, window, cx| match &cancel {
                    Some(input) => input.update(cx, |input, cx| input.set_value("", window, cx)),
                    None => cx.propagate(),
                })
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
    order: Vec<NavRow>,
    children: Vec<usize>,
    active: Option<usize>,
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
            key @ ("down" | "up") if !self.order.is_empty() => {
                if let NavAction::Move(to) = navigate(&self.order, self.active, key, false) {
                    self.state.update(cx, |s, cx| {
                        s.active = Some(to);
                        // The first row brings its group heading into view.
                        s.scroll
                            .scroll_to_item(if to == 0 { 0 } else { self.children[to] });
                        cx.notify();
                    });
                }
                cx.stop_propagation();
            }
            "enter" => {
                if let Some(at) = self.active {
                    (self.pick)(at, window, cx);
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
