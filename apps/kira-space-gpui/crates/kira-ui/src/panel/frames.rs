//! Panel, status bar, settings frame, workbench frame and find bar: layout pieces that
//! take slots and plain data.

use crate::ScrollThumbs as _;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};
use gpui_component::status_bar::StatusBar as NativeStatusBar;

use super::split::{SplitPane, split_panes};
use super::toolbar::{ToolbarKind, toolbar};
use crate::controls::{ActionButton, Face, FaceKind, Press, press, tool_button};
use crate::forms::{search_field, sync_placeholder};
use crate::mark::{caps, mark, text};
use crate::scale::FIND_FIELD_W;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

/// A titled region: a heading row with action slots, then the body.
#[derive(IntoElement)]
pub struct Panel {
    testid: SharedString,
    title: SharedString,
    start: Option<AnyElement>,
    title_item: Option<AnyElement>,
    actions: Vec<AnyElement>,
    body: Option<AnyElement>,
}

pub fn panel(testid: impl Into<SharedString>, title: impl Into<SharedString>) -> Panel {
    Panel {
        testid: testid.into(),
        title: title.into(),
        start: None,
        title_item: None,
        actions: Vec::new(),
        body: None,
    }
}

impl Panel {
    /// What sits before the title, as view tabs.
    #[must_use]
    pub fn start(mut self, item: impl IntoElement) -> Self {
        self.start = Some(item.into_any_element());
        self
    }

    /// What sits beside the title, before the actions at the far end.
    #[must_use]
    pub fn title_item(mut self, item: impl IntoElement) -> Self {
        self.title_item = Some(item.into_any_element());
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    #[must_use]
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }
}

impl RenderOnce for Panel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let title = mark(format!("{}-title", self.testid), caps(self.title)).heading(2);
        let mut head = toolbar()
            .kind(ToolbarKind::Header)
            .children(self.start.map(|item| {
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(item)
            }))
            .child(
                // The web's heading never shrinks: a narrow pane clips the actions instead.
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_scale(TextSize::Sm)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(title),
            )
            .children(self.title_item);
        for action in self.actions {
            head = head.end(action);
        }
        let mut frame = div()
            .flex()
            .flex_col()
            .size_full()
            .line_height(gpui::relative(1.5))
            // The pane's corners are round and a child's fill is not clipped to them.
            .rounded(px(lengths::RADIUS))
            .bg(colours::BG.hsla())
            .child(head);
        if let Some(body) = self.body {
            frame = frame.child(div().flex_1().min_h_0().child(body));
        }
        mark(self.testid, frame)
    }
}

/// The bar at the window's foot, over gpui-component's `StatusBar` regions.
#[derive(IntoElement)]
pub struct StatusBar {
    testid: SharedString,
    left: Vec<AnyElement>,
    right: Vec<AnyElement>,
}

pub fn status_bar(testid: impl Into<SharedString>) -> StatusBar {
    StatusBar {
        testid: testid.into(),
        left: Vec::new(),
        right: Vec::new(),
    }
}

impl StatusBar {
    #[must_use]
    pub fn left(mut self, item: impl IntoElement) -> Self {
        self.left.push(item.into_any_element());
        self
    }

    #[must_use]
    pub fn right(mut self, item: impl IntoElement) -> Self {
        self.right.push(item.into_any_element());
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        // The web bar has no rule of its own and pads 8px at each end.
        let mut bar = NativeStatusBar::new()
            .border_t_0()
            .py_0()
            .h_full()
            .px(px(lengths::S_4))
            .gap(px(lengths::S_4));
        // Each side is one mark, so a spec tells which side an item sits on.
        let side = |id: &'static str, items: Vec<AnyElement>| {
            mark(
                id,
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .children(items),
            )
        };
        bar = bar
            .left(side("status-bar-left", self.left))
            .right(side("status-bar-right", self.right));
        mark(
            self.testid,
            div()
                .h(px(lengths::STATUSBAR_H))
                .bg(colours::BG_CHROME.hsla())
                .text_scale(TextSize::Xs)
                .text_color(colours::FG_MUTED.hsla())
                .child(bar),
        )
    }
}

const NAV_WIDTH: f32 = 176.0;

/// One entry of the settings navigation.
#[derive(Clone, Debug)]
pub struct SettingsEntry {
    pub id: SharedString,
    pub label: SharedString,
    pub depth: usize,
}

