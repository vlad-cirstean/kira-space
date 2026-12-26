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
//!   else on the X, as the web does; a prompt and a headerless dialog on the surface.
//! - Escape closes only a dialog that is `top` of the `Layers` stack.
//! - Prompt mode: Escape is inert, Shift+Escape hides, and Mod+Enter and Mod+Backspace wait out
//!   the first 700 ms.
//! - Resizable: handles on the right and bottom edge; the dialog grows from its centre.

use crate::ThumbsOf as _;
use gpui::ScrollHandle;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, DragMoveEvent, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, anchored, canvas, deferred, div, px,
};
use gpui_base::TextSelectionLayer;

use crate::controls::focus_for;
use crate::mark::{Widget, mark, text};
use crate::overlay::Callback;
use crate::overlay::chrome::was_open;
use crate::overlay::modes::{ChordGuard, Dragged, Edge, MAX_HEIGHT_RATIO, MAX_WIDTH_RATIO, handle};
use crate::overlay::parts::{close_button, plain_key};
use crate::overlay::surface::Surface as _;
use crate::overlay::tooltip::{DismissChords, QuietFocus, cover, tooltip_card};
use crate::scale::Height;
use crate::setters::setters;
use crate::style::{KiraStyle as _, TextSize, sr_only};
use crate::tokens::{colours, lengths, numbers};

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
    close_testid: Option<SharedString>,
    header_testid: Option<SharedString>,
    header_hue: Option<(SharedString, Option<Hsla>)>,
    footer_testid: Option<SharedString>,
    description: Option<AnyElement>,
    size: DialogSize,
    fixed_height: bool,
    destructive: bool,
    dirty: bool,
    top: bool,
    upper: bool,
    inline: bool,
    header: bool,
    flush: bool,
    flush_ends: bool,
    keep_outside: bool,
    prompt: bool,
    raised: bool,
    ring_close: bool,
    /// The labels of the two resize handles; `None` is a fixed dialog.
    resize: Option<(SharedString, SharedString)>,
    instance: u64,
    width: Option<f32>,
    initial: Option<gpui::FocusHandle>,
    pinned: Option<AnyElement>,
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
        close_testid: None,
        header_testid: None,
        header_hue: None,
        footer_testid: None,
        description: None,
        size: DialogSize::Md,
        fixed_height: false,
        destructive: false,
        dirty: false,
        top: true,
        upper: false,
        inline: false,
        header: true,
        flush: false,
        flush_ends: false,
        keep_outside: false,
        prompt: false,
        raised: false,
        ring_close: false,
        resize: None,
        instance: 0,
        width: None,
        initial: None,
        pinned: None,
        body: Vec::new(),
        footer: Vec::new(),
        on_close: None,
        on_discard: None,
    }
}

setters!(Dialog {
    size: val(DialogSize),
    fixed_height: val(bool),
    destructive: val(bool),
    /// Unsaved edits: closing asks `on_discard` first.
    dirty: val(bool),
    /// Whether this is the top layer; only the top one answers Escape.
    top: val(bool),
    upper: val(bool),
    /// Draws the surface where it stands, without the scrim: the gallery and a layer test.
    inline: val(bool),
    /// A width in px instead of the size's.
    width: opt(f32),
    /// An agent's question: no key pressed for another surface answers or dismisses it.
    prompt: val(bool),
    /// Paints over other dialogs: a question one of them asked, deferred before it.
    raised: val(bool),
    /// The app opened it by itself, not a press: the X shows its ring, as `focus-visible` does.
    ring_close: val(bool),
    /// A new number is a new dialog: it takes the first focus again.
    instance: val(u64),
    on_close: cb,
    on_discard: cb,
});

impl Dialog {
    /// What [`Self::top`] was told.
    #[must_use]
    pub fn on_top(&self) -> bool {
        self.top
    }

    /// The header's test id; unmarked without one.
    #[must_use]
    pub fn header_testid(mut self, id: impl Into<SharedString>) -> Self {
        self.header_testid = Some(id.into());
        self
    }

    /// Tints the marked header with a record's band; `name` is empty without one.
    #[must_use]
    pub fn header_hue(mut self, name: impl Into<SharedString>, band: Option<Hsla>) -> Self {
        self.header_hue = Some((name.into(), band));
        self
    }

    /// Marks the footer, which then draws its edge while the body has more below.
    #[must_use]
    pub fn footer_testid(mut self, id: impl Into<SharedString>) -> Self {
        self.footer_testid = Some(id.into());
        self
    }

    /// A quiet line under the title, inside the header.
    #[must_use]
    pub fn description(mut self, el: impl IntoElement) -> Self {
        self.description = Some(el.into_any_element());
        self
    }

