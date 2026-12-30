//! The press seam of every clickable control: click, Enter and Space, one handler.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, Keystroke, MouseButton, ParentElement as _, Pixels, Point, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled as _, Toggled, Window, canvas, div,
};

use super::DISABLED_ALPHA;
use super::quiet::single_line;
use crate::mark::{mark, text};
use crate::style::{FocusRing as _, KiraStyle as _};
use crate::tokens::colours;

/// What a press runs.
pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// The focus handle kept for `id` across frames; a tab stop.
///
/// Keyed by `id` under the caller's element id stack, so two callers at different depths hold two
/// handles. To focus another element, pass it this handle instead of looking the id up again.
pub fn focus_for(id: &SharedString, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone()
}

/// The kind of a pressed thing, which fixes its cursor, chosen fill and role.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FaceKind {
    Control,
    Row,
    Cell,
    Tab,
    Link,
    /// A value that a press turns into its editor.
    Text,
}

/// How a pressed thing answers the pointer and the keyboard.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    kind: FaceKind,
    selected: bool,
    disabled: bool,
    hover: Option<Hsla>,
    hover_ink: Option<Hsla>,
}

impl Face {
    /// The resting face of a kind: a link and an editable value have no hover fill.
    pub fn new(kind: FaceKind) -> Self {
        let hover = match kind {
            FaceKind::Control | FaceKind::Row | FaceKind::Cell | FaceKind::Tab => {
                Some(colours::BG_INPUT.hsla())
            }
            FaceKind::Link | FaceKind::Text => None,
        };
        Self {
            kind,
            selected: false,
            disabled: false,
            hover,
            hover_ink: None,
        }
    }

    /// Fills it with the chosen colour of its kind and drops the hover fill.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Fades it; it takes no hover, ring or cursor.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Replaces the hover fill, as a filled button does, or removes it.
    #[must_use]
    pub fn hover(mut self, fill: impl Into<Option<Hsla>>) -> Self {
        self.hover = fill.into();
        self
    }

    /// The text colour under the pointer.
    #[must_use]
    pub fn hover_ink(mut self, ink: Hsla) -> Self {
        self.hover_ink = Some(ink);
        self
    }
}

pub trait Faced {
    /// Hover, chosen fill, focus ring, cursor, disabled fade and role of a pressed thing. It is
    /// the one caller of `hover` on an element: a second call on it panics in a debug build.
    #[must_use]
    fn face(self, face: Face) -> Self;
}

impl Faced for Stateful<Div> {
    fn face(self, face: Face) -> Self {
        let el = match face.kind {
            FaceKind::Control => self.role(Role::Button),
            FaceKind::Tab => self.role(Role::Tab),
            FaceKind::Link => self.role(Role::Link),
            // A row's role depends on what it holds; its caller states it.
            FaceKind::Row | FaceKind::Cell | FaceKind::Text => self,
        };
        if face.disabled {
            return el.opacity(DISABLED_ALPHA);
        }
        let mut el = el.focus_ring();
        el = match face.kind {
            FaceKind::Link => el.cursor_pointer(),
            FaceKind::Text => el.cursor_text(),
            _ => el,
        };
        if face.selected {
            el = el.bg(match face.kind {
                FaceKind::Tab => colours::BG_ELEVATED.hsla(),
                _ => colours::SELECT.hsla(),
            });
        }
        let fill = face.hover.filter(|_| !face.selected);
        let (ink, underline) = (face.hover_ink, face.kind == FaceKind::Link);
        if fill.is_none() && ink.is_none() && !underline {
            return el;
        }
        el.hover(move |mut style| {
            if let Some(fill) = fill {
                style = style.bg(fill);
            }
            if let Some(ink) = ink {
                style = style.text_color(ink);
            }
            if underline {
                style = style.underline();
            }
            style
        })
    }
}

/// [`pressable`] with its [`Face`]: what nearly every control calls.
pub fn press(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    face: Face,
    on_press: Option<Press>,
) -> Stateful<Div> {
    pressable(id, focus, face.disabled, on_press).face(face)
}

/// [`press`] for one radio of a set.
pub fn radio_press(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    checked: bool,
    face: Face,
    on_press: Option<Press>,
) -> Stateful<Div> {
    press(id, focus, face, on_press)
        .role(Role::RadioButton)
        .aria_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        })
}