type OnEntry = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Navigation column at the left, the selected section's content at the right.
#[derive(IntoElement)]
pub struct SettingsFrame {
    testid: SharedString,
    entries: Vec<SettingsEntry>,
    selected: SharedString,
    content: Option<AnyElement>,
    on_select: Option<OnEntry>,
}

pub fn settings_frame(
    testid: impl Into<SharedString>,
    entries: Vec<SettingsEntry>,
    selected: impl Into<SharedString>,
) -> SettingsFrame {
    SettingsFrame {
        testid: testid.into(),
        entries,
        selected: selected.into(),
        content: None,
        on_select: None,
    }
}

impl SettingsFrame {
    #[must_use]
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    on_select_method!();
}

impl RenderOnce for SettingsFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut nav = div()
            .id(ElementId::Name(
                format!("{}-nav-scroll", self.testid).into(),
            ))
            .overflow_y_scroll()
            .min_h_0()
            .flex()
            .flex_col()
            .w(px(NAV_WIDTH))
            .flex_none()
            .gap(px(1.))
            .px(px(lengths::S_2))
            .py(px(lengths::S_3));
        for entry in &self.entries {
            let on = entry.id == self.selected;
            let focus = window
                .use_keyed_state(
                    ElementId::Name(format!("{}-focus-{}", self.testid, entry.id).into()),
                    cx,
                    |_, cx| cx.focus_handle().tab_stop(true),
                )
                .read(cx)
                .clone();
            let (id, on_select) = (entry.id.clone(), self.on_select.clone());
            let pick: Press = Rc::new(move |window, cx| {
                if let Some(f) = &on_select {
                    f(&id, window, cx);
                }
            });
            let item = press(
                ElementId::Name(format!("settings-{}", entry.id).into()),
                &focus,
                Face::new(FaceKind::Row).selected(on),
                Some(pick),
            )
            .role(Role::Button)
            .flex()
            .items_center()
            .h(px(lengths::CONTROL_H_LG))
            // A list longer than the dialog squeezes its rows before it scrolls.
            .min_h(px(lengths::CONTROL_H))
            .radius_sm()
            .pl(px(lengths::S_4 * (entry.depth + 1) as f32))
            .pr(px(lengths::S_4))
            .text_scale(TextSize::Md)
            .text_color(if on {
                colours::FG.hsla()
            } else {
                colours::FG_MUTED.hsla()
            })
            .child(text(entry.label.clone()));
            nav = nav.child(
                mark(format!("{}-section-{}", self.testid, entry.id), item)
                    .focus(&focus)
                    .data("section", entry.id.clone())
                    .depth(entry.depth)
                    .selected(on)
                    .padded(),
            );
        }
        let mut frame = div().flex().size_full().child(nav.thumbs());
        if let Some(content) = self.content {
            frame = frame.child(
                div()
                    .id(ElementId::Name(format!("{}-content", self.testid).into()))
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content)
                    .thumbs(),
            );
        }
        mark(self.testid, frame)
    }
}

/// The window's regions: title bar, sidebar, tab strip over the editor, bottom panel, status bar.
#[derive(IntoElement)]
pub struct WorkbenchFrame {
    testid: SharedString,
    title_bar: Option<AnyElement>,
    sidebar: Option<AnyElement>,
    tabs: Option<AnyElement>,
    main: Option<AnyElement>,
    bottom: Option<AnyElement>,
    status: Option<AnyElement>,
    sidebar_width: f32,
    bottom_height: f32,
    sidebar_divider: Option<SharedString>,
    bottom_divider: Option<SharedString>,
    on_sidebar_resize: Option<OnSize>,
    on_bottom_resize: Option<OnSize>,
}

/// The new width or height of a pane after a drag.
type OnSize = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// The ranges a drag may take the side panel and the bottom panel to, as the web shell's.
const SIDEBAR_RANGE: (f32, f32) = (180.0, 480.0);
const BOTTOM_RANGE: (f32, f32) = (100.0, 500.0);
const CENTRE_MIN: f32 = 200.0;
const MAIN_MIN: f32 = 80.0;
/// The chrome showing between the panes of a window.
pub const PANE_GAP: f32 = 6.0;

pub fn workbench_frame(testid: impl Into<SharedString>) -> WorkbenchFrame {
    WorkbenchFrame {
        testid: testid.into(),
        title_bar: None,
        sidebar: None,
        tabs: None,
        main: None,
        bottom: None,
        status: None,
        sidebar_width: 240.0,
        bottom_height: 200.0,
        sidebar_divider: None,
        bottom_divider: None,
        on_sidebar_resize: None,
        on_bottom_resize: None,
    }
}

