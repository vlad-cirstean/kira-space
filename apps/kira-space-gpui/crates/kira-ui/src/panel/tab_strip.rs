//! The tab strip: pinned tabs in a fixed lead slot, the rest in a row that scrolls sideways, a
//! preview tab in italics, a dirty dot where the close icon sits, a rail colour on the tab's
//! edge and a badge beside the title.
//!
//! gpui-component's `TabBar` draws tabs without marks, with neither preview style, dirty state,
//! rail colour, badge nor a pinned slot, so the strip is written here; drag and drop and the
//! scroll handle are gpui's.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, Render, RenderOnce, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::icon::icon;
use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{Colour, colours, lengths};

#[derive(Clone, Debug)]
pub struct TabItem {
    pub id: SharedString,
    pub title: SharedString,
    pub icon: Option<SharedString>,
    pub active: bool,
    /// Replaced by the next tab opened beside it; its title is italic.
    pub preview: bool,
    /// Holds unsaved work: a dot replaces the close icon.
    pub dirty: bool,
    /// Sits in the lead slot, refuses close and move.
    pub pinned: bool,
    /// The colour of the tab's rail edge.
    pub rail: Option<Colour>,
    /// A small marker beside the title: icon name and tooltip text.
    pub badge: Option<(SharedString, SharedString)>,
}

impl TabItem {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            active: false,
            preview: false,
            dirty: false,
            pinned: false,
            rail: None,
            badge: None,
        }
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
    pub fn badge(
        mut self,
        icon: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
    ) -> Self {
        self.badge = Some((icon.into(), tooltip.into()));
        self
    }
}

/// The offset of a row scrolled by a wheel: a vertical wheel moves it sideways, kept in
/// `-max..=0`. `offset` is gpui's scroll offset (zero or negative).
pub fn wheel_offset(offset: f32, delta: (f32, f32), max: f32) -> f32 {
    let step = if delta.0 == 0.0 { delta.1 } else { delta.0 };
    (offset + step).clamp(-max.max(0.0), 0.0)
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
    scroll: ScrollHandle,
    focus: FocusHandle,
    /// The active tab the row was last scrolled to: a wheel moves the row until it changes.
    revealed: Option<SharedString>,
}

#[derive(Clone)]
struct Dragged {
    id: SharedString,
    title: SharedString,
}

struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(lengths::S_4))
            .h(px(lengths::H_MD))
            .bg(colours::BG_ELEVATED.hsla())
            .text_color(colours::FG.hsla())
            .text_scale(TextSize::Md)
            .child(self.0.clone())
    }
}

#[derive(IntoElement)]
pub struct TabStrip {
    testid: SharedString,
    tabs: Vec<TabItem>,
    on_activate: Option<OnId>,
    on_close: Option<OnId>,
    on_move: Option<OnMove>,
    on_menu: Option<OnMenu>,
}

/// A strip of `tabs`. Its test id is the strip's. Inside: the lead slot `tab-strip-pinned`, the
/// scrolling row `tab-strip-row`, each tab `tab` with `data-tab-id`, then `tab-title`, `tab-badge`
/// and `tab-close`, as the web's.
pub fn tab_strip(testid: impl Into<SharedString>, tabs: Vec<TabItem>) -> TabStrip {
    TabStrip {
        testid: testid.into(),
        tabs,
        on_activate: None,
        on_close: None,
        on_move: None,
        on_menu: None,
    }
}

impl TabStrip {
    #[must_use]
    pub fn on_activate(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_activate = Some(Rc::new(f));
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
        let (scroll, focus) = {
            let state = window.use_keyed_state(id.clone(), cx, |_, cx| StripState {
                scroll: ScrollHandle::new(),
                focus: cx.focus_handle().tab_stop(true),
                revealed: None,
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
                (s.scroll.clone(), s.focus.clone())
            })
        };
        let make = |tab: &TabItem| self.tab(tab);
        let pinned: Vec<_> = self.tabs.iter().filter(|t| t.pinned).map(make).collect();
        let loose: Vec<_> = self.tabs.iter().filter(|t| !t.pinned).map(make).collect();
        let row = {
            let handle = scroll.clone();
            div()
                .id(ElementId::Name(format!("{}-row", self.testid).into()))
                .flex()
                .flex_1()
                .min_w_0()
                .overflow_x_scroll()
                .track_scroll(&scroll)
                .on_scroll(move |event, window, cx| {
                    let delta = event.delta.pixel_delta(window.line_height());
                    let max = handle.max_offset().x;
                    let at = handle.offset();
                    let x = wheel_offset(at.x.into(), (delta.x.into(), delta.y.into()), max.into());
                    handle.set_offset(Point::<Pixels> { x: px(x), y: at.y });
                    cx.stop_propagation();
                })
                .children(loose)
        };
        let row = mark("tab-strip-row", row).scroll(&scroll);
        let keys = {
            let (tabs, activate) = (self.tabs.clone(), self.on_activate.clone());
            move |event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App| {
                let delta = match event.keystroke.key.as_str() {
                    "left" => -1,
                    "right" => 1,
                    _ => return,
                };
                if let (Some(to), Some(f)) = (step_tab(&tabs, delta), &activate) {
                    f(&tabs[to].id, window, cx);
                }
                cx.stop_propagation();
            }
        };
        mark(
            self.testid.clone(),
            div()
                .track_focus(&focus)
                .on_key_down(keys)
                .flex()
                .items_center()
                .h(px(lengths::TABBAR_H))
                .bg(colours::BG_CHROME.hsla())
                .child(mark(
                    "tab-strip-pinned",
                    div().flex().flex_none().children(pinned),
                ))
                .child(row),
        )
        .focus(&focus)
        .widget(crate::mark::Widget {
            role: Some(Role::TabList),
            ..crate::mark::Widget::default()
        })
    }
}

