//! Text inputs: the bordered input and textarea, input group, search field, secret input and the
//! number stepper.
//!
//! gpui-component's `Input`, `Textarea` and `NumberInput` edit the text; they draw their own border
//! from the theme, so each is drawn borderless (`appearance(false)`) inside a box of the token
//! border, height and focus colour. What gpui-component lacks is the input group: addons that focus
//! the control on click and one focus colour for the whole box.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString, Styled as _, Window,
    div, px,
};
use gpui_base::input::InputBaseState;
use gpui_base::{Button, NumberInput};
use gpui_component::input::{
    IndentInline, Input, InputEvent, InputModeKind, InputState, OutdentInline, Textarea,
    TextareaState,
};
use gpui_component::{ActiveTheme as _, Sizable as _};

use super::suggest::pair_wrapping;
use crate::controls::{
    ActionButton, ButtonSize, ButtonVariant, DISABLED_ALPHA, action_button, kbd,
};
use crate::icon::icon;
use crate::mark::{Mark, Widget, mark, text};
use crate::overlay::tooltip::tooltip_card;
use crate::scale::{BODY_LINE, RELAXED_LINE};
use crate::setters::{Fit, fit_method, fitted};
use crate::style::{KiraStyle as _, TextSize, editor_line, faded};
use crate::tokens::{colours, lengths};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InputSize {
    Kira,
    #[default]
    KiraLg,
    /// Grows with the app font size; never below the large height.
    Fluid,
    Touch,
}

impl InputSize {
    pub fn name(self) -> &'static str {
        match self {
            Self::Kira => "kira",
            Self::KiraLg => "kira-lg",
            Self::Fluid => "fluid",
            Self::Touch => "touch",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InputAppearance {
    #[default]
    Default,
    /// Bare until focus, then the field border.
    Inline,
    /// The command palette's: taller, no border, a search glyph ahead of the words.
    Search,
}

impl InputAppearance {
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Inline => "inline",
            Self::Search => "search",
        }
    }
}

/// What a text box looks like; one value shared by every text widget of this module.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoxLook {
    pub size: InputSize,
    pub appearance: InputAppearance,
    pub invalid: bool,
    pub disabled: bool,
    pub readonly: bool,
    /// A multi-line box takes the height its column leaves.
    pub fill: bool,
    /// The web draws the whole control in `.font-data`.
    pub data: bool,
    /// The field offers suggestions: a combobox, as the web's is.
    pub suggests: bool,
    /// The box is the web's input group round a bare control: the test id names the control, not
    /// the box.
    pub grouped: bool,
    /// The control of an input group: the group draws the border.
    pub bare: bool,
    /// The control of a box that draws the edge and the padding itself.
    pub unboxed: bool,
    /// An input group keeps its fill while disabled or read-only; a plain box does not.
    pub keeps_fill: bool,
    /// The text is a heading's: large and medium weight.
    pub strong: bool,
}

impl BoxLook {
    fn text_size(self) -> TextSize {
        if self.size == InputSize::Touch || self.strong {
            TextSize::Lg
        } else {
            TextSize::Md
        }
    }
}

/// The side inset `Textarea` keeps inside its box at `Size::XSmall`, its smallest.
const TEXTAREA_INSET: f32 = 4.0;
/// The command palette's box and its glyph.
const SEARCH_H: f32 = 32.0;
const SEARCH_GLYPH: f32 = 16.0;
/// The web's `--grow-lh`, the line of a field that starts one row tall.
const GROW_LINE: f32 = 1.45;

/// The hairline frame of a field, its content centred on the line.
pub(crate) fn frame(border: gpui::Hsla) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .w_full()
        .radius_sm()
        .border_1()
        .border_color(border)
}

/// The web's `:read-only`, which a disabled input matches too: no fill, and no edge on one line.
fn unfilled(look: BoxLook) -> bool {
    (look.disabled || look.readonly) && !look.keeps_fill
}

