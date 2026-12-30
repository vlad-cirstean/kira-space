//! The popup around a picker body: a `point_popover` under a button trigger, opened and closed by
//! the trigger, by an outside press, by Escape on an empty search and, over an option list, by a
//! pick.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, SharedString, Styled as _, Window, div, px,
};
use gpui_component::Disableable as _;
use gpui_component::button::{Button, ButtonVariants as _};

use super::combobox::Combobox;
use crate::controls::{ButtonSize, measured, tool_button};
use crate::forms::InputSize;
use crate::icon::icon;
use crate::mark::{Widget, mark, text};
use crate::overlay::point_popover;
use crate::scale::{Extent, Height, POPOVER_EDGE, POPOVER_PAD, Space};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

type OnOpen = Rc<dyn Fn(bool, &mut Window, &mut App)>;

type OptionsBody = Rc<dyn Fn(&mut Window, &mut App) -> Combobox>;
type PanelBody = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
enum Body {
    /// An option list: a pick closes the popup.
    Options(OptionsBody),
    /// Anything else: the host owns `open`.
    Panel(PanelBody),
}

/// A button that opens `body` under it.
#[derive(IntoElement)]
pub struct PickerPopover {
    testid: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
    body: Body,
    body_height: Option<Extent>,
    width: f32,
    flush: bool,
    disabled: bool,
    max_height: Option<Height>,
    size: InputSize,
    icon: Option<&'static str>,
    icon_only: bool,
    align_end: bool,
    spread: bool,
    open: Option<bool>,
    on_open_change: Option<OnOpen>,
}

pub fn picker_popover(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    body: impl Fn(&mut Window, &mut App) -> Combobox + 'static,
) -> PickerPopover {
    PickerPopover::new(testid.into(), label.into(), Body::Options(Rc::new(body)))
}

/// The same popup over a body that is no option list, such as tabs. The popup does not know which
/// action ends it: the host holds `open` and closes on each jump.
pub fn panel_popover(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> PickerPopover {
    PickerPopover::new(testid.into(), label.into(), Body::Panel(Rc::new(body)))
}

impl PickerPopover {
    fn new(testid: SharedString, label: SharedString, body: Body) -> Self {
        Self {
            testid,
            label,
            detail: None,
            body,
            body_height: None,
            width: 320.0,
            flush: false,
            disabled: false,
            max_height: None,
            size: InputSize::Kira,
            icon: None,
            icon_only: false,
            align_end: false,
            spread: false,
            open: None,
            on_open_change: None,
        }
    }

    /// The list's height, where it differs from the popup's.
    #[must_use]
    pub fn body_height(mut self, height: Extent) -> Self {
        self.body_height = Some(height);
        self
    }

    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// The body reaches the popup's edges, as the web's `flush` content: it pads its own parts.
    #[must_use]
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    /// The popup is as tall as its body, up to `height` or the room under the trigger, whichever
    /// is less. The body must size itself, as a `combobox` with `max_height` does.
    #[must_use]
    pub fn max_height(mut self, height: Height) -> Self {
        self.max_height = Some(height);
        self
    }

    /// The trigger's height, as a field's: `KiraLg` in a form or dialog. Toolbars keep the
    /// default `Kira`.
    #[must_use]
    pub fn size(mut self, size: InputSize) -> Self {
        self.size = size;
        self
    }

    /// A codicon before the trigger's label.
    #[must_use]
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The trigger is its [`Self::icon`] alone, one dense box with no border or chevron; the label
    /// is its name and tooltip. For a row of icon actions.
    #[must_use]
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// Muted text after the trigger's label.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A trigger as wide as its column: the label at the start, the chevron at the end.
    #[must_use]
    pub fn spread(mut self) -> Self {
        self.spread = true;
        self
    }

    /// Lines the popup up with the trigger's right edge.
    #[must_use]
    pub fn align_end(mut self) -> Self {
        self.align_end = true;
        self
    }

    /// The host owns whether the popup is open, and follows `on_open_change`.
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    #[must_use]
    pub fn on_open_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PickerPopover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let own = window.use_keyed_state(
            ElementId::Name(format!("{}-open", self.testid).into()),
            cx,
            |_, _| false,
        );
        let open = !self.disabled && self.open.unwrap_or(*own.read(cx));
        let set: OnOpen = {
            let (own, notify) = (own, self.on_open_change);
            Rc::new(move |open, window, cx| {
                own.update(cx, |own, cx| {
                    *own = open;
                    cx.notify();
                });
                if let Some(f) = &notify {
                    f(open, window, cx);
                }
            })
        };
        let body = self.body;
        let align_end = self.align_end;
        let width = self.width;
        let pad = if self.flush { 0.0 } else { POPOVER_PAD };
        let max_height = self.max_height;
        let body_height = self.body_height;
        // The trigger's box as last drawn: the popup hangs from it, and the room under it bounds
        // a `max_height` popup.
        let anchored = window.use_keyed_state(
            ElementId::Name(format!("{}-anchor", self.testid).into()),
            cx,
            |_, _| Rc::new(Cell::new(Bounds::<Pixels>::default())),
        );
        let anchored = anchored.read(cx).clone();
        let toggled = set.clone();
        let close = set.clone();
        let trigger = if self.icon_only {
            let glyph = self.icon.unwrap_or("chevron-down");
            tool_button(format!("{}-button", self.testid), glyph, self.label)
                .size(ButtonSize::IconDense)
                .disabled(self.disabled)
                .expanded(open)
                .on_press(move |window, cx| toggled(!open, window, cx))
                .into_any_element()
        } else {
            let button = Button::new(SharedString::from(format!("{}-button", self.testid)))
                .ghost()
                .on_click(move |_, window, cx| toggled(!open, window, cx))
                .disabled(self.disabled)
                .map(|button| match self.size {
                    InputSize::KiraLg => button.control_height_lg(),
                    _ => button.control_height(),
                })
                .framed()
                .px(Space::S4.px())
                .border_color(colours::BORDER.hsla())
                .bg(colours::BG_INPUT.hsla())
                .when(self.spread, |el| el.w_full());
            // One row from the start: a stretched trigger keeps its words at the left, as the
            // web's does.
            let face = div()
                .flex()
                .items_center()
                .w_full()
                .min_w_0()
                .gap(Space::S3.px())
                .children(self.icon.map(|name| icon(name).size(13.0)))
                .child(
                    div()
                        .when(self.spread, |el| el.flex_1().min_w_0())
                        .text_scale(TextSize::Md)
                        .child(text(self.label)),
                )
                .children(self.detail.map(|detail| {
                    div()
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(detail))
                }))
                .child(
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(icon("chevron-down").size(12.0)),
                );
            button.child(face).into_any_element()
        };
        // A popup the host opened before the trigger was ever drawn waits one frame for its box.
        let drawn = anchored.get();
        if open && drawn.size.width == px(0.0) {
            window.request_animation_frame();
        }
        let popover = (open && drawn.size.width > px(0.0)).then(|| {
            // Never past the window: the popup keeps `POPOVER_EDGE` off each side.
            let viewport = window.viewport_size();
            let gap = window.rem_size() * 0.5;
            let room = viewport.width - px((POPOVER_EDGE + pad) * 2.0);
            let width = px(width).min(room);
            let popup = div()
                .w(width)
                .map(|popup| match max_height {
                    Some(height) => {
                        let above = drawn.bottom() + gap;
                        let below = viewport.height - above - px(POPOVER_EDGE + pad * 2.0);
                        popup.flex().flex_col().max_h(height.px().min(below))
                    }
                    None => popup.h(px(lengths::ROW_HEIGHT * 10.0)),
                })
                .child(match &body {
                    Body::Options(body) => {
                        let mut picker = body(window, cx);
                        let close = close.clone();
                        picker.closes = Some(Rc::new(move |window, cx| {
                            close(false, window, cx);
                        }));
                        match body_height {
                            Some(height) => div().h(height.px()).child(picker).into_any_element(),
                            None => picker.into_any_element(),
                        }
                    }
                    Body::Panel(body) => body(window, cx),
                });
            let content = SharedString::from(format!("{}-content", self.testid));
            let at = if align_end {
                drawn.bottom_right()
            } else {
                drawn.bottom_left()
            };
            let shut = close.clone();
            let mut popover = point_popover(format!("{}-popover", self.testid), at)
                .flush(true)
                .align_end(align_end)
                .width(f32::from(width) + (pad + lengths::BORDER_WIDTH) * 2.0)
                .toggle(anchored.clone())
                .on_close(move |window, cx| shut(false, window, cx))
                .child(div().tab_group().p(px(pad)).child(mark(content, popup)));
            popover.gap = gap;
            popover.margin = px(POPOVER_EDGE);
            popover
        });
        let trigger = measured(anchored, trigger).children(popover);
        mark(self.testid.clone(), trigger)
            .data("haspopup", "listbox")
            .widget(Widget {
                disabled: self.disabled,
                ..Widget::default()
            })
    }
}

