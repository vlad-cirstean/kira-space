//! The row of a list that is no tree: checkbox, leading glyph, title or body, meta and actions.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, FocusHandle, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Pixels, Point, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled as _, Toggled, Window, div, px,
};

use crate::controls::{
    DISABLED_ALPHA, MenuAt, Press, RowMenu as _, focus_for, muted_sm, pressable,
};
use crate::forms::check_square;
use crate::layout::row;
use crate::mark::{Widget, mark, text};
use crate::scale::{HAIRLINE, Height, Radius, Space};
use crate::style::{FocusRing as _, KiraStyle as _, Truncate};
use crate::tokens::{Colour, colours};

type OnCheck = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Holds a row's button: its click and its Enter and Space do not reach the row.
pub fn row_action(element: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_key_down(|event: &KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
            }
        })
        .child(element)
}

/// Holds a row's inline editor: its press does not reach the row, its keys all reach the box.
pub fn row_editor(element: impl IntoElement) -> Div {
    div()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(element)
}

/// The pointer half of a row's press, on the part of a row that toggles it while the row holds
/// the focus and its list reads the keys (`roving`, `virtual_list`): no second focus stop.
pub fn row_press<E: StatefulInteractiveElement>(
    element: E,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> E {
    element.on_click(move |_, window, cx| press(window, cx))
}

/// The look of a row of a card or panel rather than of a list. Such a row takes no option role,
/// label, selected fill, border ring or default height: only what is set here.
#[derive(Clone, Copy, Default)]
pub struct RowLook {
    pub ground: Option<Hsla>,
    pub hover: Option<Hsla>,
    /// The fill while it holds the focus.
    pub focus: Option<Hsla>,
    pub radius: Option<Radius>,
    pub pad_y: Option<Space>,
    /// Between its pieces, in place of the list row's.
    pub gap: Option<Space>,
    /// The border ring while it holds the focus from the keys.
    pub ring: bool,
    /// A hairline under it.
    pub rule: bool,
    /// A hairline all round in this colour, its width taken from the side padding so the words
    /// stay put.
    pub edge: Option<Hsla>,
    /// The option role, named by the title, with [`ItemRow::selected`] stated. A card row that
    /// only presses is [`ItemRow::button`].
    pub option: bool,
    /// Keeps the arrow pointer, as a web row with `cursor-default` does.
    pub plain_cursor: bool,
    /// As wide as its content, not its container.
    pub hug: bool,
}

#[derive(IntoElement)]
pub struct ItemRow {
    testid: SharedString,
    title: SharedString,
    note: Option<SharedString>,
    inset: Space,
    focus: Option<FocusHandle>,
    before: Vec<AnyElement>,
    leading: Vec<AnyElement>,
    meta: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    selected: bool,
    fill: bool,
    ink: Option<Colour>,
    disabled: bool,
    height: Option<Pixels>,
    look: Option<RowLook>,
    group: Option<SharedString>,
    expanded: Option<bool>,
    body: Option<AnyElement>,
    pieces: Option<(Space, Vec<AnyElement>)>,
    overlay: Option<AnyElement>,
    check: Option<(Toggled, OnCheck)>,
    menu: Option<MenuAt>,
    on_press: Option<Press>,
    focus_key: Option<SharedString>,
    data: Vec<(SharedString, SharedString)>,
    band: Option<(Colour, Colour)>,
    button: bool,
}

/// One row of a list, one row height high. `title` is also its accessible name.
pub fn list_row(testid: impl Into<SharedString>, title: impl Into<SharedString>) -> ItemRow {
    ItemRow {
        testid: testid.into(),
        title: title.into(),
        note: None,
        inset: Space::S4,
        focus: None,
        before: Vec::new(),
        leading: Vec::new(),
        meta: Vec::new(),
        actions: Vec::new(),
        selected: false,
        fill: false,
        ink: None,
        disabled: false,
        height: None,
        look: None,
        group: None,
        expanded: None,
        body: None,
        pieces: None,
        overlay: None,
        check: None,
        menu: None,
        on_press: None,
        focus_key: None,
        data: Vec::new(),
        band: None,
        button: false,
    }
}

impl ItemRow {
    push_methods!(
        /// Drawn before a check row's square: a depth spacer, a twisty. Its press is not the row's.
        before_check => before,
        leading => leading,
        meta => meta,
        /// A button at the end of the row; its press is not the row's.
        action => actions,
    );
    press_methods!();

    /// Muted words that follow the title.
    #[must_use]
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The side padding, for a row that lines up with a tree's rows.
    #[must_use]
    pub fn inset(mut self, inset: Space) -> Self {
        self.inset = inset;
        self
    }

    /// A handle the caller holds, as a virtual list's rows do.
    #[must_use]
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// The colour of the title.
    #[must_use]
    pub fn ink(mut self, ink: Colour) -> Self {
        self.ink = Some(ink);
        self
    }

    /// Its height, in place of one row height.
    #[must_use]
    pub fn height(mut self, height: Height) -> Self {
        self.height = Some(height.px());
        self
    }

    /// [`ItemRow::height`] for a height the settings give.
    #[must_use]
    pub fn height_px(mut self, height: Pixels) -> Self {
        self.height = Some(height);
        self
    }

    #[must_use]
    pub fn look(mut self, look: RowLook) -> Self {
        self.look = Some(look);
        self
    }

    /// Names the hover group its parts reveal under.
    #[must_use]
    pub fn group(mut self, name: impl Into<SharedString>) -> Self {
        self.group = Some(name.into());
        self
    }

    /// Whether what the row opens is open.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Drawn in place of the title and note: two lines, or mixed pieces. The row is then as tall
    /// as its body, one row height at least.
    #[must_use]
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    /// Drawn in place of the title and note as the row's own children, `gap` apart, so a share
    /// one of them takes is of the whole row. The row is as tall as they are, one row height at
    /// least.
    #[must_use]
    pub fn pieces(mut self, gap: Space, pieces: Vec<AnyElement>) -> Self {
        self.pieces = Some((gap, pieces));
        self
    }

    /// Drawn last, over the row: an element the caller places absolutely, such as buttons that
    /// show on hover. It keeps its own presses.
    #[must_use]
    pub fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }

    /// A checkbox in front, and the whole row toggles it: `on_toggle` gets the next state. `Mixed`
    /// is a parent with some children checked. Replaces `on_press`.
    #[must_use]
    pub fn check(
        mut self,
        state: Toggled,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.check = Some((state, Rc::new(on_toggle)));
        self
    }

    /// Neither presses nor takes focus. A check row's square is faded; its buttons still work.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The row's menu: a right click, the menu key or Shift+F10.
    #[must_use]
    pub fn row_menu(
        mut self,
        open: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(open));
        self
    }

    /// The resting and hover fills of a row under a coloured parent.
    #[must_use]
    pub fn band(mut self, band: Option<(Colour, Colour)>) -> Self {
        self.band = band;
        self
    }

    /// A row that only presses, no member of a list box: it reads as a button.
    #[must_use]
    pub fn button(mut self) -> Self {
        self.button = true;
        self
    }

    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Takes the box a virtual list gives it, in place of one row height.
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