impl WorkbenchFrame {
    #[must_use]
    pub fn title_bar(mut self, el: impl IntoElement) -> Self {
        self.title_bar = Some(el.into_any_element());
        self
    }

    #[must_use]
    pub fn sidebar(mut self, el: impl IntoElement) -> Self {
        self.sidebar = Some(el.into_any_element());
        self
    }

    #[must_use]
    pub fn tabs(mut self, el: impl IntoElement) -> Self {
        self.tabs = Some(el.into_any_element());
        self
    }

    #[must_use]
    pub fn main(mut self, el: impl IntoElement) -> Self {
        self.main = Some(el.into_any_element());
        self
    }

    #[must_use]
    pub fn bottom(mut self, el: impl IntoElement) -> Self {
        self.bottom = Some(el.into_any_element());
        self
    }

    #[must_use]
    pub fn status(mut self, el: impl IntoElement) -> Self {
        self.status = Some(el.into_any_element());
        self
    }

    #[must_use]
    pub fn sidebar_width(mut self, width: f32) -> Self {
        self.sidebar_width = width;
        self
    }

    #[must_use]
    pub fn bottom_height(mut self, height: f32) -> Self {
        self.bottom_height = height;
        self
    }

    /// Accessible names of the two dividers.
    #[must_use]
    pub fn divider_labels(
        mut self,
        sidebar: impl Into<SharedString>,
        bottom: impl Into<SharedString>,
    ) -> Self {
        self.sidebar_divider = Some(sidebar.into());
        self.bottom_divider = Some(bottom.into());
        self
    }

    #[must_use]
    pub fn on_sidebar_resize(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_sidebar_resize = Some(Rc::new(f));
        self
    }

    #[must_use]
    pub fn on_bottom_resize(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_bottom_resize = Some(Rc::new(f));
        self
    }
}

/// A pane's box on the window's chrome.
pub fn pane_frame(content: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .rounded(px(lengths::RADIUS))
        .bg(colours::BG.hsla())
        .child(content)
}

/// The chrome ground around the [`pane_frame`] boxes of a view that fills the window: their gap at
/// the sides and below.
pub fn pane_well(content: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .px(px(PANE_GAP))
        .pb(px(lengths::S_1))
        .bg(colours::BG_CHROME.hsla())
        .child(content)
}

/// The pane holding `content`, or a hidden one, so the panes beside it keep their state.
fn optional_pane(id: &str, content: Option<AnyElement>) -> SplitPane {
    match content {
        // The mark sits on the framed box, as the web's carries the radius and fill.
        Some(content) => SplitPane::new(mark(id.to_owned(), pane_frame(content))),
        None => SplitPane::new(div()).visible(false),
    }
}

impl RenderOnce for WorkbenchFrame {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = self.testid;
        let mut centre = div().flex().flex_col().size_full().min_w_0().min_h_0();
        if let Some(tabs) = self.tabs {
            centre = centre.child(tabs);
        }
        centre = centre.child(mark(
            "main-view",
            div().flex_1().min_h_0().children(self.main),
        ));
        let mut sidebar = optional_pane("project-panel", self.sidebar)
            .size(self.sidebar_width)
            .range(SIDEBAR_RANGE.0, SIDEBAR_RANGE.1)
            .fixed();
        if let Some(label) = self.sidebar_divider {
            sidebar = sidebar.divider_label(label);
        }
        let mut columns = split_panes(
            format!("{id}-split-side"),
            Axis::Horizontal,
            vec![
                sidebar,
                SplitPane::new(mark("main-panel", pane_frame(centre))).min_size(CENTRE_MIN),
            ],
        )
        .gutter(PANE_GAP);
        if let Some(f) = self.on_sidebar_resize {
            columns = columns.on_resize(move |sizes, window, cx| {
                if let Some(width) = sizes.first() {
                    f(*width, window, cx);
                }
            });
        }
        // The dock spans the side panel and the centre.
        let mut bottom = optional_pane(&format!("{id}-bottom"), self.bottom)
            .size(self.bottom_height)
            .range(BOTTOM_RANGE.0, BOTTOM_RANGE.1)
            .fixed();
        if let Some(label) = self.bottom_divider {
            bottom = bottom.divider_label(label);
        }
        let mut body = split_panes(
            format!("{id}-split-bottom"),
            Axis::Vertical,
            vec![SplitPane::new(columns).min_size(MAIN_MIN), bottom],
        )
        .gutter(PANE_GAP);
        if let Some(f) = self.on_bottom_resize {
            body = body.on_resize(move |sizes, window, cx| {
                if let Some(height) = sizes.get(1) {
                    f(*height, window, cx);
                }
            });
        }
        // The web's shell is what lies under the title bar; its app root is the whole window.
        let mut shell = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .bg(colours::BG_CHROME.hsla())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(PANE_GAP))
                    .pb(px(lengths::S_1))
                    .child(body),
            );
        if let Some(status) = self.status {
            shell = shell.child(
                div()
                    .px(px(PANE_GAP))
                    .pt(px(lengths::S_2))
                    .pb(px(lengths::S_1))
                    .child(status),
            );
        }
        let frame = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(colours::BG_CHROME.hsla())
            .text_color(colours::FG.hsla());
        match self.title_bar {
            Some(bar) => mark(
                "app-root",
                frame
                    .child(div().h(px(lengths::TITLEBAR_H)).flex_none().child(bar))
                    .child(mark(id, shell)),
            )
            .into_any_element(),
            None => mark(id, frame.child(shell)).into_any_element(),
        }
    }
}

