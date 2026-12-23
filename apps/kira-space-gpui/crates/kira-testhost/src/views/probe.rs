//! One view with every case the driver contract needs: text shapes, clicks that must wait,
//! visibility, focus and typing, timers and calls, and ways to fail.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext as _, ClipboardItem, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyBinding, KeyDownEvent, ParentElement as _, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Toggled, Window, actions,
    div, px, rgb,
};
use gpui_component::input::{InputEvent, InputState};
use kira_backend::Backend;
use kira_ui::{button, mark, text, text_input};
use kira_wire::Json;

use super::Env;

actions!(probe, [FocusNext, FocusPrev]);

const CONTEXT: &str = "Probe";
const DEBOUNCE: Duration = Duration::from_millis(300);
const SHORT: Duration = Duration::from_millis(100);
const POPUP: Duration = Duration::from_millis(200);
const ROWS: usize = 20;
const OPTIONS: [&str; 3] = ["red", "green", "blue"];

#[derive(Default)]
pub(crate) struct Probe {
    clicks: usize,
    enabled_later: bool,
    popup: bool,
    under_clicks: usize,
    removed: bool,
    checked: bool,
    select_open: bool,
    color: Option<SharedString>,
    submitted: Option<SharedString>,
    escaped: bool,
    pasted: Option<SharedString>,
    searched: Option<SharedString>,
    ticks: usize,
    held: Option<SharedString>,
    results: Vec<SharedString>,
    late: Option<SharedString>,
    panel: bool,
    raw: bool,
    name: Option<Entity<InputState>>,
    second: Option<Entity<InputState>>,
    search: Option<Entity<InputState>>,
    check_focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    debounce: Option<Task<()>>,
    ticking: Option<Task<()>>,
    late_call: Option<Task<()>>,
}

fn shown(result: Result<Json, kira_backend::CallError>) -> SharedString {
    match result {
        Ok(Json::String(text)) => text.into(),
        Ok(other) => other.to_string().into(),
        Err(error) => format!("error: {error}").into(),
    }
}