impl RenderOnce for ItemRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self.focus_key.as_ref().unwrap_or(&self.testid);
        let focus = match self.focus {
            Some(focus) => focus,
            None => focus_for(key, window, cx),
        };
        let selected = self.selected;
        let ink = self.ink;
        let has_body = self.body.is_some() || self.pieces.is_some();
        let pieces_gap = self.pieces.as_ref().map(|(gap, _)| *gap);
        let title = match self.body {
            _ if self.pieces.is_some() => None,
            Some(body) => Some(div().flex_1().min_w_0().child(body).into_any_element()),
            None => Some({
                let title = div()
                    .truncated(Truncate::End)
                    .when_some(ink, |el, ink| el.text_color(ink.hsla()))
                    .child(text(self.title.clone()));
                match self.note {
                    None => title.flex_1().into_any_element(),
                    Some(note) => row(Space::S2)
                        .items_stretch()
                        .flex_1()
                        .min_w_0()
                        .child(title.min_w_0())
                        .child(muted_sm(note))
                        .into_any_element(),
                }
            }),
        };
        let state = self.check.as_ref().map(|(state, _)| *state);
        let press = match self.check {
            Some((state, toggle)) => Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                toggle(state != Toggled::True, window, cx);
            }) as Press),
            None => self.on_press,
        };
        let (band, button) = (self.band, self.button);
        let look = self.look;
        // A card's row states a role only when it is a button or an option.
        let role = match (look, state) {
            (Some(_), _) if button => Some(Role::Button),
            (Some(look), _) => look.option.then_some(Role::ListBoxOption),
            (None, Some(_)) => Some(Role::CheckBox),
            (None, None) if button => Some(Role::Button),
            (None, None) => Some(Role::ListBoxOption),
        };
        let disabled = self.disabled;
        let height = self
            .height
            .or_else(|| look.is_none().then(|| Height::Row.px()));
        let grows = has_body && self.height.is_none();
        let fill = self.fill;
        let line = pressable(key.clone(), &focus, disabled, press)
            .map(|el| match role {
                None => el,
                Some(role) => {
                    let el = el.role(role).aria_label(self.title.clone());
                    match state {
                        Some(state) => el.aria_toggled(state),
                        None if role == Role::ListBoxOption => el.aria_selected(selected),
                        None => el,
                    }
                }
            })
            .when_some(self.expanded, |el, open| el.aria_expanded(open))
            .when_some(self.group, |el, name| el.group(name))
            .flex()
            .items_center()
            .gap_by(
                pieces_gap
                    .or(look.and_then(|look| look.gap))
                    .unwrap_or(Space::S3),
            )
            .when(!look.is_some_and(|look| look.hug), |el| el.w_full())
            .pad_x(self.inset)
            .map(|el| match height {
                _ if fill => el.h_full(),
                Some(height) if grows => el.min_h(height),
                Some(height) => el.h(height),
                None => el,
            })
            .map(|el| match look {
                Some(look) => el
                    .min_w_0()
                    .when(!look.plain_cursor, |el| el.cursor_pointer())
                    .when(look.ring, |el| el.focus_ring())
                    .when(look.rule, |el| el.rule_bottom().edge())
                    .when_some(look.edge, |el, colour| {
                        el.px(self.inset.px() - px(HAIRLINE))
                            .border(px(HAIRLINE))
                            .border_color(colour)
                    })
                    .when_some(look.pad_y, |el, pad| el.pad_y(pad))
                    .when_some(look.radius, |el, radius| el.round(radius))
                    .when_some(look.ground, |el, fill| el.bg(fill))
                    .when_some(look.hover, |el, fill| el.hover(move |el| el.bg(fill)))
                    .when_some(look.focus, |el, fill| el.focus(move |el| el.bg(fill))),
                None => match band {
                    Some((rest, over)) => {
                        let rest = if selected { over } else { rest };
                        let el = el
                            .focus_ring()
                            .bg(rest.hsla())
                            .hover(move |el| el.bg(over.hsla()));
                        // A band takes the place of the neutral selected fill, so a ring says it.
                        el.when(selected, |el| {
                            el.px(self.inset.px() - px(HAIRLINE))
                                .border(px(HAIRLINE))
                                .border_color(colours::FG.hsla())
                                .round(Radius::Sm)
                        })
                    }
                    None if selected => el.focus_ring().bg(colours::SELECT.hsla()),
                    None if disabled => el.focus_ring(),
                    None => el.focus_ring().hover(|el| el.bg(colours::BG_INPUT.hsla())),
                },
            })
            .children(self.before.into_iter().map(row_action))
            .children(state.map(|state| {
                let square = check_square(state).when(disabled, |el| el.opacity(DISABLED_ALPHA));
                mark(format!("{}-check", self.testid), square)
                    .data("slot", "checkbox")
                    .widget(Widget {
                        disabled,
                        role: Some(Role::CheckBox),
                        checked: Some(state),
                        ..Widget::default()
                    })
            }))
            .children(self.leading)
            .children(title)
            .children(self.pieces.into_iter().flat_map(|(_, pieces)| pieces))
            .when(!self.meta.is_empty(), |el| {
                el.child(
                    row(Space::S3)
                        .flex_none()
                        .text_color(colours::FG_SUBTLE.hsla())
                        .children(self.meta),
                )
            })
            .when(!self.actions.is_empty(), |el| {
                let actions = self.actions.into_iter().map(row_action);
                el.child(row(Space::S2).flex_none().children(actions))
            })
            .children(self.overlay)
            .when_some(self.menu, |el, open| el.row_menu(&focus, open));
        let mut marked = mark(self.testid, line).focus(&focus);
        if role.is_some() || look.is_none() {
            if look.is_none() || role == Some(Role::ListBoxOption) {
                marked = marked.selected(selected);
            }
            marked = marked.widget(Widget {
                disabled,
                role,
                label: Some(self.title),
                checked: state,
                ..Widget::default()
            });
        }
        for (name, value) in self.data {
            marked = marked.data(&name, value);
        }
        marked
    }
}