/// The pointer half of a press, with the click count, for an element that keys reach another way:
/// its list, its strip or its grid.
pub fn pointer_press<E: StatefulInteractiveElement>(
    element: E,
    press: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> E {
    element.on_click(move |event, window, cx| {
        if !matches!(event, ClickEvent::Keyboard(_)) {
            press(event.click_count(), window, cx);
        }
    })
}

/// An element that takes focus and presses on click, or on Enter or Space while it is focused
/// itself: a focused child keeps its keys. A disabled one does neither.
pub fn pressable(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    disabled: bool,
    on_press: Option<Press>,
) -> Stateful<Div> {
    let el = div().id(id);
    if disabled {
        return el;
    }
    let el = el.track_focus(focus);
    match on_press {
        None => el,
        Some(press) => split_press(el, focus, press.clone(), press),
    }
}

/// A press whose pointer and keys do different things, such as a tab title: a click gives its
/// strip the focus back, a key activates the tab.
pub fn split_press(
    el: Stateful<Div>,
    focus: &FocusHandle,
    by_pointer: Press,
    by_key: Press,
) -> Stateful<Div> {
    let own = focus.clone();
    // GPUI also clicks on the key's release; the key press below is the one that counts.
    pointer_press(el, move |_, window, cx| by_pointer(window, cx)).on_key_down(
        move |event: &KeyDownEvent, window, cx| {
            // Stopping a child's key would also keep a space out of a text box in the row.
            if own.is_focused(window) && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                by_key(window, cx);
            }
        },
    )
}

/// A press on a part of a pressable row, by pointer only: the row sees neither the button nor the
/// click.
pub fn inner_press(
    id: impl Into<ElementId>,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_press(window, cx);
        })
}

/// `child` in a box of its own, that box written to `held` as drawn: where a menu opened under it
/// goes.
pub fn measured(held: Rc<Cell<Bounds<Pixels>>>, child: impl IntoElement) -> Div {
    div().relative().child(child).child(bounds_probe(held))
}