/// The box a borderless gpui-component editor sits in.
fn boxed(look: BoxLook, focused: bool, multiline: bool, cx: &App) -> gpui::Div {
    let border = if look.bare {
        gpui::transparent_black()
    } else if look.invalid {
        colours::ERROR.hsla()
    } else if look.appearance == InputAppearance::Search || (unfilled(look) && !multiline) {
        gpui::transparent_black()
    } else if focused {
        colours::FOCUS.hsla()
    } else if look.appearance == InputAppearance::Inline {
        gpui::transparent_black()
    } else {
        colours::BORDER.hsla()
    };
    let el = frame(border)
        .min_w_0()
        .px(px(lengths::S_4))
        .text_scale(look.text_size());
    let el = if look.strong { el.medium() } else { el };
    let el = if look.data {
        el.font_family(cx.theme().mono_font_family.clone())
    } else {
        el
    };
    let el = if look.appearance == InputAppearance::Inline || unfilled(look) {
        el
    } else {
        el.bg(colours::BG_INPUT.hsla())
    };
    // A grouped box keeps its padding; the control takes the editor's inset back instead.
    let el = if multiline && !look.grouped {
        el.px(px(lengths::S_4 - TEXTAREA_INSET))
    } else {
        el
    };
    if look.unboxed {
        return el.px_0().h(px(editor_line()));
    }
    // A fluid box starts one row tall and grows with its text.
    if multiline && look.size == InputSize::Fluid {
        let line = look.text_size().size() * GROW_LINE;
        let pad = (px(lengths::CONTROL_H - 2.0) - line).max(px(0.0)) / 2.0;
        return el.min_h(px(lengths::CONTROL_H)).py(pad);
    }
    if multiline {
        let el = el.min_h(px(64.0)).py(px(lengths::S_3)).items_stretch();
        return if look.fill { el.flex_1() } else { el };
    }
    if look.appearance == InputAppearance::Search {
        return el.h(px(SEARCH_H));
    }
    match look.size {
        InputSize::Kira => el.control_height(),
        InputSize::KiraLg => el.control_height_lg(),
        InputSize::Fluid => el.min_h(px(lengths::CONTROL_H_LG)).py(px(lengths::S_1)),
        InputSize::Touch => el.h(px(lengths::TOUCH_TARGET)).px(px(lengths::S_5)),
    }
}

/// Fits a gpui-component editor into the box drawn around it: the box pads it, and text is `size`
/// whatever the component's own rem text would be.
pub fn framed<T: gpui::Styled>(editor: T, size: TextSize) -> T {
    editor
        .text_size(size.size())
        .line_height(px(editor_line()))
        .px(px(0.0))
        .py(px(0.0))
}

/// What a marked text box reads from its editor.
struct BoxParts {
    testid: SharedString,
    label: Option<SharedString>,
    value: SharedString,
    placeholder: Option<SharedString>,
    focus: FocusHandle,
    focused: bool,
    multiline: bool,
    masked: bool,
    prefix: Option<(SharedString, bool)>,
}

fn marked_box(
    parts: BoxParts,
    look: BoxLook,
    editor: impl IntoElement,
    drawn: AnyElement,
    cx: &App,
) -> AnyElement {
    let BoxParts {
        testid,
        label,
        value,
        placeholder,
        focus,
        focused,
        multiline,
        masked,
        prefix,
    } = parts;
    let grouped = look.grouped || look.suggests || prefix.is_some();
    let keeps_fill = look.keeps_fill || grouped;
    let shown = BoxLook {
        grouped,
        keeps_fill,
        ..look
    };
    let frame = boxed(shown, focused, multiline, cx);
    let faded_frame = |frame: gpui::Div| {
        if look.disabled {
            faded(frame, DISABLED_ALPHA).into_any_element()
        } else {
            frame.into_any_element()
        }
    };
    let (target, frame) = if grouped {
        // The web's bare control: the box's own height, less its border and padding.
        let control = div().flex().flex_1().min_w_0();
        let control = match (multiline, look.size) {
            (true, InputSize::Fluid) => control.items_center(),
            (true, _) => control.items_stretch(),
            (false, _) => control.items_center().h_full(),
        };
        let editor = if multiline {
            // A row, so the editor takes the control's height and a click anywhere in it lands.
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .mx(px(-TEXTAREA_INSET))
                .child(editor)
                .into_any_element()
        } else {
            editor.into_any_element()
        };
        (
            control.child(editor).child(drawn).into_any_element(),
            Some(frame),
        )
    } else {
        (faded_frame(frame.child(editor).child(drawn)), None)
    };
    let marked = mark(testid, target)
        .variant(look.size.name())
        .data("appearance", look.appearance.name())
        .flag("invalid", look.invalid)
        .focus(&focus);
    // As the web's `readonly` attribute: present only when set.
    let marked = if look.readonly {
        marked.data("readonly", "true")
    } else {
        marked
    };
    let marked = if look.data {
        marked.font_data()
    } else {
        marked
    };
    let marked = if masked { marked.masked(true) } else { marked };
    let marked = if multiline {
        marked
    } else {
        marked
            .data("type", if masked { "password" } else { "text" })
            // `framed` sets it, and an input's text is no text node a spec could measure.
            .data("line-height", format!("{}px", editor_line()))
    };
    let marked = marked.widget(Widget {
        disabled: look.disabled,
        role: Some(if look.suggests {
            Role::ComboBox
        } else {
            Role::TextInput
        }),
        label,
        value: Some(value),
        placeholder,
        checked: None,
        level: None,
    });
    match frame {
        Some(frame) => faded_frame(frame.child(prefixed(prefix, marked))),
        None => marked.into_any_element(),
    }
}

