//! The tab strip: pinned tabs in a fixed lead slot, the rest in a row that scrolls sideways, a
//! preview tab in italics, a rail colour bar on the tab's left edge and a badge with a tooltip
//! beside the title. An unsaved tab shows only what its kind's badge says, as on the web.
//!
//! gpui-component's `TabBar` draws tabs without marks, with neither preview style, dirty state,
//! rail colour, badge nor a pinned slot, so the strip is written here; drag and drop and the
//! scroll handle are gpui's.

use crate::overlay::DelayedTooltip as _;
use crate::overlay::pointed_tip;
use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point, Render,
    RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, canvas, div, px,
};

use crate::controls::{
    Face, FaceKind, Faced as _, Press, chip, is_menu_key, pointer_press, press, split_press,
};
use crate::icon::{file_icon, icon};
use crate::list::drag_ghost;
use crate::mark::{mark, text};
use crate::overlay::tooltip::tooltip_of;
use crate::overlay::{TooltipCard, tooltip_card};
use crate::scale::{DENSE_BOX, IconSize};
use crate::style::sr_only;
use crate::style::{FocusRing as _, KiraStyle as _, TextSize, Truncate, revealed};
use crate::tokens::{Colour, colours, lengths};

#[derive(Clone, Debug)]
pub struct TabItem {
    pub id: SharedString,
    pub title: SharedString,
    pub icon: Option<SharedString>,
    /// A file whose own glyph the tab shows, in place of `icon`.
    pub file_icon: Option<SharedString>,
    pub active: bool,
    /// Replaced by the next tab opened beside it; its title is italic.
    pub preview: bool,
    /// Holds unsaved work. Recorded on the mark, not drawn.
    pub dirty: bool,
    /// Sits in the lead slot, refuses close and move.
    pub pinned: bool,
    /// The colour of the tab's rail edge.
    pub rail: Option<Colour>,
    /// The stored colour behind the rail and the tab's fill.
    pub tint: Option<TabTint>,
    /// A state marker before the title: icon name and tooltip text.
    pub indicator: Option<(SharedString, SharedString)>,
    /// A small marker after the title: icon name and tooltip text.
    pub badge: Option<(SharedString, SharedString)>,
    /// In a set of two or more selected tabs: the status word a screen reader hears.
    pub selected: Option<SharedString>,
    /// `data-tab-kind`, when the owner has kinds.
    pub kind: Option<SharedString>,
    /// The card of the close icon.
    pub close_tip: Option<TooltipCard>,
}

/// A tab's stored colour: its name, the hue the name stands for, and the hue's band fills.
#[derive(Clone, Debug)]
pub struct TabTint {
    pub colour: SharedString,
    pub hue: SharedString,
    pub rest: Colour,
    pub hover: Colour,
}

impl TabItem {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            file_icon: None,
            active: false,
            preview: false,
            dirty: false,
            pinned: false,
            rail: None,
            tint: None,
            indicator: None,
            badge: None,
            kind: None,
            selected: None,
            close_tip: None,
        }
    }

    #[must_use]
    pub fn file_icon(mut self, path: impl Into<SharedString>) -> Self {
        self.file_icon = Some(path.into());
        self
    }

    #[must_use]
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    #[must_use]
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    #[must_use]
    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = preview;
        self
    }

    #[must_use]
    pub fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    #[must_use]
    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    #[must_use]
    pub fn rail(mut self, rail: Option<Colour>) -> Self {
        self.rail = rail;
        self
    }

    #[must_use]
    pub fn tint(mut self, tint: Option<TabTint>) -> Self {
        self.tint = tint;
        self
    }

    #[must_use]
    pub fn indicator(
        mut self,
        icon: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
    ) -> Self {
        self.indicator = Some((icon.into(), tooltip.into()));
        self
    }

    #[must_use]
    pub fn badge(
        mut self,
        icon: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
    ) -> Self {
        self.badge = Some((icon.into(), tooltip.into()));
        self
    }
}

/// A tab released outside the window: the pointer then and where it held the tab.
#[derive(Clone, Copy, Debug)]
pub struct TornOff {
    pub at: Point<Pixels>,
    pub grab: Point<Pixels>,
}

use crate::scale::STRIP_FILE_GLYPH as TAB_FILE_GLYPH;
use crate::scale::STRIP_GLYPH as TAB_GLYPH;
use crate::scale::TAB_MAX_W;