type OnText = Rc<dyn Fn(&mut Window, &mut App)>;
type OnOption = Rc<dyn Fn(FindOption, &mut Window, &mut App)>;

/// The find bar's three toggles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindOption {
    MatchCase,
    WholeWord,
    Regex,
}

impl FindOption {
    /// Flips this toggle's flag, for a query that holds the three itself.
    pub fn flip(self, match_case: &mut bool, whole_word: &mut bool, regex: &mut bool) {
        let on = match self {
            Self::MatchCase => match_case,
            Self::WholeWord => whole_word,
            Self::Regex => regex,
        };
        *on = !*on;
    }
}

impl FindOptions {
    pub fn toggle(&mut self, option: FindOption) {
        option.flip(&mut self.match_case, &mut self.whole_word, &mut self.regex);
    }
}

/// Search bar over an editor or log: the query field, the toggles when the host takes them, the
/// host's own items, a match counter, previous, next and close. Ids are the web's:
/// `<testid>-bar`, `-input`, `-count`,
/// `-prev`, `-next`, `-close`, `-match-case`, `-whole-word`, `-regex`.
#[derive(IntoElement)]
pub struct FindBar {
    testid: SharedString,
    input: gpui::Entity<gpui_component::input::InputState>,
    counter: SharedString,
    labels: FindLabels,
    on_next: Option<OnText>,
    on_previous: Option<OnText>,
    on_close: Option<OnText>,
    options: Option<(FindOptions, OnOption)>,
    invalid: bool,
    no_matches: bool,
    extras: Vec<AnyElement>,
}

/// A host's own controls and notes, drawn between the toggles and the match counter.
impl gpui::ParentElement for FindBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.extras.extend(elements);
    }
}

/// Labels of the find bar's buttons.
#[derive(Clone, Debug)]
pub struct FindLabels {
    pub previous: SharedString,
    pub next: SharedString,
    pub close: SharedString,
    /// The field's placeholder and accessible name.
    pub find: SharedString,
    pub clear: SharedString,
    pub match_case: SharedString,
    pub whole_word: SharedString,
    pub regex: SharedString,
}

impl FindLabels {
    pub fn new(
        previous: impl Into<SharedString>,
        next: impl Into<SharedString>,
        close: impl Into<SharedString>,
        find: impl Into<SharedString>,
        clear: impl Into<SharedString>,
    ) -> Self {
        Self {
            previous: previous.into(),
            next: next.into(),
            close: close.into(),
            find: find.into(),
            clear: clear.into(),
            match_case: SharedString::default(),
            whole_word: SharedString::default(),
            regex: SharedString::default(),
        }
    }

    /// Names the toggles of a bar with options.
    #[must_use]
    pub fn toggles(
        mut self,
        match_case: impl Into<SharedString>,
        whole_word: impl Into<SharedString>,
        regex: impl Into<SharedString>,
    ) -> Self {
        self.match_case = match_case.into();
        self.whole_word = whole_word.into();
        self.regex = regex.into();
        self
    }
}

/// The band a find bar's row stands in; a replace row under it takes the same.
pub fn find_row() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(lengths::S_3))
        .h(px(lengths::BAR_H))
        .px(px(lengths::S_4))
        .bg(colours::BG_ELEVATED.hsla())
}