    /// The close button's test id; `{testid}-close` without one.
    #[must_use]
    pub fn close_testid(mut self, id: impl Into<SharedString>) -> Self {
        self.close_testid = Some(id.into());
        self
    }

    /// No header: no X, and a title only a screen reader meets. The command palette.
    #[must_use]
    pub fn headerless(mut self) -> Self {
        self.header = false;
        self
    }

    /// The body scrolls and pads its sides only: its children space themselves.
    #[must_use]
    pub fn flush_ends(mut self) -> Self {
        self.flush_ends = true;
        self
    }

    /// The body takes no padding or gap: it lays itself out.
    #[must_use]
    pub fn flush_body(mut self) -> Self {
        self.flush = true;
        self
    }

    /// A click on the scrim closes nothing, so typed text is not lost to a stray one.
    #[must_use]
    pub fn keep_on_outside_click(mut self) -> Self {
        self.keep_outside = true;
        self
    }

    /// Adds the edge handles, named by the two labels.
    #[must_use]
    pub fn resizable(
        mut self,
        width_label: impl Into<SharedString>,
        height_label: impl Into<SharedString>,
    ) -> Self {
        self.resize = Some((width_label.into(), height_label.into()));
        self
    }

    /// The control that takes the first focus of a non-destructive dialog.
    #[must_use]
    pub fn initial_focus(mut self, handle: &gpui::FocusHandle) -> Self {
        self.initial = Some(handle.clone());
        self
    }

    /// A part between the header and the body that does not scroll with it: a tab bar.
    #[must_use]
    pub fn pinned(mut self, child: impl IntoElement) -> Self {
        self.pinned = Some(child.into_any_element());
        self
    }

