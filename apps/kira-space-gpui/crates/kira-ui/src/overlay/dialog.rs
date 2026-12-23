//! A modal dialog drawn in place: scrim, surface, header with title and close button, body, footer.
//!
//! `gpui-component`'s `Dialog` is opened through a `Root` and draws its own header and footer, so a
//! spec could not reach its title or close button by test id. This one takes the same pieces as
//! plain data and callbacks.
//!
//! - Size: the five widths of the web dialog; `fixed_height` pins the tall form.
//! - Discard guard: while `dirty`, Escape and the X call `on_discard` (the host asks to discard,
//!   then closes) and an outside click does nothing.
//! - First focus: a destructive dialog opens on the X, so Enter closes; otherwise on `initial`,
//!   else the surface.
//! - Escape closes only a dialog that is `top` of the `Layers` stack.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    RenderOnce, Role, SharedString, Styled as _, Window, deferred, div, px,
};

use crate::controls::focus_for;
use crate::mark::{Widget, mark, text};
use crate::overlay::Callback;
use crate::overlay::parts::{close_button, plain_key};
use crate::overlay::surface::Surface as _;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{lengths, numbers};

/// Dialog widths in px: `sm` 400 up to `2xl` 900; `full` fills the window less a margin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DialogSize {
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
    Full,
}

impl DialogSize {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Xxl => "2xl",
            Self::Full => "full",
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::Sm => 400.0,
            Self::Md => 480.0,
            Self::Lg => 600.0,
            Self::Xl => 720.0,
            Self::Xxl => 900.0,
            Self::Full => 1280.0,
        }
    }

    fn fixed_height(self) -> f32 {
        match self {
            Self::Xxl => 640.0,
            Self::Full => 800.0,
            _ => 560.0,
        }
    }
}

#[derive(IntoElement)]
pub struct Dialog {
    testid: SharedString,
    title: SharedString,
    close_label: SharedString,
    size: DialogSize,
    fixed_height: bool,
    destructive: bool,
    dirty: bool,
    top: bool,
    inline: bool,
    header: bool,
    flush: bool,
    width: Option<f32>,
    initial: Option<gpui::FocusHandle>,
    body: Vec<AnyElement>,
    footer: Vec<AnyElement>,
    on_close: Option<Callback>,
    on_discard: Option<Callback>,
}

pub fn dialog(
    testid: impl Into<SharedString>,
    title: impl Into<SharedString>,
    close_label: impl Into<SharedString>,
) -> Dialog {
    Dialog {
        testid: testid.into(),
        title: title.into(),
        close_label: close_label.into(),
        size: DialogSize::Md,
        fixed_height: false,
        destructive: false,
        dirty: false,
        top: true,
        inline: false,
        header: true,
        flush: false,
        width: None,
        initial: None,
        body: Vec::new(),
        footer: Vec::new(),
        on_close: None,
        on_discard: None,
    }
}

impl Dialog {
    #[must_use]
    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn fixed_height(mut self, on: bool) -> Self {
        self.fixed_height = on;
        self
    }

    #[must_use]
    pub fn destructive(mut self, on: bool) -> Self {
        self.destructive = on;
        self
    }

    /// Unsaved edits: closing asks `on_discard` first.
    #[must_use]
    pub fn dirty(mut self, on: bool) -> Self {
        self.dirty = on;
        self
    }

    /// Whether this is the top layer; only the top one answers Escape.
    #[must_use]
    pub fn top(mut self, on: bool) -> Self {
        self.top = on;
        self
    }

    /// Draws the surface where it stands, without the scrim: the gallery and a layer test.
    #[must_use]
    pub fn inline(mut self, on: bool) -> Self {
        self.inline = on;
        self
    }

    /// No header: no title and no X. The command palette.
    #[must_use]
    pub fn headerless(mut self) -> Self {
        self.header = false;
        self
    }

    /// The body takes no padding or gap: it lays itself out.
    #[must_use]
    pub fn flush_body(mut self) -> Self {
        self.flush = true;
        self
    }

    /// A width in px instead of the size's.
    #[must_use]
    pub fn width(mut self, px: f32) -> Self {
        self.width = Some(px);
        self
    }

    /// The control that takes the first focus of a non-destructive dialog.
    #[must_use]
    pub fn initial_focus(mut self, handle: &gpui::FocusHandle) -> Self {
        self.initial = Some(handle.clone());
        self
    }

    #[must_use]
    pub fn body(mut self, child: impl IntoElement) -> Self {
        self.body.push(child.into_any_element());
        self
    }

    #[must_use]
    pub fn footer(mut self, child: impl IntoElement) -> Self {
        self.footer.push(child.into_any_element());
        self
    }

    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(std::rc::Rc::new(f));
        self
    }

    #[must_use]
    pub fn on_discard(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_discard = Some(std::rc::Rc::new(f));
        self
    }
}