impl TabStrip {
    fn tab(&self, tab: &TabItem) -> AnyElement {
        let (activate, close, moved, menu) = (
            self.on_activate.clone(),
            self.on_close.clone(),
            self.on_move.clone(),
            self.on_menu.clone(),
        );
        let id = tab.id.clone();
        let closable = !tab.pinned && close.is_some();
        let mut body = div()
            .id(ElementId::Name(format!("tab-{}", tab.id).into()))
            .role(Role::Tab)
            .aria_selected(tab.active)
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .h_full()
            .px(px(lengths::S_4))
            .text_scale(TextSize::Md)
            .text_color(if tab.active {
                colours::FG.hsla()
            } else {
                colours::FG_MUTED.hsla()
            })
            .border_b_2()
            .border_color(if tab.active {
                colours::ACCENT.hsla()
            } else {
                gpui::transparent_black()
            });
        if tab.active {
            body = body.bg(colours::BG.hsla());
        }
        if let Some(rail) = tab.rail {
            body = body.border_l_2().border_color(rail.hsla());
        }
        if let Some(name) = &tab.icon {
            body = body.child(icon(name.clone()));
        }
        let title = div()
            .truncated(Truncate::End)
            .child(mark("tab-title", text(tab.title.clone())));
        body = body.child(if tab.preview { title.italic() } else { title });
        if let Some((glyph, tip)) = &tab.badge {
            body = body.child(
                mark("tab-badge", div().child(icon(glyph.clone()))).data("tooltip", tip.clone()),
            );
        }
        if tab.dirty {
            body = body.child(
                mark(
                    "tab-dirty",
                    div()
                        .size(px(lengths::S_4))
                        .rounded_full()
                        .bg(colours::FG_MUTED.hsla()),
                )
                .flag("dirty", true),
            );
        } else if closable {
            let (close, id) = (close.clone(), id.clone());
            body = body.child(
                div()
                    .id(ElementId::Name(format!("close-{id}").into()))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(f) = &close {
                            f(&id, window, cx);
                        }
                    })
                    .child(mark("tab-close", icon("close"))),
            );
        }
        let drag = Dragged {
            id: id.clone(),
            title: tab.title.clone(),
        };
        let (click_id, drop_id, middle_id) = (id.clone(), id.clone(), id.clone());
        let menu_id = id.clone();
        let body = body
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                if let Some(f) = &menu {
                    f(&menu_id, event.position, window, cx);
                    cx.stop_propagation();
                }
            })
            .on_click(move |_, window, cx| {
                if let Some(f) = &activate {
                    f(&click_id, window, cx);
                }
            })
            .on_mouse_up(MouseButton::Middle, move |_, window, cx| {
                if closable && let Some(f) = &close {
                    f(&middle_id, window, cx);
                }
            });
        let body = if tab.pinned {
            body
        } else {
            body.on_drag(drag, |drag, _: Point<Pixels>, _, cx| {
                cx.new(|_| Ghost(drag.title.clone()))
            })
            .on_drop(move |from: &Dragged, window, cx| {
                if let Some(f) = &moved {
                    f(&from.id, &drop_id, window, cx);
                }
            })
        };
        mark("tab", body)
            .data("tab-id", tab.id.clone())
            .active(tab.active)
            .flag("preview", tab.preview)
            .flag("pinned", tab.pinned)
            .flag("dirty", tab.dirty)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertical_wheel_scrolls_sideways_within_the_content() {
        assert_eq!(wheel_offset(0.0, (0.0, -30.0), 100.0), -30.0);
        assert_eq!(wheel_offset(-90.0, (0.0, -30.0), 100.0), -100.0);
        assert_eq!(wheel_offset(-10.0, (0.0, 30.0), 100.0), 0.0);
        assert_eq!(wheel_offset(-10.0, (-5.0, 99.0), 100.0), -15.0);
        assert_eq!(wheel_offset(0.0, (0.0, -30.0), 0.0), 0.0);
    }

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