/// Reads the editor state and draws it in the marked box. `$editor` is built after the read.
macro_rules! render_box {
    ($this:ident, $window:expr, $cx:expr, $multiline:expr, $prefix:expr, $editor:expr) => {
        render_box!(
            $this,
            $window,
            $cx,
            $multiline,
            $prefix,
            $editor,
            None::<SharedString>,
            None::<SharedString>
        )
    };
    ($this:ident, $window:expr, $cx:expr, $multiline:expr, $prefix:expr, $editor:expr, $cover:expr, $example:expr) => {{
        let state = $this.state.read($cx);
        let presentation = state.presentation();
        let focus = presentation.focus_handle().clone();
        let value = state.value();
        let cover: Option<SharedString> = $cover;
        let masked = cover.is_some() || (!$multiline && presentation.is_masked());
        let value = cover.unwrap_or(value);
        let placeholder = Some(presentation.placeholder().clone())
            .filter(|p| !p.is_empty())
            .or($example);
        let focused = focus.contains_focused($window, $cx);
        let editor = $editor;
        let drawn = crate::mark::field_text(&$this.state);
        marked_box(
            BoxParts {
                testid: $this.testid,
                label: $this.label,
                value,
                placeholder,
                focus,
                focused,
                multiline: $multiline,
                masked,
                prefix: $prefix,
            },
            $this.look,
            editor,
            drawn,
            $cx,
        )
    }};
}

macro_rules! look_core {
    () => {
        #[must_use]
        pub fn size(mut self, size: InputSize) -> Self {
            self.look.size = size;
            self
        }

        #[must_use]
        pub fn invalid(mut self, invalid: bool) -> Self {
            self.look.invalid = invalid;
            self
        }

        #[must_use]
        pub fn disabled(mut self, disabled: bool) -> Self {
            self.look.disabled = disabled;
            self
        }

        /// Data text, which the web draws in `.font-data`.
        #[must_use]
        pub fn font_data(mut self) -> Self {
            self.look.data = true;
            self
        }
    };
}

macro_rules! look_methods {
    () => {
        look_core!();

        #[must_use]
        pub fn appearance(mut self, appearance: InputAppearance) -> Self {
            self.look.appearance = appearance;
            self
        }

        #[must_use]
        pub fn readonly(mut self, readonly: bool) -> Self {
            self.look.readonly = readonly;
            self
        }

        /// The name a spec finds the control by.
        #[must_use]
        pub fn label(mut self, label: impl Into<SharedString>) -> Self {
            self.label = Some(label.into());
            self
        }
    };
}

/// The box of a field that offers completions, read by assistive technology as a combo box.
macro_rules! suggests_method {
    () => {
        #[must_use]
        pub(crate) fn suggests(mut self) -> Self {
            self.look.suggests = true;
            self
        }
    };
}

#[derive(IntoElement)]
pub struct FormInput {
    testid: SharedString,
    state: Entity<InputState>,
    look: BoxLook,
    label: Option<SharedString>,
    prefix: Option<(SharedString, bool)>,
    fit: Option<Fit>,
}

/// A single-line text input.
pub fn form_input(testid: impl Into<SharedString>, state: &Entity<InputState>) -> FormInput {
    FormInput {
        testid: testid.into(),
        state: state.clone(),
        look: BoxLook::default(),
        label: None,
        prefix: None,
        fit: None,
    }
}

/// An editor behind the words of its prefix, lit while `active`.
fn prefixed(prefix: Option<(SharedString, bool)>, editor: impl IntoElement) -> AnyElement {
    let Some((prefix, active)) = prefix else {
        return editor.into_any_element();
    };
    let colour = if active {
        colours::STATE_ON
    } else {
        colours::FG_MUTED
    };
    let row = div()
        .flex()
        .items_center()
        .w_full()
        .min_w_0()
        .gap(px(lengths::S_2))
        .child(crate::mark::mark(
            "filter-label",
            div()
                .flex_none()
                .text_color(colour.hsla())
                .child(crate::mark::text(prefix)),
        ))
        .child(div().flex_1().min_w_0().child(editor));
    row.into_any_element()
}

/// The glyph ahead of a [`InputAppearance::Search`] box's words.
fn searching(search: bool, editor: AnyElement) -> AnyElement {
    if !search {
        return editor;
    }
    div()
        .flex()
        .items_center()
        .size_full()
        .gap(px(lengths::S_4))
        .child(faded(div().child(icon("search").size(SEARCH_GLYPH)), 0.5))
        .child(div().flex_1().min_w_0().child(editor))
        .into_any_element()
}

/// The `field-box` around a prefixed field: its test id names the control inside.
pub(super) fn field_box(prefixed: bool, field: impl IntoElement) -> AnyElement {
    if !prefixed {
        return field.into_any_element();
    }
    crate::mark::mark("field-box", div().w_full().min_w_0().child(field)).into_any_element()
}