/// [`measured`] for a box that can't be wrapped: a child that keeps `held` on the bounds of its
/// positioned parent.
pub fn bounds_probe(held: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    canvas(move |bounds, _, _| held.set(bounds), |_, (), _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// A press handed the bounds of the pressed box, so what it opens hangs under it however the press
/// came: never the pointer, which a key press leaves anywhere. The box writes `drawn`, through
/// [`measured`] or [`bounds_probe`].
pub fn press_at(
    drawn: Rc<Cell<Bounds<Pixels>>>,
    press: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> Press {
    Rc::new(move |window, cx| press(drawn.get(), window, cx))
}

/// A value shown as quiet data text that a press turns into its editor.
pub fn value_button(
    id: impl Into<SharedString>,
    focus: &FocusHandle,
    value: impl Into<SharedString>,
    disabled: bool,
    press: Press,
) -> Stateful<Div> {
    // Read only is not disabled: the value stays at full strength.
    pressable(id.into(), focus, disabled, Some(press))
        .face(Face::new(FaceKind::Text))
        .flex_1()
        .min_w_0()
        .truncate()
        .font_data()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(single_line(value.into())))
}

/// What opens a row's menu at a point, in window coordinates.
pub type MenuAt = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;

/// Alt+Down, which opens what hangs under the focused element.
pub fn is_popup_key(stroke: &Keystroke) -> bool {
    stroke.key == "down" && stroke.modifiers.alt
}

/// Alt+Up or Alt+Down alone, which moves the focused row one place: -1 or 1.
pub fn reorder_step(stroke: &Keystroke) -> Option<isize> {
    let held = stroke.modifiers;
    if !held.alt || held.shift || held.control || held.platform || held.function {
        return None;
    }
    match stroke.key.as_str() {
        "up" => Some(-1),
        "down" => Some(1),
        _ => None,
    }
}

/// A button around content that draws itself, such as a chip or a glyph. Its press goes no
/// further, so it may lie in a row that presses too. The caller sizes and marks it.
pub fn press_face(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    name: impl Into<SharedString>,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let press: Press = Rc::new(move |window, cx| {
        cx.stop_propagation();
        press(window, cx);
    });
    let face = Face::new(FaceKind::Control).hover(None);
    self::press(id, focus, face, Some(press)).aria_label(name.into())
}

/// A right click opens a menu at the pointer, for a target that takes no focus: the empty space
/// of a panel, or a part of a row whose own keys open menus. A row uses [`RowMenu`].
pub fn pointer_menu<E: gpui::InteractiveElement>(
    element: E,
    open: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
) -> E {
    element.on_mouse_down(MouseButton::Right, move |event, window, cx| {
        cx.stop_propagation();
        open(event.position, window, cx);
    })
}

/// The context menu key or Shift+F10.
pub fn is_menu_key(stroke: &Keystroke) -> bool {
    stroke.key == "menu" || (stroke.key == "f10" && stroke.modifiers.shift)
}

pub trait RowMenu {
    /// A right click opens the menu at the pointer; the menu key and Shift+F10 open it under the
    /// element. `focus` is the handle the element tracks: a right click focuses it first, so the
    /// closing menu gives the focus back to the row.
    #[must_use]
    fn row_menu(self, focus: &FocusHandle, open: MenuAt) -> Self;
}

impl RowMenu for Stateful<Div> {
    fn row_menu(self, focus: &FocusHandle, open: MenuAt) -> Self {
        let under = Rc::new(Cell::new(Point::default()));
        let drawn = under.clone();
        let (focus, pointed) = (focus.clone(), open.clone());
        self.relative()
            .child(
                canvas(
                    move |bounds, _, _| drawn.set(bounds.bottom_left()),
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                window.focus(&focus, cx);
                pointed(event.position, window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if is_menu_key(&event.keystroke) {
                    cx.stop_propagation();
                    open(under.get(), window, cx);
                }
            })
    }
}

/// Runs `press` on a double-click, which then goes no further; a single click passes through.
pub fn double_press<E: StatefulInteractiveElement>(
    element: E,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> E {
    element.on_click(move |event, window, cx| {
        if event.click_count() == 2 {
            cx.stop_propagation();
            press(window, cx);
        }
    })
}

/// Where a [`link_words`] stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinkLook {
    /// On one line, in the accent.
    Line,
    /// In the accent, on as many lines as the words need.
    Wrap,
    /// The title of its card: two lines at most, in the info colour.
    Heading,
}

/// Words that open something outside the app, with the link role.
pub fn link_words(
    testid: &'static str,
    key: impl Into<SharedString>,
    words: impl Into<SharedString>,
    look: LinkLook,
    focus: &FocusHandle,
    press: Press,
) -> impl IntoElement {
    let words = words.into();
    let link = self::press(key.into(), focus, Face::new(FaceKind::Link), Some(press))
        .min_w_0()
        .child(text(words.clone()));
    let link = match look {
        LinkLook::Line => link.truncate().text_color(colours::ACCENT.hsla()),
        LinkLook::Wrap => link.text_color(colours::ACCENT.hsla()),
        LinkLook::Heading => link
            .flex_1()
            .clamp_lines(2)
            .medium()
            .text_color(colours::INFO.hsla()),
    };
    mark(testid, link).role(Role::Link, words).focus(focus)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        AppContext as _, Context, Entity, FocusHandle, IntoElement, KeyUpEvent, Keystroke,
        ParentElement as _, Render, TestAppContext, Window,
    };
    use gpui_component::input::{Input, InputState};

    use super::pressable;

    struct Host(FocusHandle, Rc<Cell<u32>>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.1.clone();
            let press =
                Rc::new(move |_: &mut Window, _: &mut gpui::App| count.set(count.get() + 1));
            pressable("button", &self.0, false, Some(press))
        }
    }

    /// GPUI clicks a focused element on the release of Enter and Space, after the press ran.
    #[gpui::test]
    fn a_key_press_and_release_runs_the_press_once(cx: &mut TestAppContext) {
        let count = Rc::new(Cell::new(0));
        let focus = cx.update(|cx| cx.focus_handle());
        let (handle, seen) = (focus.clone(), count.clone());
        let (_, cx) = cx.add_window_view(move |_, _| Host(handle, seen));
        cx.update(|window, cx| window.focus(&focus, cx));
        cx.run_until_parked();
        for key in ["enter", "space"] {
            cx.simulate_keystrokes(key);
            cx.simulate_event(KeyUpEvent {
                keystroke: Keystroke::parse(key).unwrap(),
            });
        }
        assert_eq!(count.get(), 2);
    }

    struct Editing(FocusHandle, Entity<InputState>, Rc<Cell<u32>>);

    impl Render for Editing {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.2.clone();
            let press =
                Rc::new(move |_: &mut Window, _: &mut gpui::App| count.set(count.get() + 1));
            pressable("row", &self.0, false, Some(press)).child(Input::new(&self.1))
        }
    }

    #[gpui::test]
    fn a_text_box_in_a_pressable_row_takes_a_space(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let (host, cx) = cx.add_window_view(move |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            Editing(cx.focus_handle(), input, seen)
        });
        let input = cx.update(|_, cx| host.read(cx).1.clone());
        cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("a space b");
        cx.update(|_, cx| assert_eq!(input.read(cx).value().as_ref(), "a b"));
        assert_eq!(count.get(), 0);
    }
}
