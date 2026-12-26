//! A field with completion, coloured and tinted ranges and a hover over them.
//!
//! gpui-component's completion menu belongs to its code editor. Here the input keeps the focus,
//! the list draws under it and `AutocompleteState` reads the keys. Over an `InputState` it is one
//! line; over a `TextareaState` it wraps, grows and keeps line breaks. A code body with
//! completion is a `kira_editor::Editor`, not this.

mod pairs;

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Entity, FontFeatures, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, UnderlineStyle, Window, anchored, canvas, deferred, div, point, px,
};
use gpui_base::input::InputBaseState;
use gpui_component::input::{
    Enter, Escape, IndentInline, InputEvent, InputMode, InputModeKind, MoveDown, MoveUp,
    OutdentInline, TextDecoration, TextareaMode,
};

use crate::forms::{FormTextarea, InputSize, form_input, form_textarea};
use crate::mark::mark;
use crate::overlay::autocomplete::{AutocompleteState, Reply};
use crate::overlay::{Completion, autocomplete, tooltip_card};
use crate::timer::Debounce;
use crate::tokens::{colours, lengths};

pub use pairs::{closing, pair_wrapping};
#[cfg(test)]
mod tests;

/// Rows a list offers at most.
pub const MAX_VISIBLE: usize = 12;

const HOVER_DELAY: Duration = Duration::from_millis(300);

/// One row of the list and what accepting it writes.
pub struct Offer {
    pub label: SharedString,
    pub detail: Option<SharedString>,
    /// Icon name of the row's kind.
    pub kind: Option<SharedString>,
    pub insert: SharedString,
    /// Where the caret lands, counted from the end of `insert`.
    pub caret_back: usize,
}

impl Offer {
    /// An offer that inserts its label.
    pub fn new(label: impl Into<SharedString>) -> Self {
        let label = label.into();
        Self {
            insert: label.clone(),
            label,
            detail: None,
            kind: None,
            caret_back: 0,
        }
    }
}

/// The offers for the bytes `from..to`, which accepting one replaces.
pub struct Offers {
    pub from: usize,
    pub to: usize,
    pub offers: Vec<Offer>,
}

/// A range of the text to light, with a translucent colour.
pub struct Tint {
    pub range: Range<usize>,
    pub colour: Hsla,
    /// The mark the range carries, naming what it is.
    pub part: &'static str,
}

impl Tint {
    /// A reference to a variable that has a value.
    #[must_use]
    pub fn variable(range: Range<usize>, part: &'static str) -> Self {
        Self {
            range,
            colour: colours::VAR_RESOLVED.hsla().opacity(0.22),
            part,
        }
    }

    /// A reference to a variable nothing fills.
    #[must_use]
    pub fn unknown(range: Range<usize>) -> Self {
        Self {
            range,
            colour: colours::WARN.hsla().opacity(0.18),
            part: UNKNOWN_PART,
        }
    }
}

/// The part whose range also carries a wavy rule.
const UNKNOWN_PART: &str = "editor-var-unknown";

/// Lights `tints` over the text of `input`, each range under its own mark; fills its parent.
pub fn tint_layer<M: InputModeKind>(
    input: Entity<InputBaseState<M>>,
    tints: Vec<Tint>,
) -> AnyElement {
    let paint = canvas(
        move |_, window, cx| {
            let input = input.read(cx);
            let clip = input.input_bounds();
            let found = tints
                .iter()
                .filter_map(|t| Some((input.range_to_bounds(&t.range)?, t.colour, t.part)))
                .collect::<Vec<(Bounds<Pixels>, Hsla, &'static str)>>();
            let ranges = found.iter().map(|&(at, colour, part)| {
                let at = div()
                    .bg(colour)
                    .absolute()
                    .left(at.origin.x - clip.origin.x)
                    .top(at.origin.y - clip.origin.y)
                    .w(at.size.width)
                    .h(at.size.height);
                mark(part, at)
            });
            let layer = div().relative().size_full().children(ranges);
            let mut overlay = mark("highlight-overlay", layer).into_any_element();
            overlay.prepaint_as_root(clip.origin, clip.size.into(), window, cx);
            (clip, found, overlay)
        },
        // A range scrolled out of the box paints nothing over its neighbours.
        |_, (clip, found, mut overlay), window, cx| {
            window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                overlay.paint(window, cx);
                for (bounds, _, part) in found {
                    if part == UNKNOWN_PART {
                        // The rule sits inside the line box's bottom edge.
                        let under = point(bounds.left(), bounds.bottom() - px(lengths::S_2));
                        let rule = UnderlineStyle {
                            thickness: px(lengths::BORDER_WIDTH),
                            color: Some(colours::WARN.hsla()),
                            wavy: true,
                        };
                        window.paint_underline(under, bounds.size.width, &rule);
                    }
                }
            });
        },
    );
    paint.absolute().size_full().into_any_element()
}