macro_rules! prefix_method {
    () => {
        /// Words inside the box, ahead of the text; `active` lights them.
        #[must_use]
        pub fn prefix(mut self, prefix: impl Into<SharedString>, active: bool) -> Self {
            self.prefix = Some((prefix.into(), active));
            self
        }
    };
}

impl FormInput {
    /// A record's title, edited where it is read.
    #[must_use]
    pub(super) fn strong(mut self) -> Self {
        self.look.strong = true;
        self.look.size = InputSize::KiraLg;
        self
    }

    fit_method!();
    look_methods!();
    suggests_method!();

    prefix_method!();

    /// Drawn as a part of the box around it, such as the control a tags input holds.
    #[must_use]
    pub fn unboxed(mut self) -> Self {
        self.look.appearance = InputAppearance::Inline;
        self.look.bare = true;
        self.look.unboxed = true;
        self
    }
}

impl RenderOnce for FormInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let prefixed_field = self.prefix.is_some();
        let field = render_box!(
            self,
            window,
            cx,
            false,
            self.prefix,
            searching(
                self.look.appearance == InputAppearance::Search,
                framed(Input::new(&self.state), self.look.text_size())
                    .h_full()
                    .appearance(false)
                    .disabled(self.look.disabled)
                    .readonly(self.look.readonly)
                    .into_any_element()
            )
        );
        fitted(self.fit, field_box(prefixed_field, field))
    }
}

/// A text area drawn over a table cell: no box of its own, the cell's full size. A form takes
/// [`form_textarea`], whose box is at least 64 px high.
#[derive(IntoElement)]
pub struct CellTextarea {
    testid: SharedString,
    state: Entity<TextareaState>,
    on_tab: Option<Box<OnTab>>,
}

/// Told whether Shift was held.
type OnTab = dyn Fn(&bool, &mut Window, &mut App);

impl CellTextarea {
    /// Takes Tab and Shift+Tab from the input, which would indent the value.
    #[must_use]
    pub fn on_tab(mut self, on_tab: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_tab = Some(Box::new(on_tab));
        self
    }
}

pub fn cell_textarea(
    testid: impl Into<SharedString>,
    state: &Entity<TextareaState>,
) -> CellTextarea {
    CellTextarea {
        testid: testid.into(),
        state: state.clone(),
        on_tab: None,
    }
}

impl RenderOnce for CellTextarea {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let field = Textarea::new(&self.state)
            .text_size(TextSize::Md.size())
            .appearance(false)
            .h_full();
        let drawn = crate::mark::field_text(&self.state);
        let field = mark(self.testid, div().size_full().child(field).child(drawn))
            .focus(&self.state.focus_handle(cx))
            .text_input(self.state.read(cx).value());
        let field = pair_wrapping(&self.state, field).h_full();
        let Some(on_tab) = self.on_tab else {
            return field.into_any_element();
        };
        let on_tab: Rc<OnTab> = on_tab.into();
        let back = on_tab.clone();
        div()
            .size_full()
            .capture_action(move |_: &IndentInline, window, cx| {
                cx.stop_propagation();
                on_tab(&false, window, cx);
            })
            .capture_action(move |_: &OutdentInline, window, cx| {
                cx.stop_propagation();
                back(&true, window, cx);
            })
            .child(field)
            .into_any_element()
    }
}

#[derive(IntoElement)]
pub struct FormTextarea {
    testid: SharedString,
    state: Entity<TextareaState>,
    look: BoxLook,
    label: Option<SharedString>,
    prefix: Option<(SharedString, bool)>,
    fit: Option<Fit>,
    concealed: bool,
    example: Option<SharedString>,
    rows: Option<usize>,
}

/// A multi-line text input of at least 64 px.
pub fn form_textarea(
    testid: impl Into<SharedString>,
    state: &Entity<TextareaState>,
) -> FormTextarea {
    FormTextarea {
        testid: testid.into(),
        state: state.clone(),
        look: BoxLook::default(),
        label: None,
        prefix: None,
        fit: None,
        concealed: false,
        example: None,
        rows: None,
    }
}

impl FormTextarea {
    /// The rows the state was given. GPUI draws whole-pixel lines, so the box gives back what
    /// rounding added to stay as high as the web's.
    #[must_use]
    pub(super) fn rows(mut self, rows: Option<usize>) -> Self {
        self.rows = rows;
        self
    }

    /// Covers the typed text with one dot a character. Its mark reads the dots, never the text.
    #[must_use]
    pub fn concealed(mut self, concealed: bool) -> Self {
        self.concealed = concealed;
        self
    }

    /// Muted lines shown while the box is empty, for an example that takes several lines.
    #[must_use]
    pub fn example(mut self, example: impl Into<SharedString>) -> Self {
        self.example = Some(example.into());
        self
    }