#[cfg(all(test, feature = "record"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{Context, Render, TestAppContext, VisualTestContext};

    use super::*;
    use crate::mark::record;
    use crate::picker::{ComboboxLabels, PickerOption, combobox};
    use crate::testing::{click, drawn};

    struct Host(Rc<RefCell<Vec<String>>>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let picked = self.0.clone();
            record::frame(picker_popover("p", "Pick", move |_, _| {
                let picked = picked.clone();
                let options = vec![
                    PickerOption::new("main", "main"),
                    PickerOption::new("dev", "dev").disabled(true),
                ];
                let labels = ComboboxLabels {
                    current: "current".into(),
                    more: "More".into(),
                };
                combobox("p", options, labels)
                    .on_select(move |value, _, _| picked.borrow_mut().push(value.to_owned()))
            }))
        }
    }

    #[gpui::test]
    fn a_pick_closes_the_popup(cx: &mut TestAppContext) {
        cx.update(|app| {
            gpui_component::init(app);
            app.set_reduce_motion(true);
        });
        record::reset();
        let picked: Rc<RefCell<Vec<String>>> = Rc::default();
        let held = picked.clone();
        let window = cx.add_window(|_, _| Host(held));
        let mut cx = VisualTestContext::from_window(window.into(), cx);

        click(&mut cx, "p");
        click(&mut cx, "p-option-dev");
        assert!(
            drawn(&mut cx, "p-content").is_some(),
            "a disabled row keeps it open"
        );
        click(&mut cx, "p-option-main");
        assert!(
            drawn(&mut cx, "p-content").is_none(),
            "a clicked pick closes it"
        );

        click(&mut cx, "p");
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert!(
            drawn(&mut cx, "p-content").is_none(),
            "an Enter pick closes it"
        );
        assert_eq!(*picked.borrow(), ["main", "main"]);
    }
}
