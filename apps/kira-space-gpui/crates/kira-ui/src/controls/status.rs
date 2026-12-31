//! Status dot, progress bar and skeleton block.
//!
//! gpui-component's `Progress` and `Skeleton` take the theme's colours and have no `data-*`
//! values or the 4 px track of the web; they are drawn here from tokens.

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, PathBuilder, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point, px, relative,
};

use super::press::{Face, FaceKind, Press, focus_for, radio_press};
use super::tone::{Tone, tint};
use crate::mark::{Mark, Widget, mark};
use crate::overlay::{DelayedTooltip as _, tooltip};
use crate::scale::{HAIRLINE, SPARK_AREA_ALPHA, SWATCH, SWATCH_RING_INSET};
use crate::style::{KiraStyle as _, faded};
use crate::tokens::{Colour, colours, lengths};

const PULSE: Duration = Duration::from_millis(2000);
use crate::scale::STATUS_SLASH as SLASH;

/// The web's `animate-pulse`: full at both ends, half in the middle. Reduced motion rests at an
/// end, so a pulsing mark stays solid.
fn pulse_alpha(delta: f32) -> f32 {
    0.75 + 0.25 * (delta * std::f32::consts::TAU).cos()
}

/// How a status dot is drawn, so states differ in more than their colour.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DotShape {
    #[default]
    Filled,
    /// An outline: waiting or idle.
    Ring,
    /// A small square: stopped.
    Square,
}

impl DotShape {
    pub fn name(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Ring => "ring",
            Self::Square => "square",
        }
    }
}

/// One 8 px status dot. `pulse` marks a transitional state; `label` names it for a spec.
pub fn status_dot(tone: Tone, pulse: bool, label: Option<SharedString>) -> Mark<AnyElement> {
    shaped_dot(tone, DotShape::Filled, pulse, label)
}

/// [`status_dot`] in another shape.
pub fn shaped_dot(
    tone: Tone,
    shape: DotShape,
    pulse: bool,
    label: Option<SharedString>,
) -> Mark<AnyElement> {
    let colour = tone.colour().hsla();
    let dot = div().flex_none().size(px(lengths::S_4));
    let dot = match shape {
        DotShape::Filled => dot.rounded_full().bg(colour),
        DotShape::Ring => dot.rounded_full().framed().border_color(colour),
        DotShape::Square => dot.size(px(lengths::S_3)).radius_sm().bg(colour),
    };
    let drawn = if pulse {
        dot.with_animation(
            "status-pulse",
            Animation::new(PULSE).repeat().with_easing(pulse_alpha),
            |dot, alpha| dot.opacity(alpha),
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    };
    mark("status-dot", drawn)
        .data("slot", "status-dot")
        .data("shape", shape.name())
        .tone(tone.name())
        .flag("pulse", pulse)
        .widget(Widget {
            role: label.is_some().then_some(Role::Image),
            label,
            ..Widget::default()
        })
}

/// A bar of `value` percent (0 to 100). The value is the mark's native `value`.
pub fn progress(value: f32) -> impl IntoElement {
    progress_toned(value, None)
}

/// `progress` whose filled part takes the tone's colour.
pub fn progress_toned(value: f32, tone: Option<Tone>) -> impl IntoElement {
    let value = value.clamp(0.0, 100.0);
    let fill = tone.map_or(colours::PROGRESS_FILL, Tone::colour);
    mark(
        "progress",
        div()
            .flex()
            .w_full()
            .h(px(lengths::S_2))
            .rounded_full()
            .overflow_hidden()
            .bg(tint(colours::CONTROL_EDGE, 0.5))
            .child(
                mark(
                    "progress-indicator",
                    div().h_full().w(relative(value / 100.0)).bg(fill.hsla()),
                )
                .data("slot", "progress-indicator"),
            ),
    )
    .widget(Widget {
        role: Some(Role::ProgressIndicator),
        value: Some(format!("{value}").into()),
        ..Widget::default()
    })
}

/// A thin rounded bar filled by `parts`, each a share of the whole and its colour: usage against a
/// limit, or a split. It carries no role, as the web's hides it from assistive readers.
pub fn meter(height: gpui::Pixels, parts: impl IntoIterator<Item = (f32, Colour)>) -> Div {
    // The track does not clip its fill to its round ends, so the outer parts round their own.
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|(share, _)| *share > 0.0)
        .collect();
    let last = parts.len().saturating_sub(1);
    div()
        .flex()
        .w_full()
        .h(height)
        .rounded_full()
        .overflow_hidden()
        .bg(colours::BG_INPUT.hsla())
        .children(
            parts
                .into_iter()
                .enumerate()
                .map(move |(at, (share, fill))| {
                    div()
                        .h_full()
                        .w(relative(share))
                        .when(at == 0, |el| el.rounded_l_full())
                        .when(at == last, |el| el.rounded_r_full())
                        .bg(fill.hsla())
                }),
        )
}

/// A pulsing placeholder block of the field colour.
pub fn skeleton(width: gpui::Pixels, height: gpui::Pixels) -> impl IntoElement {
    mark(
        "skeleton",
        div()
            .id("skeleton")
            .w(width)
            .h(height)
            .radius_sm()
            .bg(colours::BG_INPUT.hsla())
            .with_animation(
                "skeleton-pulse",
                Animation::new(PULSE).repeat().with_easing(pulse_alpha),
                |block, alpha| block.opacity(alpha),
            ),
    )
}

/// A round mark around a glyph or a letter, outlined in `colour`, which also inks what it holds.
pub fn ring_mark(size: gpui::Pixels, colour: Colour, thick: bool) -> Div {
    let ring = round_mark(size);
    let ring = if thick {
        ring.framed_thick()
    } else {
        ring.framed()
    };
    ring.border_color(colour.hsla()).text_color(colour.hsla())
}