    fit_method!();
    look_methods!();
    suggests_method!();

    /// The box takes the height its column leaves.
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.look.fill = true;
        self
    }

    prefix_method!();

    /// Marks the bare control inside the box, as the web's input group does.
    #[must_use]
    pub(super) fn grouped(mut self) -> Self {
        self.look.grouped = true;
        self
    }
}

impl RenderOnce for FormTextarea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let prefixed_field = self.prefix.is_some();
        let fill = self.look.fill;
        // The web's textarea takes the body's line; a growing one and a suggesting one their own.
        let leading = if self.look.size == InputSize::Fluid {
            GROW_LINE
        } else if self.look.suggests {
            RELAXED_LINE
        } else {
            BODY_LINE
        };
        let line = self.look.text_size().size() * leading;
        let value = self.state.read(cx).value();
        let cover = (self.concealed && !value.is_empty()).then(|| dots(&value));
        let named = self.example.clone();
        let example = self.example.filter(|_| value.is_empty());
        let editor = framed(Textarea::new(&self.state), self.look.text_size())
            .with_size(gpui_component::Size::XSmall)
            .line_height(line)
            .appearance(false)
            .disabled(self.look.disabled)
            .readonly(self.look.readonly)
            .when(fill, |el| el.h_full())
            // The last line runs into the padding, unclipped.
            .when_some(self.rows, |el, rows| {
                let added = f32::from(line.round() - line).max(0.0);
                el.mb(px(-added * rows as f32))
            });
        let editor = if cover.is_some() || example.is_some() {
            covered(editor, cover.clone(), example, line)
        } else {
            editor.into_any_element()
        };
        let field = render_box!(self, window, cx, true, self.prefix, editor, cover, named);
        fitted(self.fit, field_box(prefixed_field, field))
    }
}

/// The dots that stand for `value`, a newline included: `-webkit-text-security` covers it too, so
/// the web shows one wrapping run.
fn dots(value: &str) -> SharedString {
    // The editor still shapes its text under the cover. A no-op outside spec builds, which keep it
    // out of every mark.
    crate::mark::painted(value);
    "\u{2022}".repeat(value.chars().count()).into()
}

/// A textarea under its cover of dots, or under its example. Neither takes a click, so the editor
/// keeps the caret.
fn covered(
    editor: impl IntoElement,
    cover: Option<SharedString>,
    example: Option<SharedString>,
    line: Pixels,
) -> AnyElement {
    let sheet = |words: &SharedString| {
        let lines = words
            .split('\n')
            .map(|line| div().child(text(line.to_owned())));
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .px(px(TEXTAREA_INSET))
            .line_height(line)
            .children(lines.collect::<Vec<_>>())
    };
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .child(editor)
        .children(
            example
                .as_ref()
                .map(|words| sheet(words).text_color(colours::FG_MUTED.hsla())),
        )
        .children(
            cover
                .as_ref()
                .map(|words| sheet(words).bg(colours::BG_INPUT.hsla())),
        )
        .into_any_element()
}

/// Where an addon sits in an input group.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Align {
    InlineStart,
    InlineEnd,
    BlockStart,
    BlockEnd,
}

/// Boxes a control with addons around it. Clicking an addon focuses the control; the box shows the
/// focus colour while the control holds the focus.
#[derive(IntoElement)]
pub struct InputGroup {
    testid: SharedString,
    look: BoxLook,
    control: Option<(AnyElement, FocusHandle)>,
    addons: Vec<(Align, AnyElement)>,
    slot: &'static str,
}

pub fn input_group(testid: impl Into<SharedString>) -> InputGroup {
    InputGroup {
        testid: testid.into(),
        look: BoxLook::default(),
        control: None,
        addons: Vec::new(),
        slot: "input-group",
    }
}

impl InputGroup {
    look_core!();

    /// The control and the focus handle the group follows and hands the focus to.
    #[must_use]
    pub fn control(mut self, control: impl IntoElement, focus: &FocusHandle) -> Self {
        self.control = Some((control.into_any_element(), focus.clone()));
        self
    }

    #[must_use]
    pub fn addon(mut self, align: Align, addon: impl IntoElement) -> Self {
        self.addons.push((align, addon.into_any_element()));
        self
    }
}