    /// Pins a tab row in a strip one bar high, which the body scrolls below.
    #[must_use]
    pub fn tab_strip(self, tabs: impl IntoElement) -> Self {
        self.pinned(div().flex().items_center().tall(Height::Bar).child(tabs))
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
}

fn more_below(scroll: &ScrollHandle) -> bool {
    scroll.offset().y - px(1.0) > -scroll.max_offset().y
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
        let key = SharedString::from(format!("{}#{}", self.testid, self.instance));
        let scroll = window
            .use_keyed_state(SharedString::from(format!("{key}:scroll")), cx, |_, _| {
                ScrollHandle::new()
            })
            .read(cx)
            .clone();
        let was_open = was_open(&key, window, cx);
        let guard =
            (self.prompt && !self.inline).then(|| ChordGuard::keep(&key, self.top, window, cx));
        let resize = self.resize.filter(|_| !self.inline);
        let dragged = resize.as_ref().map(|_| Dragged::keep(&key, window, cx));
        let size = dragged
            .as_ref()
            .map(|state| state.read(cx).size)
            .unwrap_or_default();
        if was_open && self.top && !self.inline && !root.contains_focused(window, cx) {
            // Tab past the last stop leaves the dialog: the page behind stays out of reach.
            let target = root.clone();
            // Asked again once this frame is drawn: a popup focused while opening is not in
            // the last frame yet.
            window.defer(cx, move |window, cx| {
                if !target.contains_focused(window, cx) {
                    window.focus(&target, cx);
                }
            });
        }
        if !was_open && !self.inline {
            cover();
            let target = match &self.initial {
                _ if self.destructive => x.clone(),
                Some(initial) => initial.clone(),
                // A prompt opens on its inert root, so a key typed elsewhere presses nothing.
                None if self.prompt || !self.header => root.clone(),
                None => x.clone(),
            };
            let quiet = target == x;
            window.defer(cx, move |window, cx| {
                if quiet {
                    cx.set_global(QuietFocus(Some(target.clone())));
                }
                window.focus(&target, cx);
            });
        }
        let card = cx.try_global::<DismissChords>().map(|chords| {
            let chord = if self.prompt {
                &chords.hide
            } else {
                &chords.cancel
            };
            tooltip_card(self.close_label.clone()).shortcut(chord.clone())
        });

        let close = closer(self.dirty, self.on_close, self.on_discard);
        let (top, dirty, prompt) = (self.top, self.dirty, self.prompt);
        let keep_outside = self.keep_outside;
        let on_key = close.clone();
        let on_scrim = close.clone();

        let header = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_5))
            .py(px(lengths::S_4))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(lengths::S_1))
                    .child(
                        mark(
                            format!("{}-title", self.testid),
                            div()
                                .text_scale(TextSize::Lg)
                                .truncated(crate::Truncate::End)
                                .child(text(self.title.clone())),
                        )
                        .data("slot", "dialog-title")
                        .heading(2),
                    )
                    .children(self.description.map(|words| {
                        div()
                            .text_scale(TextSize::Sm)
                            .text_color(colours::FG_MUTED.hsla())
                            .child(words)
                    })),
            )
            .child(close_button(
                self.close_testid
                    .clone()
                    .unwrap_or_else(|| format!("{}-close", self.testid).into()),
                self.close_label,
                &x,
                close,
                card,
                self.ring_close,
            ));

        let width = size
            .width
            .unwrap_or_else(|| self.width.unwrap_or(self.size.width()));
        let handles = match (&resize, &dragged) {
            (Some((width_label, height_label)), Some(state)) => vec![
                handle(Edge::Right, width_label.clone(), width, state, window, cx),
                handle(
                    Edge::Bottom,
                    height_label.clone(),
                    size.height.unwrap_or_else(|| self.size.fixed_height()),
                    state,
                    window,
                    cx,
                ),
            ],
            _ => Vec::new(),
        };

        let mut surface = div()
            .id(SharedString::from(format!("{}:surface", self.testid)))
            .track_focus(&root)
            .tab_group()
            .flex()
            .flex_col()
            .overflow_hidden()
            .dialog_surface()
            .text_scale(TextSize::Md)
            .relative()
            .w(px(width))
            .max_w(gpui::relative(MAX_WIDTH_RATIO))
            .max_h(gpui::relative(MAX_HEIGHT_RATIO))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // The press above never reaches the root's layer: the panel selects its own text.
            .child(TextSelectionLayer)
            .on_key_down(move |event, window, cx| {
                // A prompt hides by Shift+Escape alone.
                let hides = !prompt || event.keystroke.modifiers.shift;
                if top && hides && plain_key(event) == Some("escape") {
                    cx.stop_propagation();
                    on_key(window, cx);
                }
            })
            .when(self.header, |el| match self.header_testid {
                // Marked only where a spec reads it: the web names no header by itself.
                Some(testid) => {
                    let (hue, band) = match self.header_hue {
                        Some((name, band)) => (Some(name), band),
                        None => (None, None),
                    };
                    let header = header.when_some(band, |header, band| header.bg(band));
                    let marked = mark(testid, header).data("slot", "dialog-header");
                    el.child(match hue {
                        Some(hue) => marked.data("hue", hue),
                        None => marked,
                    })
                }
                None => el.child(header),
            })
            .when(!self.header && !self.title.is_empty(), |el| {
                el.child(
                    mark(
                        format!("{}-title", self.testid),
                        sr_only(self.title.clone()),
                    )
                    .data("slot", "dialog-title")
                    .heading(2),
                )
            })
            .children(
                self.pinned
                    .map(|part| div().flex_none().px(px(lengths::S_5)).child(part)),
            )
            .child(
                mark(
                    "dialog-body",
                    div()
                        .id(SharedString::from(format!("{key}:body")))
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .map(|el| {
                            if self.flush {
                                el.overflow_hidden()
                            } else {
                                let el = el
                                    .overflow_y_scroll()
                                    .track_scroll(&scroll)
                                    .px(px(lengths::S_5))
                                    // The web's scrollbar takes its own room; the thumb here lies
                                    // over the content.
                                    .when(scroll.max_offset().y > px(0.0), |el| {
                                        el.pr(px(lengths::S_5 * 2.0))
                                    });
                                if self.flush_ends {
                                    el
                                } else {
                                    el.gap(px(lengths::S_5)).py(px(lengths::S_5))
                                }
                            }
                        })
                        .children(self.body)
                        .thumbs_of(&scroll),
                )
                .data("slot", "dialog-body")
                .scroll(&scroll),
            )
            .when(!self.footer.is_empty(), |el| {
                let footer = div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(lengths::S_3))
                    .px(px(lengths::S_5))
                    .py(px(lengths::S_4))
                    .children(self.footer);
                let Some(testid) = self.footer_testid.clone() else {
                    return el.child(mark("dialog-footer", footer).data("slot", "dialog-footer"));
                };
                let more = more_below(&scroll);
                let edge = if more {
                    colours::BORDER.hsla()
                } else {
                    gpui::transparent_black()
                };
                // The body's scroll range is known only once it is laid out.
                let watched = scroll.clone();
                let watch = canvas(
                    move |_, window, _| {
                        if more_below(&watched) != more {
                            window.request_animation_frame();
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0();
                let footer = footer.relative().rule_top().border_color(edge).child(watch);
                el.child(
                    mark(testid, footer)
                        .data("slot", "dialog-footer")
                        .data("more-below", more.to_string()),
                )
            });
        let height = size
            .height
            .or_else(|| self.fixed_height.then(|| self.size.fixed_height()));
        if let Some(height) = height {
            surface = surface.h(px(height));
        }
        let armed = guard.as_ref().map(|guard| guard.read(cx).armed());
        if let Some(guard) = guard {
            surface = surface.on_modifiers_changed(move |event, _, cx| {
                guard.update(cx, |guard, cx| guard.modifiers(event.modifiers, cx));
            });
        }
        surface = surface.children(handles);

        let mut marked = mark(self.testid, surface)
            .focus(&root)
            .variant(self.size.name())
            .flag("dirty", dirty)
            .flag("destructive", self.destructive)
            .data("slot", "dialog-content")
            .data("haspopup", "dialog")
            .widget(Widget {
                role: Some(Role::Dialog),
                label: Some(self.title),
                ..Widget::default()
            });
        if let Some(armed) = armed {
            marked = marked.data("chords-armed", if armed { "true" } else { "false" });
        }

        if self.inline {
            return marked.into_any_element();
        }
        // Over the window, however small the box of the view that hosts the dialog.
        let viewport = window.viewport_size();
        let over = deferred(
            anchored().position(gpui::Point::default()).child(
                mark(
                    "dialog-scrim",
                    div()
                        .id(SharedString::from("dialog-scrim"))
                        .w(viewport.width)
                        .h(viewport.height)
                        .flex()
                        .justify_center()
                        .map(|el| {
                            if self.upper {
                                el.items_start().pt(viewport.height / 3.0)
                            } else {
                                el.items_center()
                            }
                        })
                        .scrim()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_: &gpui::MouseDownEvent, window, cx| {
                                if !dirty && !keep_outside {
                                    on_scrim(window, cx);
                                }
                            },
                        )
                        .when_some(dragged, |el, state| {
                            el.on_drag_move(move |event: &DragMoveEvent<Edge>, window, cx| {
                                let edge = *event.drag(cx);
                                state.update(cx, |state, cx| {
                                    state.drag_to(edge, event.event.position, window);
                                    cx.notify();
                                });
                            })
                        })
                        .child(marked),
                )
                .data("slot", "dialog-overlay"),
            ),
        )
        .priority(numbers::Z_DIALOG as usize + usize::from(self.raised));
        if self.raised {
            // GPUI paints a nested dialog's deferred draw in a later round, whatever the priority.
            return deferred(over)
                .priority(numbers::Z_DIALOG as usize + 1)
                .into_any_element();
        }
        over.into_any_element()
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

    /// The web skips a dialog's entrance under reduced motion; this one has none to skip.
    #[gpui::test]
    fn a_dialog_opens_at_rest(cx: &mut TestAppContext) {
        cx.update(|app| {
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let (_, cx) = cx.add_window_view(|_, _| Host {
            top: true,
            dirty: false,
            closed: Rc::default(),
            asked: Rc::default(),
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|window, app| window.simulate_next_frame(app)), 0);
    }

    #[cfg(feature = "record")]
    struct Covered {
        open: bool,
    }

    #[cfg(feature = "record")]
    impl Render for Covered {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use crate::overlay::DelayedTooltip as _;
            use gpui::{InteractiveElement as _, ParentElement as _, Styled as _, div, px};

            let button = div()
                .id("button")
                .w(px(80.0))
                .h(px(24.0))
                .delayed_tooltip(crate::overlay::tooltip::tooltip("New", None));
            let mut root = div().size_full().child(button);
            if self.open {
                root = root.child(dialog("d", "Title", "Close"));
            }
            crate::mark::frame(root)
        }
    }

    /// GPUI shows a pending hover card by the trigger's bounds alone, over a dialog opened since.
    #[cfg(feature = "record")]
    #[gpui::test]
    fn no_hover_card_over_a_dialog(cx: &mut TestAppContext) {
        use std::time::Duration;

        use gpui::{Modifiers, point, px};

        use crate::mark::record::{find, reset, tree};

        cx.update(|app| {
            app.set_reduce_motion(true);
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let (host, cx) = cx.add_window_view(|_, _| Covered { open: false });
        cx.run_until_parked();
        let hover_then = |open: bool, cx: &mut gpui::VisualTestContext| {
            cx.simulate_mouse_move(point(px(200.0), px(200.0)), None, Modifiers::none());
            host.update(cx, |host, cx| {
                host.open = false;
                cx.notify();
            });
            cx.run_until_parked();
            cx.simulate_mouse_move(point(px(10.0), px(10.0)), None, Modifiers::none());
            host.update(cx, |host, cx| {
                host.open = open;
                cx.notify();
            });
            cx.run_until_parked();
            reset();
            cx.executor().advance_clock(Duration::from_secs(2));
            cx.run_until_parked();
            find(&tree(), "tooltip").is_some()
        };

        assert!(hover_then(false, cx), "the card shows over its own button");
        assert!(!hover_then(true, cx), "no card over the dialog");
    }
}