impl Probe {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("tab", FocusNext, Some(CONTEXT)),
            KeyBinding::new("shift-tab", FocusPrev, Some(CONTEXT)),
        ]);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let second = cx.new(|cx| InputState::new(window, cx).placeholder("Second"));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        cx.subscribe(&name, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submitted = Some(state.read(cx).value());
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&second, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe(&search, |this, state, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let value = state.read(cx).value();
            // A new keystroke drops the pending run.
            this.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DEBOUNCE).await;
                this.update(cx, |this, cx| {
                    this.searched = Some(value);
                    cx.notify();
                })
                .ok();
            }));
            cx.notify();
        })
        .detach();
        Self {
            panel: true,
            name: Some(name),
            second: Some(second),
            search: Some(search),
            check_focus: Some(cx.focus_handle().tab_stop(true)),
            ..Self::default()
        }
    }

    /// Changes the view after `after` on the app's clock.
    fn later(cx: &mut Context<Self>, after: Duration, change: fn(&mut Self)) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |this, cx| {
                change(this);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn call(
        cx: &mut Context<Self>,
        method: &'static str,
        take: fn(&mut Self, SharedString),
    ) -> Task<()> {
        let backend: Arc<dyn Backend> = cx.global::<Env>().backend.clone();
        let call = backend.call_raw(method, Json::Array(Vec::new()));
        cx.spawn(async move |this, cx| {
            let result = shown(call.await);
            this.update(cx, |this, cx| {
                take(this, result);
                cx.notify();
            })
            .ok();
        })
    }

    fn texts(&self) -> impl IntoElement {
        let items = ["alpha", "beta", "gamma"]
            .map(|name| mark("item", div().child(text(format!("item {name}")))).data("name", name));
        div()
            .child(mark("greeting", div().child(text("Hello World"))))
            .child(mark("whitespace", div().child(text("  spaced    out  "))))
            .child(mark(
                "wrapped",
                div()
                    .w(px(120.))
                    .child(text("a line long enough to wrap onto a second one")),
            ))
            .child(mark(
                "pieces",
                div().flex().child(text("Con")).child(text("cat")),
            ))
            .child(mark("list", div().flex().gap_2().children(items)))
            .child(mark(
                "card",
                div().child(mark("badge", div().child(text("new")))),
            ))
            .child(mark("twin", div().child(text("twin"))))
            .child(mark("twin", div().child(text("twin"))))
            .child(mark(
                "swatch",
                div()
                    .w(px(40.))
                    .h(px(10.))
                    .bg(rgb(0x336699))
                    .border_1()
                    .border_color(rgb(0xff8800)),
            ))
    }

    fn clicks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = format!("clicked {}", self.clicks);
        let under = format!("under {}", self.under_clicks);
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                button("normal", "Normal").on_click(cx.listener(|this, _, _, cx| {
                    this.clicks += 1;
                    cx.notify();
                })),
            )
            .child(mark("count", div().child(text(count))))
            .child(
                div()
                    .relative()
                    .child(button("covered", "Covered"))
                    .child(mark(
                        "cover",
                        div().absolute().top_0().left_0().size_full().occlude(),
                    )),
            )
            .child(button("disabled", "Disabled").disabled(true))
            .child(
                button("enable", "Enable soon").on_click(cx.listener(|_, _, _, cx| {
                    Self::later(cx, SHORT, |this| this.enabled_later = true);
                })),
            )
            .child(button("enabled-after-timer", "Later").disabled(!self.enabled_later))
            .child(
                button("popup-open", "Popup").on_click(cx.listener(|this, _, _, cx| {
                    this.popup = true;
                    cx.notify();
                    Self::later(cx, POPUP, |this| this.popup = false);
                })),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("under", "Under").on_click(cx.listener(|this, _, _, cx| {
                            this.under_clicks += 1;
                            cx.notify();
                        })),
                    )
                    .children(self.popup.then(|| {
                        mark(
                            "popup",
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .occlude()
                                .bg(rgb(0x444444)),
                        )
                    })),
            )
            .child(mark("under-count", div().child(text(under))))
    }

    fn visibility(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = (0..ROWS).map(|row| {
            mark("row", div().h(px(20.)).child(text(format!("row {row}"))))
                .data("index", row.to_string())
        });
        div()
            .flex()
            .gap_2()
            .child(mark("zero", div().w(px(0.)).h(px(0.))))
            .child(
                div()
                    .h(px(0.))
                    .overflow_hidden()
                    .child(mark("clipped", div().child(text("clipped away")))),
            )
            .child(
                mark(
                    "scroller",
                    div()
                        .id("scroller")
                        .w(px(160.))
                        .h(px(100.))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(rows),
                )
                .scroll(&self.scroll),
            )
            .children((!self.removed).then(|| mark("removable", div().child(text("here for now")))))
            .child(
                button("remove", "Remove").on_click(cx.listener(|this, _, _, cx| {
                    this.removed = true;
                    cx.notify();
                })),
            )
    }

    fn typing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = [
            ("name", &self.name),
            ("second", &self.second),
            ("search", &self.search),
        ]
        .into_iter()
        .filter_map(|(id, state)| Some(div().w(px(160.)).child(text_input(id, state.as_ref()?))));
        let toggled = if self.checked {
            Toggled::True
        } else {
            Toggled::False
        };
        let toggle = |this: &mut Self, cx: &mut Context<Self>| {
            this.checked = !this.checked;
            cx.notify();
        };
        let checkbox = self.check_focus.as_ref().map(|focus| {
            mark(
                "agree",
                div()
                    .id("agree")
                    .role(Role::CheckBox)
                    .aria_label("Agree")
                    .aria_toggled(toggled)
                    .track_focus(focus)
                    .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
                    .child(text(if self.checked {
                        "[x] Agree"
                    } else {
                        "[ ] Agree"
                    })),
            )
            .focus(focus)
        });
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.escaped = true;
                    cx.notify();
                }
            }))
            .children(inputs)
            .children(checkbox)
            .children(self.submitted.as_ref().map(|value| {
                mark(
                    "submitted",
                    div().child(text(format!("submitted: {value}"))),
                )
            }))
            .children(
                self.escaped
                    .then(|| mark("escaped", div().child(text("escaped")))),
            )
            .children(
                self.searched
                    .as_ref()
                    .map(|value| mark("searched", div().child(text(format!("searched: {value}"))))),
            )
    }

    fn choosing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.color.clone().unwrap_or_else(|| "none".into());
        let options = self.select_open.then(|| {
            let items = OPTIONS.map(|color| {
                mark(
                    "option",
                    div()
                        .id(color)
                        .role(Role::ListBoxOption)
                        .aria_selected(self.color.as_deref() == Some(color))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.color = Some(color.into());
                            this.select_open = false;
                            cx.notify();
                        }))
                        .child(text(color)),
                )
                .data("value", color)
            });
            mark(
                "options",
                div().id("options").role(Role::ListBox).children(items),
            )
        });
        div()
            .flex()
            .gap_2()
            .child(
                button("select", chosen).on_click(cx.listener(|this, _, _, cx| {
                    this.select_open = !this.select_open;
                    cx.notify();
                })),
            )
            .children(options)
            .child(button("copy", "Copy").on_click(cx.listener(|_, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string("copied text".into()));
            })))
            .child(
                button("paste", "Paste").on_click(cx.listener(|this, _, _, cx| {
                    this.pasted = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .map(Into::into);
                    cx.notify();
                })),
            )
            .children(
                self.pasted
                    .as_ref()
                    .map(|value| mark("pasted", div().child(text(value.clone())))),
            )
    }

    fn calling(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ticks = format!("ticks {}", self.ticks);
        let results = self
            .results
            .iter()
            .map(|result| mark("result", div().child(text(result.clone()))));
        let panel = self.panel.then(|| {
            mark(
                "panel",
                div()
                    .flex()
                    .gap_2()
                    .child(
                        button("late", "Load late").on_click(cx.listener(|this, _, _, cx| {
                            this.late_call =
                                Some(Self::call(cx, "Probe.late", |this, v| this.late = Some(v)));
                        })),
                    )
                    .child(button("close-panel", "Close panel").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.panel = false;
                            this.late_call = None;
                            cx.notify();
                        },
                    ))),
            )
        });
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                button("tick", "Tick").on_click(cx.listener(|this, _, _, cx| {
                    this.ticking = Some(cx.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor().timer(SHORT).await;
                            let alive = this.update(cx, |this, cx| {
                                this.ticks += 1;
                                cx.notify();
                            });
                            if alive.is_err() {
                                return;
                            }
                        }
                    }));
                })),
            )
            .child(mark("ticks", div().child(text(ticks))))
            .child(
                button("held", "Held call").on_click(cx.listener(|_, _, _, cx| {
                    Self::call(cx, "Probe.held", |this, v| this.held = Some(v)).detach();
                })),
            )
            .children(
                self.held
                    .as_ref()
                    .map(|value| mark("held-result", div().child(text(value.clone())))),
            )
            .child(
                button("two", "Two calls").on_click(cx.listener(|_, _, _, cx| {
                    for method in ["Probe.first", "Probe.second"] {
                        Self::call(cx, method, |this, v| this.results.push(v)).detach();
                    }
                })),
            )
            .children(results)
            .children(panel)
            .children(
                self.late
                    .as_ref()
                    .map(|value| mark("late-result", div().child(text(value.clone())))),
            )
    }

    fn failing(cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .gap_2()
            .child(button("panic", "Panic").on_click(cx.listener(|_, _, _, _| {
                panic!("probe: asked to panic");
            })))
            .child(
                button("log-error", "Log error").on_click(cx.listener(|_, _, _, _| {
                    log::error!("probe: asked to log an error");
                })),
            )
            // Its value says other than what it draws.
            .child(mark("lying", div().child(text("drawn"))).data("value", "claimed"))
            .child(
                button("raw", "Show raw text").on_click(cx.listener(|this, _, _, cx| {
                    this.raw = true;
                    cx.notify();
                })),
            )
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        mark(
            "probe",
            div()
                .key_context(CONTEXT)
                .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
                .on_action(cx.listener(|_, _: &FocusPrev, window, cx| window.focus_prev(cx)))
                .size_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_2()
                .child(self.texts())
                .child(self.clicks(cx))
                .child(self.visibility(cx))
                .child(self.typing(cx))
                .child(self.choosing(cx))
                .child(self.calling(cx))
                .child(Self::failing(cx))
                // Drawn without `text`: what `rawText` must report.
                .children(self.raw.then_some("unrecorded raw text")),
        )
    }
}
