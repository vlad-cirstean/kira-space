//! A searchable, capped option list: type to rank, Up and Down move, Enter picks, Escape clears
//! the text first and closes second, a long list shows `step` options and a show-more row.
//!
//! gpui-component's `Select` and `Combobox` own their popup and draw options without marks, and
//! neither caps a list or ranks by detail. This view is the body; the popup is `popover`.

use crate::ThumbsOf as _;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ElementId, Entity, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Pixels,
    Point, RenderOnce, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::dialog::Cancel;
use gpui_component::input::{InputState, MoveEnd, MoveHome};

use super::rank::{
    Capped, PickerGroup, PickerOption, Ranked, RankedOptions, rank_options, sectionize,
};
use crate::controls::{
    ButtonSize, ButtonVariant, DISABLED_ALPHA, Press, action_button, is_menu_key,
};
use crate::forms::{InputAppearance, form_input};
use crate::list::{NavAction, NavRow, navigate};
use crate::mark::{Widget, mark, text};
use crate::overlay::{DelayedTooltip as _, OptionState, option_row, tooltip_card, tooltip_of};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

type OnValue = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;
type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type Validate = Rc<dyn Fn(&str) -> Option<SharedString>>;
type DrawRow = Rc<dyn Fn(&PickerOption, bool, &mut Window, &mut App) -> AnyElement>;
type OnRowMenu = Rc<dyn Fn(&str, Point<Pixels>, &mut Window, &mut App)>;