type TearHint = Rc<dyn Fn(&str, &App) -> Option<SharedString>>;
type OnTear = Rc<dyn Fn(&str, TornOff, &mut Window, &mut App)>;
type OnKey = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// The drag in flight, shared by the strip's listeners.
#[derive(Default)]
struct Tearing {
    grab: Point<Pixels>,
    /// The tab under the pointer while a drag is held.
    dragged: Option<SharedString>,
    /// The dragged tab and its hint, while the pointer is outside the window.
    outside: Option<(SharedString, SharedString)>,
}

/// The tab a step of `delta` from the active one lands on, never wrapping.
pub fn step_tab(tabs: &[TabItem], delta: isize) -> Option<usize> {
    let from = tabs.iter().position(|t| t.active)?;
    let to = from.checked_add_signed(delta)?;
    (to < tabs.len()).then_some(to)
}

type OnId = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnMove = Rc<dyn Fn(&str, &str, &mut Window, &mut App)>;
type OnMenu = Rc<dyn Fn(&str, Point<Pixels>, &mut Window, &mut App)>;

struct StripState {
    tearing: Entity<Tearing>,
    _escape: Subscription,
    scroll: ScrollHandle,
    focus: FocusHandle,
    /// The active tab the row was last scrolled to: a wheel moves the row until it changes.
    revealed: Option<SharedString>,
}

/// A tab's own focus stop and where it was last drawn, for its menu from the keyboard.
#[derive(Clone)]
struct Held {
    focus: FocusHandle,
    /// The close button's stop: a tab stop on the active tab only.
    close: FocusHandle,
    at: Rc<Cell<Point<Pixels>>>,
}

#[derive(Clone)]
struct Dragged {
    id: SharedString,
    title: SharedString,
}

struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        drag_ghost(self.0.clone())
    }
}

/// Which strip: the one of a window, or the small one above a pane.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StripSize {
    #[default]
    Window,
    /// No ground of its own, and no drag out of the window, tint or pinned tab.
    Compact,
}

/// The test ids of one tab's three parts.
#[derive(Clone, Copy, Debug)]
pub struct PartIds {
    pub tab: &'static str,
    pub activate: &'static str,
    pub close: &'static str,
}

impl Default for PartIds {
    fn default() -> Self {
        Self {
            tab: "tab",
            activate: "tab-activate",
            close: "tab-close",
        }
    }
}

#[derive(IntoElement)]
pub struct TabStrip {
    parts: PartIds,
    size: StripSize,
    testid: SharedString,
    tabs: Vec<TabItem>,
    on_activate: Option<OnId>,
    on_promote: Option<OnId>,
    on_close: Option<OnId>,
    on_move: Option<OnMove>,
    on_menu: Option<OnMenu>,
    on_escape: Option<OnKey>,
    tear: Option<(TearHint, OnTear)>,
    actions: Option<AnyElement>,
}

/// A strip of `tabs`. Its test id is the strip's. Inside: the lead slot `tab-strip-pinned`, the
/// scrolling row `tab-strip-row`, each tab `tab` with `data-tab-id`, then `tab-title`, `tab-badge`
/// and `tab-close`, as the web's. `part_ids` renames the tab, its activate stop and its close.
pub fn tab_strip(testid: impl Into<SharedString>, tabs: Vec<TabItem>) -> TabStrip {
    TabStrip {
        parts: PartIds::default(),
        size: StripSize::default(),
        testid: testid.into(),
        tabs,
        on_activate: None,
        on_promote: None,
        on_close: None,
        on_move: None,
        on_menu: None,
        on_escape: None,
        tear: None,
        actions: None,
    }
}

impl TabStrip {
    #[must_use]
    pub fn on_activate(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_activate = Some(Rc::new(f));
        self
    }

    /// A double click on a tab: the owner keeps a preview one open.
    #[must_use]
    pub fn on_promote(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_promote = Some(Rc::new(f));
        self
    }

    /// The close icon and a middle click; never for a pinned tab.
    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    /// A right click on a tab: its id and the pointer position in window coordinates.
    #[must_use]
    pub fn on_context_menu(
        mut self,
        f: impl Fn(&str, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(f));
        self
    }

    /// Escape with the strip focused; `true` when it did something.
    #[must_use]
    pub fn on_escape(mut self, f: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.on_escape = Some(Rc::new(f));
        self
    }

