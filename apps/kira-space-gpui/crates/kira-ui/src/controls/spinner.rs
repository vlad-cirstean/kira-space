//! The loading motion, and the delay that keeps a fast load from flashing one.

use std::time::Duration;

use gpui::{
    App, Context, Div, ElementId, IntoElement, ParentElement as _, Role, SharedString, Styled as _,
    Window,
};

use crate::icon::icon;
use crate::layout::row;
use crate::mark::{Widget, mark, text};
use crate::scale::{SPINNER, Space};
use crate::style::KiraStyle as _;
use crate::timer::Debounce;
use crate::tokens::colours;

/// How long a loading placeholder waits before it shows (`SPINNER_DELAY` of the web theme).
pub const SPINNER_DELAY: Duration = Duration::from_millis(300);

/// The glyph a spinner turns.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SpinnerIcon {
    #[default]
    Loading,
    Sync,
    Refresh,
}

impl SpinnerIcon {
    fn name(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Sync => "sync",
            Self::Refresh => "refresh",
        }
    }
}

/// A turning icon. `label` names it (`status`); `None` leaves it decorative.
/// `size` is 12, 13 or 24.
pub fn spinner(size: f32, glyph: SpinnerIcon, label: Option<SharedString>) -> impl IntoElement {
    mark("spinner", icon(glyph.name()).size(size).spinning(true)).widget(Widget {
        role: label.is_some().then_some(Role::Status),
        label,
        ..Widget::default()
    })
}

/// A turning icon no spec addresses: a placeholder's own spinner carries no test id.
pub(crate) fn spinner_unmarked(size: f32, glyph: SpinnerIcon) -> impl IntoElement {
    icon(glyph.name()).size(size).spinning(true)
}

/// A muted line of something still starting: a spinner and its name.
pub fn spinner_line(words: impl Into<SharedString>) -> Div {
    row(Space::S4)
        .medium()
        .text_color(colours::FG_MUTED.hsla())
        .child(spinner(SPINNER, SpinnerIcon::Loading, None))
        .child(text(words.into()))
}

/// Whether a placeholder is due: true once `active` held for `SPINNER_DELAY`.
struct Due {
    shown: bool,
    armed: bool,
    delay: Debounce<Self>,
}

impl Due {
    fn new() -> Self {
        Self {
            shown: false,
            armed: false,
            delay: Debounce::new(SPINNER_DELAY),
        }
    }

    fn track(&mut self, active: bool, cx: &mut Context<Self>) {
        if !active {
            self.shown = false;
            self.armed = false;
            self.delay.cancel();
        } else if !self.shown && !self.armed {
            self.armed = true;
            self.delay.call(cx, |due, cx| {
                due.shown = true;
                due.armed = false;
                cx.notify();
            });
        }
    }
}

/// True once `active` has held for `SPINNER_DELAY`; `id` keeps the timer across frames.
pub fn delayed(id: impl Into<ElementId>, active: bool, window: &mut Window, cx: &mut App) -> bool {
    let due = window.use_keyed_state(id, cx, |_, _| Due::new());
    due.update(cx, |due, cx| due.track(active, cx));
    due.read(cx).shown
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, div};

    use super::{SPINNER, SPINNER_DELAY, SpinnerIcon, delayed, spinner};

    struct Turns;

    impl Render for Turns {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            spinner(SPINNER, SpinnerIcon::Loading, None)
        }
    }

    #[gpui::test]
    fn a_spinner_turns_under_reduced_motion(cx: &mut TestAppContext) {
        cx.update(|app| {
            app.set_reduce_motion(true);
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let (_, cx) = cx.add_window_view(|_, _| Turns);
        cx.run_until_parked();
        assert!(cx.update(|window, app| window.simulate_next_frame(app)) > 0);
    }

    struct Probe {
        active: bool,
        shown: bool,
    }

    impl Render for Probe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.shown = delayed("probe", self.active, window, cx);
            div()
        }
    }

    fn set(cx: &mut VisualTestContext, probe: &gpui::Entity<Probe>, active: bool) {
        probe.update(cx, |probe, cx| {
            probe.active = active;
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn wait(cx: &mut VisualTestContext, by: Duration) {
        cx.executor().advance_clock(by);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn shows_after_the_delay_and_restarts_when_inactive(cx: &mut TestAppContext) {
        let (probe, cx) = cx.add_window_view(|_, _| Probe {
            active: false,
            shown: false,
        });
        let shown = |cx: &mut VisualTestContext| probe.read_with(cx, |probe, _| probe.shown);
        let almost = SPINNER_DELAY - Duration::from_millis(1);

        set(cx, &probe, true);
        wait(cx, almost);
        assert!(
            !shown(cx),
            "a load that ends inside the delay never flashes"
        );

        set(cx, &probe, false);
        wait(cx, Duration::from_millis(50));
        set(cx, &probe, true);
        wait(cx, almost);
        assert!(!shown(cx), "going inactive restarts the wait");

        wait(cx, Duration::from_millis(1));
        assert!(shown(cx), "active for the whole delay");

        set(cx, &probe, false);
        assert!(!shown(cx), "inactive hides at once");
    }
}