/// A list whose rows the caller draws.
#[derive(Clone)]
struct Rows {
    /// Every row's test id; the option's value is `data-<attr>`.
    testid: SharedString,
    attr: SharedString,
    draw: DrawRow,
}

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
    /// Not yet drawn.
    fresh: bool,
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
    rows: Option<Rows>,
    unranked: bool,
    searchable: bool,
    autofocus: bool,
    search_id: Option<SharedString>,
    group_mark: Option<SharedString>,
    quiet_headings: bool,
    highlight: Option<SharedString>,
    first_active: bool,
    rest: usize,
    on_row_menu: Option<OnRowMenu>,
    max_height: Option<f32>,
    /// Set by the popup this list sits in; a pick runs it.
    pub(super) closes: Option<OnClose>,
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
        rows: None,
        unranked: false,
        searchable: true,
        autofocus: true,
        search_id: None,
        group_mark: None,
        quiet_headings: false,
        highlight: None,
        first_active: false,
        rest: 0,
        on_row_menu: None,
        max_height: None,
        closes: None,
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

    /// Draws each row. A row is `testid` with its value as `data-<attr>`; the pointer highlights
    /// it, and Home and End reach the ends. The draw is told whether the row is highlighted.
    #[must_use]
    pub fn rows(
        mut self,
        testid: impl Into<SharedString>,
        attr: impl Into<SharedString>,
        draw: impl Fn(&PickerOption, bool, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.rows = Some(Rows {
            testid: testid.into(),
            attr: attr.into(),
            draw: Rc::new(draw),
        });
        self
    }

    /// Lists the options as given: the caller filters by `on_query`.
    #[must_use]
    pub fn unranked(mut self) -> Self {
        self.unranked = true;
        self
    }

    /// `false` drops the search line; the list takes the keyboard itself.
    #[must_use]
    pub fn searchable(mut self, searchable: bool) -> Self {
        self.searchable = searchable;
        self
    }

    /// Leaves the keyboard where it is when first drawn.
    #[must_use]
    pub fn without_autofocus(mut self) -> Self {
        self.autofocus = false;
        self
    }

    /// The search's test id, instead of `<id>-search`.
    #[must_use]
    pub fn search_id(mut self, testid: impl Into<SharedString>) -> Self {
        self.search_id = Some(testid.into());
        self
    }

    /// Small grey group headings, for a list whose rows carry the weight.
    #[must_use]
    pub fn quiet_headings(mut self) -> Self {
        self.quiet_headings = true;
        self
    }

    /// The test id of each group heading.
    #[must_use]
    pub fn group_mark(mut self, testid: impl Into<SharedString>) -> Self {
        self.group_mark = Some(testid.into());
        self
    }

    /// The row highlighted when the list opens.
    #[must_use]
    pub fn highlight(mut self, value: impl Into<SharedString>) -> Self {
        self.highlight = Some(value.into());
        self
    }

    /// Opens with the first row highlighted, unchecked: a list shown in place.
    #[must_use]
    pub fn first_active(mut self) -> Self {
        self.first_active = true;
        self
    }

    /// `rows` leading options are actions beside the list: the highlight opens and returns on
    /// the row after them, and only a key or the pointer reaches them. Alone, they do not hide
    /// the empty line.
    #[must_use]
    pub fn rest_from(mut self, rows: usize) -> Self {
        self.rest = rows;
        self
    }

    /// A row's menu: right click, `Shift+F10` or the menu key.
    #[must_use]
    pub fn on_row_menu(
        mut self,
        f: impl Fn(&str, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_row_menu = Some(Rc::new(f));
        self
    }

    /// Sizes to its rows up to `height`, instead of filling its parent.
    #[must_use]
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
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
    text(option.label.clone())
        .highlights(ranked.ranges.iter().map(|r| (r.clone(), bold)))
        .mark_highlights("text-mark")
}

/// The frame of one suggestion row.
fn row_frame(id: ElementId, state: OptionState, pick: Press) -> gpui::Stateful<gpui::Div> {
    option_row(id, state, Some(pick))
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
        let searchable = self.searchable;
        let autofocus = self.autofocus;
        let state = window.use_keyed_state(id.clone(), cx, move |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            let focus = cx.focus_handle();
            if autofocus && searchable {
                input.update(cx, |input, cx| input.focus(window, cx));
            } else if autofocus {
                window.focus(&focus, cx);
            }
            ComboState {
                input,
                cap: Capped::new(step),
                query: SharedString::default(),
                active: None,
                scroll: ScrollHandle::new(),
                focus,
                ranked: None,
                fresh: true,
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
        let rest = self.rest;
        let ranked = state.update(cx, |s, _| {
            if s.query != query {
                s.query = query.clone();
                s.cap.reset();
                s.active = (rest > 0 || !query.trim().is_empty()).then_some(rest);
            }
            if let Some(kept) = &s.ranked
                && Rc::ptr_eq(&kept.options, &self.options)
                && kept.query == query
                && kept.groups == self.groups
                && kept.recent == self.recent
            {
                return kept.result.clone();
            }
            let needle = if self.unranked { "" } else { &query };
            let result = Rc::new(rank_options(
                &self.options,
                &self.groups,
                needle,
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
        if state.read(cx).fresh {
            let at = self.highlight.as_ref().and_then(|value| {
                let mut shown = ranked.ordered.iter();
                shown.position(|r| self.options[r.index].value == *value)
            });
            state.update(cx, |s, _| {
                s.fresh = false;
                s.active = at
                    .or(s.active)
                    .or_else(|| self.first_active.then_some(rest));
                if let Some(at) = at {
                    s.scroll.scroll_to_item(at);
                }
            });
        }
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
            let closes = self.closes.clone();
            Rc::new(move |at, window, cx| {
                let close = |window: &mut Window, cx: &mut App| {
                    if let Some(f) = &closes {
                        f(window, cx);
                    }
                };
                if let Some(r) = shown.get(at) {
                    let option = &options[r.index];
                    if !option.disabled {
                        close(window, cx);
                        if let Some(f) = &on_select {
                            f(&option.value, window, cx);
                        }
                    }
                } else if !error && let Some(f) = &on_custom {
                    close(window, cx);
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
                    // The web's heading takes no style of its own: its selector misses the label.
                    let heading = div()
                        .px(px(lengths::S_2))
                        .pt(px(lengths::S_2))
                        .text_scale(TextSize::Md)
                        .text_color(colours::FG.hsla())
                        .when(self.quiet_headings, |el| {
                            el.px(px(lengths::S_4))
                                .text_scale(TextSize::Sm)
                                .text_color(colours::FG_SUBTLE.hsla())
                        })
                        .child(text(label));
                    list = list.child(match &self.group_mark {
                        Some(testid) => mark(testid.clone(), heading)
                            .data("slot", "command-group-heading")
                            .into_any_element(),
                        None => heading.into_any_element(),
                    });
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
                    let shown = OptionState {
                        active: on,
                        disabled: option.disabled,
                        ..OptionState::default()
                    };
                    let press: Press = Rc::new(move |window, cx| pick(index, window, cx));
                    if let Some(rows) = &self.rows {
                        let element =
                            ElementId::Name(format!("{}-opt-{}", self.testid, r.index).into());
                        let content = (rows.draw)(option, on, window, cx);
                        let (hover, menu) = (state.clone(), self.on_row_menu.clone());
                        let value = option.value.clone();
                        // `block`: the drawn content sizes itself, not as a flex item.
                        let row = option_row(element, shown, Some(press))
                            .block()
                            .flex_none()
                            .px(px(lengths::S_4))
                            .py(px(lengths::S_1))
                            .on_hover(move |over, _, cx| {
                                if *over {
                                    hover.update(cx, |s, cx| {
                                        s.active = Some(index);
                                        cx.notify();
                                    });
                                }
                            })
                            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                if let Some(f) = &menu {
                                    cx.stop_propagation();
                                    f(&value, event.position, window, cx);
                                }
                            })
                            .child(content);
                        let testid = option.testid.clone().unwrap_or_else(|| rows.testid.clone());
                        let mut marked = mark(testid, row)
                            .data(&rows.attr, option.value.clone())
                            .highlighted(on)
                            .widget(Widget {
                                role: Some(gpui::Role::ListBoxOption),
                                ..Widget::default()
                            });
                        if self.highlight.as_ref() == Some(&option.value) {
                            marked = marked.data("selected", "true");
                        }
                        list = list.child(marked);
                        continue;
                    }
                    let mut row = row_frame(
                        ElementId::Name(format!("{}-opt-{}", self.testid, r.index).into()),
                        shown,
                        press,
                    )
                    .text_color(colours::FG.hsla());
                    let mut head = vec![
                        mark(
                            format!("{}-name", self.testid),
                            div().truncated(Truncate::End).child(label_text(option, &r)),
                        )
                        .into_any_element(),
                    ];
                    if let Some(detail) = &option.detail {
                        let detail = div()
                            .truncated(Truncate::End)
                            .flex_1()
                            .text_scale(TextSize::Sm)
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(detail.clone()));
                        head.push(detail.into_any_element());
                    }
                    if option.current {
                        let current = div()
                            .flex_none()
                            .text_scale(TextSize::Sm)
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(self.labels.current.clone()));
                        head.push(current.into_any_element());
                    }
                    row = match &option.subtitle {
                        // Two lines: the row grows past one line's height.
                        Some(subtitle) => {
                            let head = div()
                                .flex()
                                .items_center()
                                .min_w_0()
                                .gap(px(lengths::S_3))
                                .children(head);
                            let second = div()
                                .truncated(Truncate::End)
                                .text_scale(TextSize::Sm)
                                .text_color(colours::FG_MUTED.hsla())
                                .child(text(subtitle.clone()));
                            let column = div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .child(head)
                                .child(second);
                            row.h_auto().py(px(lengths::S_3)).child(column)
                        }
                        None => row.children(head),
                    };
                    if let Some(tip) = &option.tip {
                        row = row.delayed_tooltip(tooltip_of(tooltip_card(tip.clone())));
                    }
                    let mut row = mark(format!("{}-option-{}", self.testid, option.value), row)
                        .data("value", option.value.clone())
                        .highlighted(on)
                        .selected(on)
                        .flag("current", option.current)
                        .widget(Widget {
                            disabled: option.disabled,
                            role: Some(gpui::Role::ListBoxOption),
                            ..Widget::default()
                        });
                    // The web states `data-disabled` only on a disabled row.
                    if option.disabled {
                        row = row.alpha(DISABLED_ALPHA).flag("disabled", true);
                    }
                    list = list.child(row);
                }
            }
            if show_custom {
                children.push(child);
                let on = active == Some(at);
                let pick = pick.clone();
                let index = at;
                let label = self.custom_label.clone().unwrap_or_default();
                let state = OptionState {
                    active: on,
                    ..OptionState::default()
                };
                let press: Press = Rc::new(move |window, cx| pick(index, window, cx));
                let id = ElementId::Name(format!("{}-custom", self.testid).into());
                let mut row = row_frame(id, state, press).child(text(format!("{label} “{typed}”")));
                if let Some(error) = &custom_error {
                    row = row
                        .text_color(colours::ERROR.hsla())
                        .child(mark(format!("{}-error", self.testid), text(error.clone())));
                }
                list = list.child(mark(format!("{}-custom", self.testid), row).selected(on));
            }
            mark(format!("{}-scroll", self.testid), list.thumbs_of(&scroll)).scroll(&scroll)
        };

        let mut frame = div()
            .id(ElementId::Name(format!("{}-frame", self.testid).into()))
            .flex()
            .flex_col()
            .min_h_0()
            .map(|frame| match self.max_height {
                Some(height) => frame.max_h(px(height)),
                None => frame.size_full(),
            })
            .children(self.searchable.then(|| {
                let testid = self
                    .search_id
                    .clone()
                    .unwrap_or_else(|| format!("{}-search", self.testid).into());
                div()
                    .p(px(lengths::S_2))
                    .pb_0()
                    .child(form_input(testid, &input).appearance(InputAppearance::Search))
            }))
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
        } else if rows <= self.rest {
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

        let row_menu = self
            .on_row_menu
            .clone()
            .zip(active.and_then(|at| shown.get(at).zip(children.get(at))))
            .map(|(menu, (r, child))| {
                let value = options[r.index].value.clone();
                (menu, value, *child)
            });
        let keys = Keys {
            ends: self.rows.is_some(),
            row_menu,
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
        // The search binds Home and End to its caret, ahead of any key listener.
        if self.rows.is_some() {
            let (top, end) = (keys.clone(), keys.clone());
            frame = frame
                .capture_action(move |_: &MoveHome, _, cx| top.jump("home", cx))
                .capture_action(move |_: &MoveEnd, _, cx| end.jump("end", cx));
        }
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

#[derive(Clone)]
struct Keys {
    /// Home and End move the highlight, not the caret.
    ends: bool,
    /// The highlighted row's menu: its value and list child.
    row_menu: Option<(OnRowMenu, SharedString, usize)>,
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
    /// The first row brings its group heading into view.
    fn jump(&self, key: &str, cx: &mut App) {
        cx.stop_propagation();
        if let NavAction::Move(to) = navigate(&self.order, self.active, key, false) {
            self.state.update(cx, |s, cx| {
                s.active = Some(to);
                s.scroll
                    .scroll_to_item(if to == 0 { 0 } else { self.children[to] });
                cx.notify();
            });
        }
    }

    fn key_down(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let stroke = &event.keystroke;
        if stroke.modifiers.control || stroke.modifiers.platform || stroke.modifiers.alt {
            return;
        }
        if is_menu_key(stroke)
            && let Some((menu, value, child)) = &self.row_menu
        {
            let scroll = self.state.read(cx).scroll.clone();
            if let Some(row) = scroll.bounds_for_item(*child) {
                menu(value, row.center(), window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let ends = self.ends && matches!(stroke.key.as_str(), "home" | "end");
        match stroke.key.as_str() {
            key if (ends || matches!(key, "down" | "up")) && !self.order.is_empty() => {
                self.jump(key, cx);
            }
            "enter" => {
                if let Some(at) = self.active {
                    (self.pick)(at, window, cx);
                    cx.stop_propagation();
                }
            }
            "escape" => {
                if !self.query {
                    self.input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                } else if let Some(close) = &self.on_close {
                    close(window, cx);
                } else {
                    // With nothing to clear, the popup around it takes the key.
                    return;
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}