    /// Dragging a tab out of the window: `hint` names what releasing would do, `None` for a tab
    /// that stays; `drop` runs on the release. Escape while dragging cancels.
    #[must_use]
    pub fn on_tear_off(
        mut self,
        hint: impl Fn(&str, &App) -> Option<SharedString> + 'static,
        drop: impl Fn(&str, TornOff, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.tear = Some((Rc::new(hint), Rc::new(drop)));
        self
    }

    /// What stays after the scrolling row: the module's new-tab button.
    #[must_use]
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }

    /// A strip whose tabs carry their own test ids.
    #[must_use]
    pub fn part_ids(mut self, parts: PartIds) -> Self {
        self.parts = parts;
        self
    }

    #[must_use]
    pub fn size(mut self, size: StripSize) -> Self {
        self.size = size;
        self
    }

    /// A drag of tab `from` dropped on tab `to`.
    #[must_use]
    pub fn on_move(mut self, f: impl Fn(&str, &str, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TabStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(self.testid.clone());
        let (scroll, focus, tearing) = {
            let state = window.use_keyed_state(id.clone(), cx, |_, cx| {
                let tearing = cx.new(|_| Tearing::default());
                let held = tearing.clone();
                let escape = cx.intercept_keystrokes(move |event, window, cx| {
                    if event.keystroke.key == "escape" && cx.has_active_drag() {
                        held.update(cx, |t, cx| {
                            t.outside = None;
                            cx.notify();
                        });
                        cx.stop_active_drag(window);
                        cx.stop_propagation();
                    }
                });
                StripState {
                    tearing,
                    _escape: escape,
                    scroll: ScrollHandle::new(),
                    focus: cx.focus_handle().tab_stop(true),
                    revealed: None,
                }
            });
            let active = self.tabs.iter().find(|t| t.active && !t.pinned);
            state.update(cx, |s, _| {
                let at = active.map(|t| t.id.clone());
                if at != s.revealed {
                    if let Some(at) = self
                        .tabs
                        .iter()
                        .filter(|t| !t.pinned)
                        .position(|t| Some(&t.id) == at.as_ref())
                    {
                        s.scroll.scroll_to_item(at);
                    }
                    s.revealed = at;
                }
                (s.scroll.clone(), s.focus.clone(), s.tearing.clone())
            })
        };
        // A held tab of the selected set dims the whole set: the drop moves it as one.
        let held = cx
            .has_active_drag()
            .then(|| tearing.read(cx).dragged.clone())
            .flatten();
        let set_held = held.as_ref().is_some_and(|id| {
            self.tabs
                .iter()
                .any(|t| &t.id == id && t.selected.is_some())
        });
        // One handle a tab, so a key press knows which tab holds focus.
        let held_by: Vec<(SharedString, Held)> = self
            .tabs
            .iter()
            .map(|tab| {
                let key = ElementId::Name(format!("{}-focus-{}", self.testid, tab.id).into());
                let own = window
                    .use_keyed_state(key, cx, |_, cx| Held {
                        focus: cx.focus_handle().tab_stop(true),
                        close: cx.focus_handle(),
                        at: Rc::default(),
                    })
                    .read(cx)
                    .clone();
                (tab.id.clone(), own)
            })
            .collect();
        let mut make = |(tab, (_, own)): (&TabItem, &(SharedString, Held))| {
            let dragging = held.as_ref() == Some(&tab.id) || (set_held && tab.selected.is_some());
            self.tab(tab, &focus, own, &tearing, dragging, window)
        };
        let owned = || self.tabs.iter().zip(&held_by);
        let compact = self.size == StripSize::Compact;
        let apart = |t: &TabItem| t.pinned && !compact;
        let pinned: Vec<_> = owned().filter(|(t, _)| apart(t)).map(&mut make).collect();
        let loose: Vec<_> = owned().filter(|(t, _)| !apart(t)).map(make).collect();
        let row = div()
            .id(ElementId::Name(format!("{}-row", self.testid).into()))
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .px(px(lengths::S_2))
            .map(|el| {
                if compact {
                    el.py(px(lengths::S_1))
                } else {
                    el.h_full()
                }
            })
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .children(loose);
        let row = mark("tab-strip-row", row).scroll(&scroll);
        let keys = {
            let (tabs, activate) = (self.tabs.clone(), self.on_activate.clone());
            let menu = self.on_menu.clone();
            let escape = self.on_escape.clone();
            let (held_by, moved) = (held_by.clone(), self.on_move.clone());
            move |event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App| {
                let stroke = &event.keystroke;
                if is_menu_key(stroke) {
                    // The focused tab; the active one while the strip itself holds focus.
                    let own = held_by
                        .iter()
                        .find(|(_, held)| held.focus.is_focused(window))
                        .or_else(|| {
                            let active = tabs.iter().find(|t| t.active)?;
                            held_by.iter().find(|(id, _)| id == &active.id)
                        });
                    if let (Some((id, held)), Some(f)) = (own, &menu) {
                        f(id, held.at.get(), window, cx);
                        cx.stop_propagation();
                    }
                    return;
                }
                if stroke.key == "escape" {
                    if escape.as_ref().is_some_and(|f| f(window, cx)) {
                        cx.stop_propagation();
                    }
                    return;
                }
                let delta: isize = match event.keystroke.key.as_str() {
                    "left" => -1,
                    "right" => 1,
                    _ => return,
                };
                // Alt moves the focused tab one place, or the active one from the strip.
                if stroke.modifiers.alt {
                    let loose: Vec<&TabItem> = tabs.iter().filter(|t| !t.pinned).collect();
                    let focused = held_by
                        .iter()
                        .find(|(_, held)| held.focus.is_focused(window))
                        .map(|(id, _)| id);
                    let from = loose.iter().position(|t| match focused {
                        Some(id) => &t.id == id,
                        None => t.active,
                    });
                    if let (Some(from), Some(f)) = (from, &moved)
                        && let Some(to) = from.checked_add_signed(delta)
                        && let Some(to) = loose.get(to)
                    {
                        f(&loose[from].id, &to.id, window, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if let (Some(to), Some(f)) = (step_tab(&tabs, delta), &activate) {
                    f(&tabs[to].id, window, cx);
                }
                cx.stop_propagation();
            }
        };
        let mut root = div().relative();
        if let Some((hint, drop)) = self.tear.clone().filter(|_| !compact) {
            let held = tearing.clone();
            root = root.on_drag_move::<Dragged>(move |event, window, cx| {
                let at = event.event.position;
                let inside = Bounds::new(Point::default(), window.viewport_size()).contains(&at);
                let id = event.drag(cx).id.clone();
                let next = (!inside)
                    .then(|| hint(&id, cx).map(|words| (id, words)))
                    .flatten();
                held.update(cx, |t, cx| {
                    if t.outside != next {
                        t.outside = next;
                        cx.notify();
                    }
                });
            });
            let held = tearing.clone();
            root = root.on_mouse_up_out(MouseButton::Left, move |event, window, cx| {
                let (out, grab) = held.update(cx, |t, cx| {
                    cx.notify();
                    (t.outside.take(), t.grab)
                });
                if let Some((id, _)) = out {
                    let torn = TornOff {
                        at: event.position,
                        grab,
                    };
                    drop(&id, torn, window, cx);
                }
            });
        }
        if let Some((_, words)) = &tearing.read(cx).outside {
            let card = tooltip_card(words.clone()).testid("tab-tearoff-hint");
            root = root.child(pointed_tip(card, window.mouse_position()));
        }
        let wrapper = if self.tabs.is_empty() {
            "tab-strip-empty"
        } else {
            "tab-strip-wrapper"
        };
        let strip = mark(
            self.testid.clone(),
            root.track_focus(&focus)
                .on_key_down(keys)
                .flex()
                .items_center()
                .when(!compact, |el| {
                    el.h(px(lengths::TABBAR_H)).bg(colours::BG_CHROME.hsla())
                })
                .child(mark(
                    "tab-strip-pinned",
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(lengths::S_1))
                        .when(!pinned.is_empty(), |d| d.pl(px(lengths::S_2)))
                        .children(pinned),
                ))
                .child(row)
                .children(self.actions),
        )
        .focus(&focus)
        .widget(crate::mark::Widget {
            role: Some(Role::TabList),
            ..crate::mark::Widget::default()
        });
        mark(wrapper, div().w_full().child(strip))
    }
}

impl TabStrip {
    fn tab(
        &self,
        tab: &TabItem,
        focus: &FocusHandle,
        own: &Held,
        tearing: &Entity<Tearing>,
        dragging: bool,
        window: &Window,
    ) -> AnyElement {
        let (activate, close, moved, menu) = (
            self.on_activate.clone(),
            self.on_close.clone(),
            self.on_move.clone(),
            self.on_menu.clone(),
        );
        let promote = self.on_promote.clone();
        let id = tab.id.clone();
        let window_strip = self.size == StripSize::Window;
        let pinned = tab.pinned && window_strip;
        let tint = tab.tint.as_ref().filter(|_| window_strip);
        let closable = !pinned && close.is_some();
        let ink = if tab.active {
            colours::FG.hsla()
        } else {
            colours::FG_MUTED.hsla()
        };
        let mut body = chip(None, ink, None)
            .id(ElementId::Name(format!("tab-{}", tab.id).into()))
            .role(Role::Tab)
            .aria_selected(tab.active)
            .gap(px(lengths::S_2))
            .h(px(lengths::CONTROL_H_LG))
            .flex_none()
            .max_w(px(TAB_MAX_W))
            .px(px(if pinned { lengths::S_2 } else { lengths::S_3 }))
            .text_scale(TextSize::Md);
        let hover = match tint {
            _ if tab.active || tab.selected.is_some() => None,
            Some(tint) => Some(tint.hover.hsla()),
            None => Some(colours::BG_INPUT.hsla()),
        };
        body = body.face(Face::new(FaceKind::Tab).hover(hover));
        let at = own.at.clone();
        body = body.relative().child(
            canvas(move |tab, _, _| at.set(tab.bottom_left()), |_, (), _, _| {})
                .absolute()
                .size_full(),
        );
        if tab.active {
            body = body.bg(colours::BG_ELEVATED.hsla());
        }
        if let Some(tint) = tint {
            let fill = if tab.active { tint.hover } else { tint.rest };
            body = body.bg(fill.hsla());
        }
        if dragging {
            body = body.text_color(colours::FG_SUBTLE.hsla());
        }
        // A tinted chip is filled with its hue; the rail stands in only without a fill.
        if let Some(rail) = tab.rail.filter(|_| tint.is_none()) {
            body = body.relative().child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(lengths::S_1))
                    .bg(rail.hsla()),
            );
        }
        let glyph = match (&tab.file_icon, &tab.icon) {
            (Some(path), _) => Some(
                file_icon(path.clone())
                    .size(TAB_FILE_GLYPH)
                    .into_any_element(),
            ),
            (None, Some(name)) => Some(icon(name.clone()).size(TAB_GLYPH).into_any_element()),
            (None, None) => None,
        };
        // A pinned tab is its icon alone; the title is its name and tooltip.
        let activate_body = if pinned {
            body = body.delayed_tooltip(tooltip_of(tooltip_card(tab.title.clone())));
            div().children(glyph)
        } else {
            body = body.children(glyph);
            if let Some((glyph, tip)) = &tab.indicator {
                body = body.child(
                    div()
                        .id(ElementId::Name(format!("indicator-{id}").into()))
                        .delayed_tooltip(tooltip_of(tooltip_card(tip.clone())))
                        .text_color(colours::FG_MUTED.hsla())
                        .child(icon(glyph.clone()).sized(IconSize::Xs)),
                );
            }
            let title = div()
                .min_w_0()
                .truncated(Truncate::End)
                .child(mark("tab-title", text(tab.title.clone())));
            if tab.preview { title.italic() } else { title }
        };
        // The strip takes focus back on a click, so closing a tab does not lose it. Enter and Space
        // on a focused tab activate it and keep focus there.
        let strip_focus = focus.clone();
        let (by_key, key_id) = (activate.clone(), id.clone());
        let activate_body = div()
            .id(ElementId::Name(format!("title-{id}").into()))
            .track_focus(&own.focus)
            .min_w_0()
            .focus_ring()
            .child(activate_body);
        let activate_body = split_press(
            activate_body,
            &own.focus,
            Rc::new(move |window, cx| window.focus(&strip_focus, cx)),
            Rc::new(move |window, cx| {
                if let Some(f) = &by_key {
                    f(&key_id, window, cx);
                }
            }),
        );
        body = body.child(
            mark(self.parts.activate, activate_body)
                .focus(&own.focus)
                .role(Role::Button, tab.title.clone()),
        );
        if let Some(status) = &tab.selected {
            body = body
                .bg(colours::SELECT.hsla())
                .relative()
                .child(sr_only(status.clone()));
        }
        if let Some((glyph, tip)) = &tab.badge {
            let card = tooltip_card(tip.clone());
            body = body.child(
                div()
                    .id(ElementId::Name(format!("badge-{id}").into()))
                    .delayed_tooltip(tooltip_of(card))
                    .child(
                        mark("tab-badge", div().child(icon(glyph.clone())))
                            .data("tooltip", tip.clone()),
                    ),
            );
        }
        if closable {
            let (close, id) = (close.clone(), id.clone());
            let tip = tab.close_tip.clone();
            let stop = own.close.clone().tab_stop(tab.active);
            let shut: Press = Rc::new(move |window, cx| {
                cx.stop_propagation();
                if let Some(f) = &close {
                    f(&id, window, cx);
                }
            });
            let face = Face::new(FaceKind::Control);
            let button = press(
                ElementId::Name(format!("close-{}", tab.id).into()),
                &stop,
                face,
                Some(shut),
            )
            .when_some(tip, |el, card| el.delayed_tooltip(tooltip_of(card)))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(DENSE_BOX))
            .radius_sm()
            .framed()
            .border_color(gpui::transparent_black())
            .child(mark(
                self.parts.close,
                div()
                    .flex_none()
                    .size(px(DENSE_BOX))
                    .child(icon("close").size(DENSE_BOX).ink(colours::FG_MUTED.hsla())),
            ));
            // Only the active tab prints its close; another's shows under the pointer, or while
            // the keyboard is on the tab.
            let keyed = window.last_input_was_keyboard()
                && (own.focus.is_focused(window) || own.close.is_focused(window));
            body = if tab.active || keyed {
                body.child(button)
            } else {
                let group = SharedString::from(format!("chip-{}", tab.id));
                // Wrapped, so the clear probe covers the button's border too.
                let hidden = revealed(div().flex_none().child(button), group.clone());
                body.group(group).child(hidden)
            };
        }
        let drag = Dragged {
            id: id.clone(),
            title: tab.title.clone(),
        };
        let (click_id, drop_id, middle_id) = (id.clone(), id.clone(), id.clone());
        let menu_id = id.clone();
        let body = pointer_press(body, move |count, window, cx| {
            if let Some(f) = &activate {
                f(&click_id, window, cx);
            }
            if count == 2
                && let Some(f) = &promote
            {
                f(&click_id, window, cx);
            }
        });
        let body = body
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                if let Some(f) = &menu {
                    f(&menu_id, event.position, window, cx);
                    cx.stop_propagation();
                }
            })
            // Fires only when the press and the release both landed on this tab.
            .on_aux_click(move |event, window, cx| {
                if event.is_middle_click()
                    && closable
                    && let Some(f) = &close
                {
                    f(&middle_id, window, cx);
                }
            });
        let body = if pinned {
            body
        } else {
            let tearing = tearing.clone();
            body.on_drag(drag, move |drag, grab: Point<Pixels>, _, cx| {
                tearing.update(cx, |t, cx| {
                    t.grab = grab;
                    t.dragged = Some(drag.id.clone());
                    cx.notify();
                });
                cx.new(|_| Ghost(drag.title.clone()))
            })
            .on_drop(move |from: &Dragged, window, cx| {
                if let Some(f) = &moved {
                    f(&from.id, &drop_id, window, cx);
                }
            })
        };
        let mut marked = mark(self.parts.tab, body).data("tab-id", tab.id.clone());
        if let Some(tint) = tint {
            marked = marked
                .data("color", tint.colour.clone())
                .data("hue", tint.hue.clone());
        }
        let marked = match &tab.kind {
            Some(kind) => marked.data("tab-kind", kind.clone()),
            None => marked,
        };
        marked
            .active(tab.active)
            .flag("preview", tab.preview)
            .flag("pinned", pinned)
            .flag("selected", tab.selected.is_some())
            .dragging(dragging)
            .flag("dirty", tab.dirty)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_stops_at_both_ends() {
        let tabs = vec![
            TabItem::new("a", "a"),
            TabItem::new("b", "b").active(true),
            TabItem::new("c", "c"),
        ];
        assert_eq!(step_tab(&tabs, 1), Some(2));
        assert_eq!(step_tab(&tabs, -1), Some(0));
        assert_eq!(step_tab(&tabs, 2), None);
        assert_eq!(step_tab(&tabs, -2), None);
        assert_eq!(step_tab(&tabs[..1], 1), None);
    }
}