impl RenderOnce for InputGroup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = self.control.as_ref().map(|(_, focus)| focus.clone());
        let focused = focus
            .as_ref()
            .is_some_and(|focus| focus.contains_focused(window, cx));
        let mut start = Vec::new();
        let mut end = Vec::new();
        let mut above = Vec::new();
        let mut below = Vec::new();
        for (align, addon) in self.addons {
            let slot = match align {
                Align::InlineStart => &mut start,
                Align::InlineEnd => &mut end,
                Align::BlockStart => &mut above,
                Align::BlockEnd => &mut below,
            };
            slot.push(addon);
        }
        let block = !above.is_empty() || !below.is_empty();
        let to_control = {
            let focus = focus.clone();
            move |window: &mut Window, cx: &mut App| {
                if let Some(focus) = &focus {
                    focus.focus(window, cx);
                }
            }
        };
        let addon_row = |id: &'static str, items: Vec<AnyElement>| {
            let to_control = to_control.clone();
            let row = div()
                .id(id)
                .when(id == "start", |el| el.pl(px(lengths::S_4)))
                .flex()
                .items_center()
                .gap(px(lengths::S_3))
                .text_color(colours::FG_MUTED.hsla())
                .cursor_text()
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    to_control(window, cx);
                })
                .children(items);
            mark("input-group-addon", row).data("slot", id)
        };
        let mut look = self.look;
        look.appearance = InputAppearance::Default;
        look.keeps_fill = true;
        let mut el = boxed(look, focused, false, cx);
        if block {
            el = el.flex_col().items_stretch().h_auto().py(px(lengths::S_3));
        }
        let row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .w_full()
            .min_w_0()
            .children((!start.is_empty()).then(|| addon_row("start", start)))
            .children(
                self.control
                    .map(|(control, _)| div().flex_1().min_w_0().child(control)),
            )
            .children((!end.is_empty()).then(|| addon_row("end", end)));
        let el = el
            .when(!above.is_empty(), |el| el.child(addon_row("above", above)))
            .child(row)
            .when(!below.is_empty(), |el| el.child(addon_row("below", below)));
        let el = if look.disabled {
            faded(el, DISABLED_ALPHA).into_any_element()
        } else {
            el.into_any_element()
        };
        let mut marked = mark(self.testid, el)
            .variant(look.size.name())
            .data("slot", self.slot)
            .flag("invalid", look.invalid)
            .flag("focused", focused);
        if let Some(focus) = &focus {
            marked = marked.focus(focus);
        }
        marked
    }
}

/// A small icon button for an input group's end addon.
fn addon_button(
    testid: impl Into<SharedString>,
    label: &'static str,
    name: &'static str,
) -> ActionButton {
    action_button(testid)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::KiraIcon)
        .icon(name)
        .label(label)
}

#[derive(IntoElement)]
pub struct SearchField {
    testid: SharedString,
    state: Entity<InputState>,
    size: InputSize,
    label: SharedString,
    clear_label: SharedString,
    shortcut: Option<SharedString>,
    fit: Option<Fit>,
    invalid: bool,
}

/// Keeps a placeholder set at construction in the current language.
pub fn sync_placeholder<M: InputModeKind>(
    input: &Entity<InputBaseState<M>>,
    placeholder: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    if *input.read(cx).presentation().placeholder() != placeholder {
        input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
    }
}

/// Writes `value` into a box showing something else, for a box that follows its model.
pub fn sync_value<M: InputModeKind>(
    input: &Entity<InputBaseState<M>>,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) {
    if input.read(cx).value() != value {
        let value = value.to_owned();
        input.update(cx, |input, cx| input.set_value(value, window, cx));
    }
}

/// The search or filter box. Escape clears a value; with none it bubbles to close the surface.
pub fn search_field(
    testid: impl Into<SharedString>,
    state: &Entity<InputState>,
    label: impl Into<SharedString>,
    clear_label: impl Into<SharedString>,
) -> SearchField {
    SearchField {
        testid: testid.into(),
        state: state.clone(),
        size: InputSize::Kira,
        label: label.into(),
        clear_label: clear_label.into(),
        shortcut: None,
        fit: None,
        invalid: false,
    }
}

impl SearchField {
    fit_method!();

    #[must_use]
    pub fn size(mut self, size: InputSize) -> Self {
        self.size = size;
        self
    }

    /// The query does not parse.
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// A chord chip shown while the field is empty.
    #[must_use]
    pub fn shortcut(mut self, chord: impl Into<SharedString>) -> Self {
        self.shortcut = Some(chord.into());
        self
    }
}

impl RenderOnce for SearchField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = self.state.read(cx).presentation().focus_handle().clone();
        let empty = self.state.read(cx).value().is_empty();
        let control = FormInput {
            testid: self.testid.clone(),
            state: self.state.clone(),
            look: BoxLook {
                appearance: InputAppearance::Inline,
                size: self.size,
                bare: true,
                invalid: self.invalid,
                ..BoxLook::default()
            },
            label: Some(self.label),
            prefix: None,
            fit: None,
        };
        let clear = {
            let state = self.state.clone();
            move |window: &mut Window, cx: &mut App| {
                emptied(&state, window, cx);
                let focus = state.read(cx).presentation().focus_handle().clone();
                focus.focus(window, cx);
            }
        };
        let mut group = input_group(format!("{}-group", self.testid));
        group.slot = "search-field";
        group = group
            .size(self.size)
            .invalid(self.invalid)
            .addon(Align::InlineStart, icon("search").size(lengths::T_LG))
            .control(control, &focus);
        if !empty {
            group = group.addon(
                Align::InlineEnd,
                addon_button("search-clear", "", "close")
                    .label(self.clear_label)
                    .on_press(clear),
            );
        } else if let Some(chord) = self.shortcut {
            group = group.addon(Align::InlineEnd, kbd(chord));
        }
        let state = self.state.clone();
        let field = div()
            .id(format!("{}-escape", self.testid))
            .w_full()
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" && !state.read(cx).value().is_empty() {
                    cx.stop_propagation();
                    emptied(&state, window, cx);
                }
            })
            .child(group);
        fitted(self.fit, field.into_any_element())
    }
}