/// The input modes a field draws: one line, or a growing box.
pub trait SuggestMode: InputModeKind {
    #[doc(hidden)]
    fn boxed(look: Look<'_, Self>) -> AnyElement;

    #[doc(hidden)]
    fn colour(
        input: &mut InputBaseState<Self>,
        colours: Vec<TextDecoration>,
        cx: &mut Context<InputBaseState<Self>>,
    );
}

/// What the box of a field shows.
#[doc(hidden)]
pub struct Look<'a, M: InputModeKind> {
    testid: SharedString,
    input: &'a Entity<InputBaseState<M>>,
    label: Option<SharedString>,
    prefix: Option<(SharedString, bool)>,
    size: InputSize,
    invalid: bool,
    disabled: bool,
    rows: Option<usize>,
}

macro_rules! suggest_mode {
    ($mode:ty, $form:ident, $sized:expr) => {
        impl SuggestMode for $mode {
            fn boxed(look: Look<'_, Self>) -> AnyElement {
                let mut el = $form(look.testid, look.input)
                    .size(look.size)
                    .invalid(look.invalid)
                    .disabled(look.disabled)
                    .suggests()
                    .font_data();
                el = $sized(el, look.rows);
                if let Some(label) = look.label {
                    el = el.label(label);
                }
                if let Some((prefix, active)) = look.prefix {
                    el = el.prefix(prefix, active);
                }
                el.into_any_element()
            }

            fn colour(
                input: &mut InputBaseState<Self>,
                colours: Vec<TextDecoration>,
                cx: &mut Context<InputBaseState<Self>>,
            ) {
                input.set_decorations(colours, cx);
            }
        }
    };
}

suggest_mode!(InputMode, form_input, |el, _| el);
suggest_mode!(TextareaMode, form_textarea, FormTextarea::rows);

/// What a field suggests, lights and explains.
pub trait SuggestSource: 'static {
    /// The rows to list at `caret`, ranked. `all` asks for every row, as the suggest key does.
    fn offers(&self, text: &str, caret: usize, all: bool, cx: &mut App) -> Option<Offers>;

    fn tints(&self, _text: &str, _cx: &App) -> Vec<Tint> {
        Vec::new()
    }

    /// Text colours, as a code language or a variable name asks.
    fn colours(&self, _text: &str, _cx: &App) -> Vec<TextDecoration> {
        Vec::new()
    }

    /// Lines for the tinted range that holds `offset`.
    fn hover(&self, _text: &str, _offset: usize, _cx: &App) -> Option<Vec<SharedString>> {
        None
    }
}

/// Prefix matches first, then matches inside; a word typed in full offers nothing.
pub fn rank(offers: Vec<Offer>, word: &str) -> Vec<Offer> {
    let word = word.to_lowercase();
    if word.is_empty() {
        return Vec::new();
    }
    let (mut starts, mut inside) = (Vec::new(), Vec::new());
    for offer in offers {
        let label = offer.label.to_lowercase();
        if label == word {
            continue;
        }
        if label.starts_with(&word) {
            starts.push(offer);
        } else if label.contains(&word) {
            inside.push(offer);
        }
    }
    starts.append(&mut inside);
    starts.truncate(MAX_VISIBLE);
    starts
}

/// [`rank`], or every offer when `keep_all`: the caller's case where no typed word narrows.
pub fn narrow(offers: Vec<Offer>, word: &str, keep_all: bool) -> Vec<Offer> {
    if keep_all { offers } else { rank(offers, word) }
}

struct Open {
    from: usize,
    to: usize,
    offers: Vec<Offer>,
    state: AutocompleteState,
    /// Enter accepts only after an arrow key, so it never steals a submit.
    moved: bool,
    /// The selection the offers were made for.
    selection: Range<usize>,
    all: bool,
}

struct Hover {
    lines: Vec<SharedString>,
    at: Point<Pixels>,
}

pub struct SuggestField<M: SuggestMode = InputMode> {
    testid: SharedString,
    input: Entity<InputBaseState<M>>,
    source: Rc<dyn SuggestSource>,
    open: Option<Open>,
    hover: Option<Hover>,
    hovered: Option<usize>,
    hover_wait: Debounce<Self>,
    auto_close: bool,
    accepting: bool,
    label: Option<SharedString>,
    prefix: Option<(SharedString, bool)>,
    size: InputSize,
    invalid: bool,
    disabled: bool,
    rows: Option<usize>,
    _changes: Subscription,
    _caret: Subscription,
}