/// [`ring_mark`] filled solid, for a state that asks for attention.
pub fn filled_mark(size: gpui::Pixels, fill: Colour) -> Div {
    round_mark(size)
        .bg(fill.hsla())
        .text_color(colours::BG_CHROME.hsla())
}

fn round_mark(size: gpui::Pixels) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded_full()
}

/// The dot of a record colour: its band, or the slash that stands for no colour.
pub fn colour_dot(size: f32, fill: Option<Colour>) -> Div {
    let dot = div().flex_none().size(px(size)).rounded_full();
    match fill {
        Some(colour) => dot.bg(colour.hsla()),
        None => dot
            .border(px(SLASH))
            .border_color(colours::FG_MUTED.hsla())
            .child(
                canvas(
                    |_, _, _| (),
                    |at, (), window, _| {
                        let mut path = PathBuilder::stroke(px(SLASH));
                        path.move_to(at.bottom_left());
                        path.line_to(at.top_right());
                        if let Ok(path) = path.build() {
                            window.paint_path(path, colours::FG_MUTED.hsla());
                        }
                    },
                )
                .size_full(),
            ),
    }
}

#[derive(IntoElement)]
pub struct Swatch {
    id: SharedString,
    fill: Option<Colour>,
    checked: bool,
    label: SharedString,
    press: Press,
    testid: Option<SharedString>,
}

/// One radio of a row of record colours: the dot, ringed while chosen, named by its tooltip.
/// `id` is unique in the window: it also keys the focus handle.
pub fn swatch(
    id: impl Into<SharedString>,
    fill: Option<Colour>,
    checked: bool,
    label: impl Into<SharedString>,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> Swatch {
    Swatch {
        id: id.into(),
        fill,
        checked,
        label: label.into(),
        press: Rc::new(press),
        testid: None,
    }
}

impl Swatch {
    /// The dot's mark, for a spec.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }
}

impl RenderOnce for Swatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_for(&self.id, window, cx);
        let ring = self.checked.then(|| {
            div()
                .absolute()
                .inset(px(SWATCH_RING_INSET))
                .rounded_full()
                .framed_thick()
                .border_color(colours::FG.hsla())
        });
        let dot = colour_dot(SWATCH, self.fill)
            .relative()
            .when(self.fill.is_some(), |el| {
                el.framed().border_color(colours::BORDER.hsla())
            })
            .children(ring);
        // The dot is its own fill: no hover.
        let face = Face::new(FaceKind::Control).hover(None);
        let radio = radio_press(self.id, &focus, self.checked, face, Some(self.press))
            .rounded_full()
            .aria_label(self.label.clone())
            .delayed_tooltip(tooltip(self.label, None))
            .child(dot);
        match self.testid {
            Some(testid) => mark(testid, radio).focus(&focus).into_any_element(),
            None => radio.into_any_element(),
        }
    }
}

/// The last samples as a filled line against `top`, or against the highest of them without one.
pub fn sparkline(values: Vec<f64>, top: Option<f64>, colour: Hsla, height: Pixels) -> AnyElement {
    let top = top
        .filter(|t| *t > 0.0)
        .unwrap_or_else(|| values.iter().copied().fold(1.0_f64, f64::max));
    let area = div()
        .absolute()
        .size_full()
        .child(trace(values.clone(), top, colour, Trace::Area));
    div()
        .relative()
        .w_full()
        .h(height)
        .radius_sm()
        .bg(colours::BG_INPUT.hsla())
        .child(faded(area, SPARK_AREA_ALPHA))
        .child(trace(values, top, colour, Trace::Line))
        .into_any_element()
}

#[derive(Clone, Copy)]
enum Trace {
    Area,
    Line,
}

fn trace(values: Vec<f64>, top: f64, colour: Hsla, kind: Trace) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if values.len() < 2 {
                return;
            }
            let step = bounds.size.width / (values.len() - 1) as f32;
            let at = |i: usize| {
                let level = (values[i] / top).clamp(0.0, 1.0) as f32;
                point(
                    bounds.origin.x + step * i as f32,
                    bounds.origin.y + bounds.size.height * (1.0 - level),
                )
            };
            let mut path = match kind {
                Trace::Area => {
                    let mut area = PathBuilder::fill();
                    area.move_to(point(bounds.origin.x, bounds.bottom()));
                    area.line_to(at(0));
                    area
                }
                Trace::Line => {
                    let mut line = PathBuilder::stroke(px(HAIRLINE));
                    line.move_to(at(0));
                    line
                }
            };
            for i in 1..values.len() {
                path.line_to(at(i));
            }
            if matches!(kind, Trace::Area) {
                path.line_to(point(bounds.right(), bounds.bottom()));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, Render, TestAppContext, Window};

    use super::{Tone, status_dot};

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            status_dot(Tone::Warn, true, None)
        }
    }

    /// Frames a window with one pulsing dot asks for after its first draw.
    fn frames(cx: &mut TestAppContext, reduce_motion: bool) -> usize {
        cx.update(|app| {
            app.set_reduce_motion(reduce_motion);
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.run_until_parked();
        cx.update(|window, app| window.simulate_next_frame(app))
    }

    #[gpui::test]
    fn a_pulsing_dot_animates(cx: &mut TestAppContext) {
        assert!(frames(cx, false) > 0);
    }

    #[gpui::test]
    fn reduced_motion_stops_the_pulse(cx: &mut TestAppContext) {
        assert_eq!(frames(cx, true), 0);
    }
}