/// The input state is the caller's, so it can read the query and set focus on open.
pub fn find_bar(
    testid: impl Into<SharedString>,
    input: &gpui::Entity<gpui_component::input::InputState>,
    counter: impl Into<SharedString>,
    labels: FindLabels,
) -> FindBar {
    FindBar {
        testid: testid.into(),
        input: input.clone(),
        counter: counter.into(),
        labels,
        on_next: None,
        on_previous: None,
        on_close: None,
        options: None,
        invalid: false,
        no_matches: false,
        extras: Vec::new(),
    }
}

impl FindBar {
    /// Disables the steps while there is nothing to step to.
    #[must_use]
    pub fn no_matches(mut self, none: bool) -> Self {
        self.no_matches = none;
        self
    }

    /// Marks a query that cannot run, as a half-typed regex.
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Shows the toggles; the host keeps their state.
    #[must_use]
    pub fn options(
        mut self,
        state: FindOptions,
        on_toggle: impl Fn(FindOption, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.options = Some((state, Rc::new(on_toggle)));
        self
    }

    /// Enter in the input and the next button.
    #[must_use]
    pub fn on_next(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_next = Some(Rc::new(f));
        self
    }

    /// Shift+Enter in the input and the previous button.
    #[must_use]
    pub fn on_previous(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_previous = Some(Rc::new(f));
        self
    }

    /// Escape and the close button.
    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

fn find_button(testid: String, icon: &'static str, label: SharedString) -> ActionButton {
    tool_button(testid, icon, label)
}

impl RenderOnce for FindBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        sync_placeholder(&self.input, self.labels.find.clone(), window, cx);
        let call = |f: &Option<OnText>| {
            let f = f.clone();
            move |window: &mut Window, cx: &mut App| {
                if let Some(f) = &f {
                    f(window, cx);
                }
            }
        };
        let input_keys = {
            let (next, previous) = (self.on_next.clone(), self.on_previous.clone());
            move |event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App| {
                if event.keystroke.key != "enter" {
                    return;
                }
                let handler = if event.keystroke.modifiers.shift {
                    &previous
                } else {
                    &next
                };
                if let Some(f) = handler {
                    f(window, cx);
                    cx.stop_propagation();
                }
            }
        };
        let close_key = {
            let close = self.on_close.clone();
            move |event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App| {
                if event.keystroke.key == "escape"
                    && let Some(f) = &close
                {
                    f(window, cx);
                    cx.stop_propagation();
                }
            }
        };
        let id = self.testid;
        let toggles = self.options.map(|(state, on_toggle)| {
            [
                (
                    FindOption::MatchCase,
                    "match-case",
                    "case-sensitive",
                    self.labels.match_case,
                    state.match_case,
                ),
                (
                    FindOption::WholeWord,
                    "whole-word",
                    "whole-word",
                    self.labels.whole_word,
                    state.whole_word,
                ),
                (
                    FindOption::Regex,
                    "regex",
                    "regex",
                    self.labels.regex,
                    state.regex,
                ),
            ]
            .map(|(option, name, icon, label, on)| {
                let on_toggle = on_toggle.clone();
                find_button(format!("{id}-{name}"), icon, label)
                    .pressed(on)
                    .on_press(move |window, cx| on_toggle(option, window, cx))
            })
        });
        mark(
            format!("{id}-bar"),
            find_row()
                .capture_key_down(close_key)
                .child(
                    div()
                        .flex_none()
                        .w(px(FIND_FIELD_W))
                        .capture_key_down(input_keys)
                        .child(
                            search_field(
                                format!("{id}-input"),
                                &self.input,
                                self.labels.find,
                                self.labels.clear,
                            )
                            .invalid(self.invalid),
                        ),
                )
                .children(toggles.into_iter().flatten())
                .children(self.extras)
                .child(
                    div()
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(mark(format!("{id}-count"), text(self.counter))),
                )
                .child(
                    find_button(format!("{id}-prev"), "chevron-up", self.labels.previous)
                        .disabled(self.no_matches)
                        .on_press(call(&self.on_previous)),
                )
                .child(
                    find_button(format!("{id}-next"), "chevron-down", self.labels.next)
                        .disabled(self.no_matches)
                        .on_press(call(&self.on_next)),
                )
                .child(
                    div().ml_auto().child(
                        find_button(format!("{id}-close"), "close", self.labels.close)
                            .on_press(call(&self.on_close)),
                    ),
                ),
        )
    }
}

#[cfg(test)]
mod tests;