/// Clears a search box and tells its readers, which `set_value` alone does not.
fn emptied(state: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.set_value("", window, cx);
        cx.emit(InputEvent::Change);
    });
}

#[derive(IntoElement)]
pub struct SecretInput {
    testid: SharedString,
    state: Entity<InputState>,
    look: BoxLook,
    label: Option<SharedString>,
    visible: bool,
    revealable: bool,
    reveal_label: SharedString,
    on_toggle: Option<crate::controls::Press>,
    fit: Option<Fit>,
}

/// A masked input with an eye toggle. `revealable` is false for a saved value nothing can fetch.
pub fn secret_input(
    testid: impl Into<SharedString>,
    state: &Entity<InputState>,
    reveal_label: impl Into<SharedString>,
) -> SecretInput {
    SecretInput {
        testid: testid.into(),
        state: state.clone(),
        look: BoxLook::default(),
        label: None,
        visible: false,
        revealable: true,
        reveal_label: reveal_label.into(),
        on_toggle: None,
        fit: None,
    }
}

impl SecretInput {
    fit_method!();
    look_methods!();

    #[must_use]
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    #[must_use]
    pub fn revealable(mut self, revealable: bool) -> Self {
        self.revealable = revealable;
        self
    }

    #[must_use]
    pub fn on_toggle(mut self, toggle: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(std::rc::Rc::new(toggle));
        self
    }
}

impl RenderOnce for SecretInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let masked = !self.visible;
        self.state
            .update(cx, |state, cx| state.set_masked(masked, window, cx));
        let focus = self.state.read(cx).presentation().focus_handle().clone();
        let control = FormInput {
            testid: self.testid.clone(),
            state: self.state.clone(),
            look: BoxLook {
                appearance: InputAppearance::Inline,
                // The group draws the one border.
                bare: true,
                ..self.look
            },
            label: self.label,
            prefix: None,
            fit: None,
        };
        let mut eye = addon_button(
            format!("{}-reveal", self.testid),
            "",
            if self.visible { "eye-closed" } else { "eye" },
        )
        .label(self.reveal_label.clone())
        .pressed(self.visible)
        .disabled(!self.revealable);
        // A disabled eye says why.
        if !self.revealable {
            eye = eye.tooltip(tooltip_card(self.reveal_label));
        }
        if let Some(toggle) = self.on_toggle {
            eye = eye.on_press(move |w, c| toggle(w, c));
        }
        let marked = mark(
            format!("{}-field", self.testid),
            input_group(format!("{}-group", self.testid))
                .size(self.look.size)
                .invalid(self.look.invalid)
                .disabled(self.look.disabled)
                .control(control, &focus)
                .addon(Align::InlineEnd, eye),
        )
        .flag("masked", masked);
        fitted(self.fit, marked.into_any_element())
    }
}

#[derive(IntoElement)]
pub struct NumberStepper {
    testid: SharedString,
    state: Entity<InputState>,
    look: BoxLook,
    label: Option<SharedString>,
    fit: Option<Fit>,
}

/// A number input with step buttons, from gpui-base's `NumberInput`.
pub fn number_stepper(
    testid: impl Into<SharedString>,
    state: &Entity<InputState>,
) -> NumberStepper {
    NumberStepper {
        testid: testid.into(),
        state: state.clone(),
        look: BoxLook::default(),
        label: None,
        fit: None,
    }
}

impl NumberStepper {
    fit_method!();
    look_methods!();
}