impl<M: SuggestMode> SuggestField<M> {
    /// The input stays the caller's: it reads the value and its Enter and Blur events there.
    pub fn new(
        testid: impl Into<SharedString>,
        input: &Entity<InputBaseState<M>>,
        source: Rc<dyn SuggestSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.subscribe_in(input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => {
                this.close_hover(cx);
                if !std::mem::take(&mut this.accepting) {
                    this.suggest(false, cx);
                }
            }
            InputEvent::Blur | InputEvent::PressEnter { .. } => this.close(cx),
            InputEvent::Focus => {}
        });
        // A caret moved without an edit leaves offers made for another word.
        let caret = cx.observe(input, |this, input, cx| {
            let selection = input.read(cx).selected_range();
            if let Some(open) = this.open.as_ref()
                && open.selection != selection
            {
                let all = open.all;
                this.suggest(all, cx);
            }
        });
        Self {
            testid: testid.into(),
            input: input.clone(),
            source,
            open: None,
            hover: None,
            hovered: None,
            hover_wait: Debounce::new(HOVER_DELAY),
            auto_close: true,
            accepting: false,
            label: None,
            prefix: None,
            size: InputSize::default(),
            invalid: false,
            disabled: false,
            rows: None,
            _changes: changes,
            _caret: caret,
        }
    }

    /// The name a spec finds the input by.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn size(mut self, size: InputSize) -> Self {
        self.size = size;
        self
    }

    /// Words drawn inside the box, ahead of the text.
    #[must_use]
    pub fn prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.prefix = Some((prefix.into(), false));
        self
    }

    /// Lights the prefix while its value is applied.
    pub fn set_prefix_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if let Some((_, lit)) = self.prefix.as_mut()
            && *lit != active
        {
            *lit = active;
            cx.notify();
        }
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            cx.notify();
        }
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            if disabled {
                self.open = None;
            }
            cx.notify();
        }
    }

    /// Off where quotes and brackets must not pair, as in prose.
    #[must_use]
    pub fn auto_close(mut self, auto_close: bool) -> Self {
        self.auto_close = auto_close;
        self
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn input(&self) -> &Entity<InputBaseState<M>> {
        &self.input
    }

    /// Lists every offer at the caret.
    pub fn list_all(&mut self, cx: &mut Context<Self>) {
        self.suggest(true, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open.take().is_some() {
            cx.notify();
        }
    }

    fn suggest(&mut self, all: bool, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let (text, caret) = (input.value(), input.cursor());
        let selection = input.selected_range();
        let found = self.source.offers(&text, caret, all, cx);
        self.open = found.filter(|f| !f.offers.is_empty()).map(
            |Offers {
                 from,
                 to,
                 mut offers,
             }| {
                offers.truncate(MAX_VISIBLE);
                Open {
                    from,
                    to,
                    offers,
                    state: AutocompleteState { selected: Some(0) },
                    moved: false,
                    selection,
                    all,
                }
            },
        );
        cx.notify();
    }

    fn accept(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        if at >= open.offers.len() {
            return;
        }
        let offer = open.offers.swap_remove(at);
        self.accepting = true;
        self.input.update(cx, |input, cx| {
            let end = open.from + offer.insert.len() - offer.caret_back;
            input.set_selected_range(open.from..open.to, cx);
            input.replace(offer.insert, window, cx);
            input.set_selected_range(end..end, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// A list key; the input keeps it while no list is open.
    fn list_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if key == "enter" && !open.moved {
            self.close(cx);
            return;
        }
        let len = open.offers.len();
        let selected = open.state.selected;
        match open.state.key(len, key) {
            Reply::Ignored => return,
            Reply::Moved => {
                // The list stops at its ends.
                let wrapped = (key == "up" && selected == Some(0))
                    || (key == "down" && selected == Some(len - 1));
                if wrapped {
                    open.state.selected = selected;
                }
                open.moved = true;
                cx.notify();
            }
            Reply::Accept(at) => self.accept(at, window, cx),
            Reply::Dismiss => self.close(cx),
        }
        cx.stop_propagation();
    }

    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The suggest key, as the code editor binds it.
        if event.keystroke.key == "space" && event.keystroke.modifiers.control {
            self.list_all(cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        let Some(key) = pairs::typed_key(event) else {
            return;
        };
        let input = self.input.read(cx);
        // Wrapping a selection stays where typed openers must not pair.
        if !self.auto_close && input.selected_range().is_empty() {
            return;
        }
        let Some(edit) = pairs::paired(&input.value(), input.selected_range(), key) else {
            return;
        };
        pairs::apply(&self.input, edit, window, cx);
    }

    fn close_hover(&mut self, cx: &mut Context<Self>) {
        self.hovered = None;
        self.hover_wait.cancel();
        if self.hover.take().is_some() {
            cx.notify();
        }
    }

    fn pointer_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let text = input.value();
        // A range scrolled out of the box is not under the pointer.
        if !input.input_bounds().contains(&at) {
            self.close_hover(cx);
            return;
        }
        let under = self.source.tints(&text, cx).into_iter().find_map(|tint| {
            let found = input.range_to_bounds(&tint.range)?;
            found
                .contains(&at)
                .then(|| (tint.range.start, point(at.x, found.top())))
        });
        let Some((offset, top)) = under else {
            self.close_hover(cx);
            return;
        };
        if self.hovered == Some(offset) {
            return;
        }
        self.close_hover(cx);
        self.hovered = Some(offset);
        let Some(lines) = self.source.hover(&text, offset, cx) else {
            return;
        };
        self.hover_wait.call(cx, move |this, cx| {
            this.hover = Some(Hover { lines, at: top });
            cx.notify();
        });
    }

    fn underlay(&self, cx: &App) -> Option<AnyElement> {
        let tints = self.source.tints(&self.input.read(cx).value(), cx);
        (!tints.is_empty()).then(|| tint_layer(self.input.clone(), tints))
    }

    fn list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.open.as_ref()?;
        let items = open
            .offers
            .iter()
            .map(|o| {
                let mut item = Completion::new(o.label.clone());
                item.detail.clone_from(&o.detail);
                item.kind.clone_from(&o.kind);
                item
            })
            .collect();
        let field = cx.entity().downgrade();
        let list = autocomplete(items, open.state.selected).on_pick(move |at, window, cx| {
            field
                .update(cx, |field, cx| field.accept(at, window, cx))
                .ok();
        });
        Some(
            deferred(
                div()
                    .absolute()
                    .top_full()
                    .left_0()
                    .occlude()
                    // A click on the list must not blur the input.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .child(list),
            )
            .into_any_element(),
        )
    }

    fn hover_card(&self) -> Option<AnyElement> {
        let hover = self.hover.as_ref()?;
        let mut lines = hover.lines.iter();
        let mut card = tooltip_card(lines.next()?.clone()).testid("autocomplete-hover");
        let rest: Vec<&str> = lines.map(SharedString::as_ref).collect();
        if !rest.is_empty() {
            card = card.details(rest.join("\n"));
        }
        // Above the field, so it never covers the pointer.
        Some(
            deferred(
                anchored()
                    .anchor(gpui::Anchor::BottomLeft)
                    .position(hover.at)
                    .snap_to_window_with_margin(px(4.0))
                    .child(card),
            )
            .into_any_element(),
        )
    }
}

impl SuggestField<TextareaMode> {
    /// Gives the box `rows` lines.
    #[must_use]
    pub fn rows(mut self, rows: usize, cx: &mut Context<Self>) -> Self {
        self.input.update(cx, |state, cx| state.set_rows(rows, cx));
        self.rows = Some(rows);
        self
    }
}

impl<M: SuggestMode> Render for SuggestField<M> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.input.read(cx).value();
        let colours = self.source.colours(&text, cx);
        self.input
            .update(cx, |input, cx| M::colour(input, colours, cx));
        let field = M::boxed(Look {
            testid: self.testid.clone(),
            input: &self.input,
            label: self.label.clone(),
            prefix: self.prefix.clone(),
            size: self.size,
            invalid: self.invalid,
            disabled: self.disabled,
            rows: self.rows,
        });
        let underlay = self.underlay(cx);
        let list = self.list(cx);
        let hover = self.hover_card();
        let mut wrapper = div()
            .id(SharedString::from(format!("{}:suggest", self.testid)))
            .relative()
            .w_full()
            .min_w_0();
        // A URL or a filter is data: `://` and `!=` stay the characters typed.
        wrapper.text_style().font_features = Some(FontFeatures::disable_ligatures());
        wrapper
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.list_key("down", window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.list_key("up", window, cx);
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                // A growing box would indent instead of leaving.
                if this.open.is_none() && M::MULTI_LINE {
                    window.focus_next(cx);
                    cx.stop_propagation();
                } else {
                    this.list_key("tab", window, cx);
                }
            }))
            .capture_action(cx.listener(|_, _: &OutdentInline, window, cx| {
                if M::MULTI_LINE {
                    window.focus_prev(cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, action: &Enter, window, cx| {
                this.list_key("enter", window, cx);
                // Shift+Enter would still break the line of a box that only wraps.
                if M::MULTI_LINE && action.shift {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                this.list_key("escape", window, cx);
            }))
            .capture_key_down(cx.listener(Self::keys))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.pointer_at(event.position, cx);
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.close_hover(cx);
                }
            }))
            .child(field)
            .children(underlay)
            .children(list)
            .children(hover)
    }
}