/// What an Escape, the X or an outside click does.
fn closer(dirty: bool, on_close: Option<Callback>, on_discard: Option<Callback>) -> Callback {
    std::rc::Rc::new(move |window, cx| {
        let target = if dirty {
            on_discard.as_ref().or(on_close.as_ref())
        } else {
            on_close.as_ref()
        };
        if let Some(f) = target {
            f(window, cx);
        }
    })
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let root = focus_for(
            &SharedString::from(format!("{}:root", self.testid)),
            window,
            cx,
        );
        let x = focus_for(
            &SharedString::from(format!("{}-close", self.testid)),
            window,
            cx,
        );
        let opened = window.use_keyed_state(
            SharedString::from(format!("{}:opened", self.testid)),
            cx,
            |_, _| false,
        );
        if *opened.read(cx) && self.top && !self.inline && !root.contains_focused(window, cx) {
            // Tab past the last stop leaves the dialog: the page behind stays out of reach.
            let target = root.clone();
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }
        if !*opened.read(cx) {
            opened.update(cx, |opened, _| *opened = true);
            let target = if self.destructive {
                x.clone()
            } else {
                self.initial.clone().unwrap_or_else(|| root.clone())
            };
            if !self.inline {
                window.defer(cx, move |window, cx| window.focus(&target, cx));
            }
        }

        let close = closer(self.dirty, self.on_close, self.on_discard);
        let (top, dirty) = (self.top, self.dirty);
        let on_key = close.clone();
        let on_scrim = close.clone();

        let header = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_4))
            .py(px(lengths::S_3))
            .child(
                div().flex_1().min_w_0().child(
                    mark(
                        format!("{}-title", self.testid),
                        div()
                            .text_scale(TextSize::Lg)
                            .truncated(crate::Truncate::End)
                            .child(text(self.title.clone())),
                    )
                    .heading(2),
                ),
            )
            .child(close_button(
                format!("{}-close", self.testid).into(),
                self.close_label,
                &x,
                close,
            ));

        let mut surface = div()
            .id(SharedString::from(format!("{}:surface", self.testid)))
            .track_focus(&root)
            .tab_group()
            .flex()
            .flex_col()
            .overflow_hidden()
            .dialog_surface()
            .text_scale(TextSize::Md)
            .w(px(self.width.unwrap_or(self.size.width())))
            .max_w(gpui::relative(0.9))
            .max_h(gpui::relative(0.8))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(move |event, window, cx| {
                if top && plain_key(event) == Some("escape") {
                    cx.stop_propagation();
                    on_key(window, cx);
                }
            })
            .when(self.header, |el| el.child(header))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(!self.flush, |el| {
                        el.gap(px(lengths::S_3)).p(px(lengths::S_4))
                    })
                    .children(self.body),
            )
            .when(!self.footer.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(lengths::S_2))
                        .px(px(lengths::S_4))
                        .py(px(lengths::S_3))
                        .children(self.footer),
                )
            });
        if self.fixed_height {
            surface = surface.h(px(self.size.fixed_height()));
        }

        let marked = mark(self.testid, surface)
            .focus(&root)
            .variant(self.size.name())
            .flag("dirty", dirty)
            .flag("destructive", self.destructive)
            .data("haspopup", "dialog")
            .widget(Widget {
                role: Some(Role::Dialog),
                label: Some(self.title),
                ..Widget::default()
            });

        if self.inline {
            return marked.into_any_element();
        }
        deferred(
            div()
                .id(SharedString::from("dialog-scrim"))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .scrim()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    move |_: &gpui::MouseDownEvent, window, cx| {
                        if !dirty {
                            on_scrim(window, cx);
                        }
                    },
                )
                .child(marked),
        )
        .priority(numbers::Z_DIALOG as usize)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, IntoElement, Render, TestAppContext, Window};

    use super::dialog;

    struct Host {
        top: bool,
        dirty: bool,
        closed: Rc<Cell<u32>>,
        asked: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (closed, asked) = (self.closed.clone(), self.asked.clone());
            dialog("d", "Title", "Close")
                .top(self.top)
                .dirty(self.dirty)
                .on_close(move |_, _| closed.set(closed.get() + 1))
                .on_discard(move |_, _| asked.set(asked.get() + 1))
        }
    }

    /// Escape closes a clean dialog, asks to discard a dirty one; a layer below the top ignores it.
    #[gpui::test]
    fn escape_goes_to_the_top_dialog_and_honours_the_discard_guard(cx: &mut TestAppContext) {
        cx.update(|app| {
            app.set_reduce_motion(true);
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let (closed, asked) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (host, cx) = cx.add_window_view(|_, _| Host {
            top: true,
            dirty: false,
            closed: closed.clone(),
            asked: asked.clone(),
        });
        cx.run_until_parked();
        let set = |top: bool, dirty: bool, cx: &mut gpui::VisualTestContext| {
            host.update(cx, |host, cx| {
                (host.top, host.dirty) = (top, dirty);
                cx.notify();
            });
            cx.run_until_parked();
        };

        cx.simulate_keystrokes("escape");
        assert_eq!((closed.get(), asked.get()), (1, 0));

        set(false, false, cx);
        cx.simulate_keystrokes("escape");
        assert_eq!(
            (closed.get(), asked.get()),
            (1, 0),
            "a lower layer ignores Escape"
        );

        set(true, true, cx);
        cx.simulate_keystrokes("escape");
        assert_eq!(
            (closed.get(), asked.get()),
            (1, 1),
            "dirty asks before closing"
        );
    }
}