impl RenderOnce for NumberStepper {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The web's stepper is an input group.
        self.look.keeps_fill = true;
        let boxed = render_box!(
            self,
            window,
            cx,
            false,
            None,
            // `NumberInput` has no read-only mode, so a read-only value is a plain input: no step
            // buttons and no arrow stepping.
            if self.look.readonly {
                framed(Input::new(&self.state), self.look.text_size())
                    .h_full()
                    .appearance(false)
                    .disabled(self.look.disabled)
                    .readonly(true)
                    .when_some(self.label.clone(), |input, label| input.aria_label(label))
                    .into_any_element()
            } else {
                // The base input, for the web's stacked chevrons at the right.
                framed(NumberInput::new(&self.state), self.look.text_size())
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .stepper(true)
                    .controls_right()
                    // The web's spin arrows stand in the box's own right padding.
                    .mr(px(-lengths::S_4))
                    .disabled(self.look.disabled)
                    .increment_button(|button| step_button(button, "number-step-up", "chevron-up"))
                    .decrement_button(|button| {
                        step_button(button, "number-step-down", "chevron-down")
                    })
                    .input(
                        // The box pads the text; the editor adds none.
                        framed(Input::new(&self.state), self.look.text_size())
                            .appearance(false)
                            .h_full()
                            .flex_1()
                            .font_family(crate::controls::DATA_FONT)
                            .disabled(self.look.disabled),
                    )
                    .when_some(self.label.clone(), |input, label| {
                        input.accessibility_label(label)
                    })
                    .into_any_element()
            }
        );
        // The web's number field is an input group.
        let field = mark("number-field-group", div().child(boxed)).data("slot", "input-group");
        fitted(self.fit, field.into_any_element())
    }
}

/// The web's step button column: as wide as its glyph.
const STEP_W: f32 = 12.0;

/// One half of the step column.
fn step_button(button: Button, testid: &'static str, glyph: &'static str) -> Button {
    let glyph = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph).size(12.0));
    button
        .w(px(STEP_W))
        .text_color(colours::FG_MUTED.hsla())
        .hover(|style| style.bg(colours::BG_ELEVATED.hsla()))
        .child(mark(testid, glyph))
}

/// A short error message, or a bulleted list of several. Duplicates show once.
pub fn error_text(
    errors: impl IntoIterator<Item = impl Into<SharedString>>,
) -> Option<impl IntoElement> {
    let mut unique: Vec<SharedString> = Vec::new();
    for error in errors.into_iter().map(Into::into) {
        if !unique.contains(&error) {
            unique.push(error);
        }
    }
    let first = unique.first()?.clone();
    let body = if unique.len() == 1 {
        div().child(text(first)).into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .pl(px(lengths::S_6))
            .children(
                unique
                    .into_iter()
                    .map(|error| div().child(text(SharedString::from(format!("• {error}"))))),
            )
            .into_any_element()
    };
    Some(
        mark(
            "field-error",
            div()
                .text_scale(TextSize::Sm)
                .text_color(colours::ERROR.hsla())
                .child(body),
        )
        .widget(Widget {
            role: Some(Role::Alert),
            ..Widget::default()
        }),
    )
}

/// [`error_text`] of one message under `testid`, for a control outside a `field`.
pub fn field_error(testid: impl Into<SharedString>, message: impl Into<SharedString>) -> Mark<Div> {
    mark(testid, error_block(message))
}

/// [`field_error`] with no test id, for a caller that marks or places it itself.
pub fn error_block(message: impl Into<SharedString>) -> Div {
    div().children(error_text([message.into()]))
}

#[cfg(all(test, feature = "record"))]
mod tests {
    use gpui::{
        AppContext as _, Context, Entity, IntoElement, Modifiers, Render, TestAppContext, Window,
    };
    use gpui_component::input::InputState;

    use super::{Align, InputAppearance, form_input, input_group};
    use crate::mark::record::{self, Node, find};
    use crate::mark::text;

    struct Probe {
        state: Entity<InputState>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let focus = self.state.read(cx).presentation().focus_handle().clone();
            record::frame(
                input_group("group")
                    .addon(Align::InlineStart, text("EUR"))
                    .control(
                        form_input("inner", &self.state).appearance(InputAppearance::Inline),
                        &focus,
                    )
                    .into_element(),
            )
        }
    }

    fn focused(node: &Node) -> bool {
        node.data
            .iter()
            .any(|(name, value)| name == "focused" && value == "true")
    }

    #[gpui::test]
    fn clicking_an_addon_focuses_the_control_and_the_group_follows(cx: &mut TestAppContext) {
        cx.update(|app| {
            gpui_component::init(app);
            app.set_reduce_motion(true);
        });
        record::reset();
        let (_, cx) = cx.add_window_view(|window, cx| Probe {
            state: cx.new(|cx| InputState::new(window, cx)),
        });
        cx.run_until_parked();
        let roots = record::tree();
        assert!(
            !focused(find(&roots, "group").expect("group")),
            "idle group is not focused"
        );

        let addon = find(&roots, "input-group-addon").expect("addon").bounds;
        cx.simulate_click(addon.center(), Modifiers::none());
        cx.run_until_parked();
        let roots = record::tree();
        assert!(
            focused(find(&roots, "group").expect("group")),
            "the group takes the focus ring"
        );
        assert!(
            find(&roots, "inner").expect("inner").focused,
            "the control holds the focus"
        );
    }
}
