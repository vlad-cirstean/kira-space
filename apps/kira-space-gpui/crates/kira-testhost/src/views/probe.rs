//! The view of the driver contract: the same screen as `driver/contract/probe/index.html`, one
//! test id for one. Text shapes, clicks that must wait, visibility, focus and typing, timers and
//! calls, and ways to fail.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext as _, ClipboardItem, Context, Div, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyBinding, KeyDownEvent, ParentElement as _, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Toggled, Window, actions,
    div, px, rgb,
};
use gpui_component::input::{InputEvent, InputState};
use kira_backend::Backend;
use kira_core::timer::{Debounce, Interval};
use kira_ui::controls::action_button;
use kira_ui::forms::{InputSize, form_input};
use kira_ui::{mark, text};
use kira_wire::Json;

use super::{Env, press};

actions!(probe, [FocusNext, FocusPrev]);

const CONTEXT: &str = "Probe";
const DEBOUNCE: Duration = Duration::from_millis(300);
const TICK: Duration = Duration::from_millis(100);
const ARM: Duration = Duration::from_millis(1000);
const POPUP: Duration = Duration::from_millis(500);
const ROWS: usize = 50;

thread_local! {
    /// What the `leak` button keeps past the window: the host reports it when the view closes.
    static KEPT: RefCell<Vec<Entity<()>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
pub(crate) struct Probe {
    plain: usize,
    later: bool,
    later_clicked: bool,
    popup: bool,
    under: usize,
    picked: Option<usize>,
    removed: bool,
    checked: bool,
    submitted: SharedString,
    escaped: bool,
    debounced: SharedString,
    never: Option<usize>,
    call_result: SharedString,
    held_result: Option<SharedString>,
    answers: Vec<(usize, SharedString)>,
    event: Option<SharedString>,
    panel: bool,
    raw: bool,
    open: bool,
    first: Option<Entity<InputState>>,
    second: Option<Entity<InputState>>,
    debounce: Option<Entity<InputState>>,
    check_focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    debouncing: Option<Debounce<Self>>,
    ticking: Option<Interval>,
    calls: Vec<Task<()>>,
    held_call: Option<Task<()>>,
    /// Held so the subscription ends with the view.
    _events: Option<Task<()>>,
}

/// What `AppService.Info` answered, or why not.
fn shown(result: Result<Json, kira_backend::CallError>) -> SharedString {
    match result {
        Ok(value) => value["version"]
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned)
            .into(),
        Err(error) => format!("error: {error}").into(),
    }
}

/// An element placed in the probe's 1440 x 960 plane.
fn at(x: f32, y: f32, w: f32, h: f32) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
}

fn at_xy(x: f32, y: f32) -> Div {
    div().absolute().left(px(x)).top(px(y))
}

impl Probe {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("tab", FocusNext, Some(CONTEXT)),
            KeyBinding::new("shift-tab", FocusPrev, Some(CONTEXT)),
        ]);
        let first = cx.new(|cx| InputState::new(window, cx));
        let second = cx.new(|cx| InputState::new(window, cx));
        let debounce = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&first, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.submitted = state.read(cx).value();
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&second, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe(&debounce, |this, state, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let value = state.read(cx).value();
            // A new keystroke drops the pending run.
            this.debouncing
                .get_or_insert_with(|| Debounce::new(DEBOUNCE))
                .call(cx, move |this, cx| {
                    this.debounced = value;
                    cx.notify();
                });
            cx.notify();
        })
        .detach();
        let pushed = cx.global::<Env>().backend.events();
        let events = cx.spawn(async move |this, cx| {
            while let Ok(event) = pushed.recv().await {
                if event.channel != "probe:event" {
                    continue;
                }
                let words = event.payload["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                this.update(cx, |this, cx| {
                    this.event = Some(words.into());
                    cx.notify();
                })
                .ok();
            }
        });
        Self {
            panel: true,
            first: Some(first),
            second: Some(second),
            debounce: Some(debounce),
            check_focus: Some(cx.focus_handle().tab_stop(true)),
            held_result: Some("none".into()),
            _events: Some(events),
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

    /// `AppService.Info` with `args`; `take` gets what it answered.
    fn info(
        cx: &mut Context<Self>,
        args: Json,
        take: impl FnOnce(&mut Self, SharedString) + 'static,
    ) -> Task<()> {
        let backend: Arc<dyn Backend> = cx.global::<Env>().backend.clone();
        let call = backend.call_raw("AppService.Info", Json::Array(vec![args]));
        cx.spawn(async move |this, cx| {
            let result = shown(call.await);
            this.update(cx, |this, cx| {
                take(this, result);
                cx.notify();
            })
            .ok();
        })
    }

    fn words(&self) -> impl IntoElement {
        let word = |index: usize, name: &'static str| {
            mark("word", div().child(text(name))).data("index", index.to_string())
        };
        let item = |id: &'static str, name: &'static str, tag: Option<&'static str>| {
            mark(
                "item",
                div()
                    .flex()
                    .gap_1()
                    .h(px(20.))
                    .child(mark("item-name", div().child(text(name))))
                    .children(tag.map(|tag| mark("item-tag", div().child(text(tag))))),
            )
            .data("id", id)
        };
        div()
            .child(mark(
                "words",
                at(20., 20., 300., 20.)
                    .flex()
                    .gap_2()
                    .child(word(0, "alpha"))
                    .child(word(1, "beta"))
                    .child(word(2, "gamma")),
            ))
            .child(mark(
                "spaced",
                at(20., 50., 300., 20.).child(text("  two   spaces  ")),
            ))
            .child(mark(
                "wrapped",
                at_xy(20., 80.)
                    .w(px(80.))
                    .child(text("one two three four five six")),
            ))
            .child(mark(
                "list",
                at_xy(20., 150.)
                    .w(px(200.))
                    .child(item("a", "Apple", None))
                    .child(item("b", "Banana", Some("new")))
                    .child(item("c", "Cherry", None)),
            ))
    }

    fn clicks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let popup = self.popup.then(|| {
            mark(
                "popup",
                at(125., 355., 110., 34.)
                    .occlude()
                    .bg(rgb(0xcccccc))
                    .child(text("popup")),
            )
        });
        div()
            .child(
                at_xy(20., 240.).child(action_button("plain").label("Plain").on_press(press(
                    cx,
                    |this, _, cx| {
                        this.plain += 1;
                        cx.notify();
                    },
                ))),
            )
            .child(mark(
                "plain-count",
                at(130., 244., 60., 16.).child(text(self.plain.to_string())),
            ))
            .child(at_xy(20., 270.).child(action_button("covered").label("Covered")))
            .child(mark(
                "cover",
                at(15., 266., 110., 32.)
                    .occlude()
                    .bg(rgb(0xeeeeee))
                    .child(text("cover")),
            ))
            .child(
                at_xy(20., 300.).child(action_button("disabled").label("Disabled").disabled(true)),
            )
            .child(
                at_xy(20., 330.).child(
                    action_button("arm")
                        .label("Arm")
                        .on_press(press(cx, |_, _, cx| {
                            Self::later(cx, ARM, |this| this.later = true)
                        })),
                ),
            )
            .child(
                at_xy(130., 330.).child(
                    action_button("later")
                        .label("Later")
                        .disabled(!self.later)
                        .on_press(press(cx, |this, _, cx| {
                            this.later_clicked = true;
                            cx.notify();
                        })),
                ),
            )
            .child(mark(
                "later-result",
                at(240., 334., 100., 16.).child(text(if self.later_clicked {
                    "clicked"
                } else {
                    "waiting"
                })),
            ))
            .child(
                at_xy(20., 360.).child(action_button("open-popup").label("Open popup").on_press(
                    press(cx, |this, _, cx| {
                        this.popup = true;
                        cx.notify();
                        Self::later(cx, POPUP, |this| this.popup = false);
                    }),
                )),
            )
            .child(
                at_xy(130., 360.).child(action_button("under").label("Under").on_press(press(
                    cx,
                    |this, _, cx| {
                        this.under += 1;
                        cx.notify();
                    },
                ))),
            )
            .child(mark(
                "under-count",
                at(240., 364., 60., 16.).child(text(self.under.to_string())),
            ))
            .children(popup)
    }

    fn visibility(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = (0..ROWS).map(|row| {
            mark(
                "row",
                div()
                    .id(("row", row))
                    .h(px(20.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.picked = Some(row);
                        cx.notify();
                    }))
                    .child(text(format!("row {row}"))),
            )
            .data("row", row.to_string())
        });
        let picked = self
            .picked
            .map_or_else(|| "none".to_owned(), |row| format!("row {row}"));
        div()
            .child(
                mark(
                    "scroller",
                    at(400., 20., 200., 100.)
                        .id("scroller")
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(rows),
                )
                .scroll(&self.scroll),
            )
            .child(mark(
                "picked",
                at(400., 130., 200., 16.).child(text(picked)),
            ))
            .child(mark("zero", at(400., 160., 0., 0.)))
            .child(
                at(400., 170., 50., 20.).overflow_hidden().child(mark(
                    "clipper",
                    div()
                        .size_full()
                        .child(mark("clipped", at(100., 0., 40., 16.).child(text("gone")))),
                )),
            )
            .children((!self.removed).then(|| {
                mark(
                    "removable",
                    at(400., 200., 100., 16.).child(text("removable")),
                )
            }))
            .child(
                at_xy(510., 196.).child(action_button("remove").label("Remove").on_press(press(
                    cx,
                    |this, _, cx| {
                        this.removed = true;
                        cx.notify();
                    },
                ))),
            )
    }

    fn typing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let input =
            |id: &'static str, label: &'static str, y: f32, state: &Option<Entity<InputState>>| {
                state.as_ref().map(|state| {
                    at(400., y, 200., 24.)
                        .child(form_input(id, state).size(InputSize::Kira).label(label))
                })
            };
        let toggled = if self.checked {
            Toggled::True
        } else {
            Toggled::False
        };
        let checkbox = self.check_focus.as_ref().map(|focus| {
            mark(
                "checkbox",
                at(400., 340., 16., 16.)
                    .id("checkbox")
                    .role(Role::CheckBox)
                    .aria_label("Check")
                    .aria_toggled(toggled)
                    .track_focus(focus)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.checked = !this.checked;
                        cx.notify();
                    }))
                    .child(text(if self.checked { "x" } else { " " })),
            )
            .focus(focus)
        });
        div()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.escaped = true;
                    cx.notify();
                }
            }))
            .children(input("first-input", "First", 240., &self.first))
            .children(input("second-input", "Second", 270., &self.second))
            .child(mark(
                "submitted",
                at(400., 300., 200., 16.).child(text(self.submitted.clone())),
            ))
            .child(mark(
                "escaped",
                at(400., 320., 200., 16.).child(text(if self.escaped { "yes" } else { "no" })),
            ))
            .children(checkbox)
            .child(
                at_xy(400., 370.).child(
                    action_button("copy")
                        .label("Copy")
                        .on_press(press(cx, |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string("copied".into()))
                        })),
                ),
            )
            .children(input("debounce", "Debounce", 400., &self.debounce))
            .child(mark(
                "debounced",
                at(400., 430., 200., 16.).child(text(self.debounced.clone())),
            ))
            .child(
                at_xy(400., 450.).child(action_button("never").label("Never").on_press(press(
                    cx,
                    |this, _, cx| {
                        this.never = Some(0);
                        this.ticking = Some(Interval::new(TICK, cx, |this: &mut Self, cx| {
                            this.never = this.never.map(|ticks| ticks + 1);
                            cx.notify();
                        }));
                        cx.notify();
                    },
                ))),
            )
            .child(mark(
                "never-state",
                at(510., 454., 100., 16.).child(text(match self.never {
                    None => "idle".to_owned(),
                    Some(0) => "armed".to_owned(),
                    Some(ticks) => format!("tick {ticks}"),
                })),
            ))
    }

    fn calling(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let answers = self.answers.iter().map(|(n, version)| {
            mark("answer", div().child(text(version.clone()))).data("n", n.to_string())
        });
        let panel = self.panel.then(|| {
            mark(
                "panel",
                at(700., 60., 500., 60.)
                    .child(
                        at_xy(0., 0.).child(
                            action_button("call-held")
                                .label("Call held")
                                .on_press(press(cx, |this, _, cx| {
                                    this.held_call = Some(Self::info(
                                        cx,
                                        serde_json::json!({ "held": true }),
                                        |this, answer| this.held_result = Some(answer),
                                    ));
                                })),
                        ),
                    )
                    .child(mark(
                        "held-result",
                        at(110., 4., 300., 16.)
                            .child(text(self.held_result.clone().unwrap_or_default())),
                    )),
            )
        });
        div()
            .child(
                at_xy(700., 20.).child(action_button("call").label("Call").on_press(press(
                    cx,
                    |this, _, cx| {
                        this.calls
                            .push(Self::info(cx, serde_json::json!({}), |this, a| {
                                this.call_result = a;
                            }));
                    },
                ))),
            )
            .child(mark(
                "call-result",
                at(810., 24., 400., 16.).child(text(self.call_result.clone())),
            ))
            .children(panel)
            .child(
                at_xy(700., 130.).child(action_button("close-panel").label("Close").on_press(
                    press(cx, |this, _, cx| {
                        this.panel = false;
                        this.held_call = None;
                        cx.notify();
                    }),
                )),
            )
            .child(
                at_xy(700., 170.).child(action_button("call-two").label("Call two").on_press(
                    press(cx, |this, _, cx| {
                        for n in 1..=2_usize {
                            this.calls.push(Self::info(
                                cx,
                                serde_json::json!({ "n": n }),
                                move |this, a| this.answers.push((n, a)),
                            ));
                        }
                    }),
                )),
            )
            .child(mark("answers", at(700., 200., 300., 60.).children(answers)))
    }

    fn failing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open;
        div()
            .child(
                at_xy(810., 270.).child(action_button("leak").label("Leak").on_press(press(
                    cx,
                    |_, _, cx| {
                        let kept = cx.new(|_| ());
                        KEPT.with_borrow_mut(|all| all.push(kept));
                    },
                ))),
            )
            .child(
                at_xy(700., 270.).child(
                    action_button("log-error")
                        .label("Log error")
                        .on_press(press(cx, |_, _, _| log::error!("probe logged error"))),
                ),
            )
            .child(
                at_xy(700., 300.).child(
                    action_button("panic")
                        .label("Panic")
                        .on_press(press(cx, |_, _, _| panic!("probe panic"))),
                ),
            )
            .child(mark(
                "event",
                at(700., 340., 300., 16.).child(text(
                    self.event.clone().unwrap_or_else(|| "no event".into()),
                )),
            ))
            .child(
                at_xy(700., 370.).child(action_button("raw").label("Raw").on_press(press(
                    cx,
                    |this, _, cx| {
                        this.raw = true;
                        cx.notify();
                    },
                ))),
            )
            // Drawn without `text`: what `rawText` must report.
            .children(
                self.raw
                    .then(|| at(810., 374., 200., 16.).child("unmarked words")),
            )
            .child(mark("twin", at(700., 410., 100., 16.).child(text("one"))))
            .child(mark("twin", at(700., 430., 100., 16.).child(text("two"))))
            // Its value says other than what it draws.
            .child(
                mark(
                    "lying",
                    at(700., 460., 100., 16.)
                        .text_color(rgb(0xcc0000))
                        .bg(rgb(0xdddddd))
                        .child(text("Red")),
                )
                .data("label", "Green"),
            )
            .child(mark(
                "toggle",
                at_xy(700., 490.)
                    .id("toggle")
                    .role(Role::Button)
                    .aria_expanded(open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = !this.open;
                        cx.notify();
                    }))
                    .child(text("Toggle")),
            ))
            .child(mark(
                "tab",
                at(700., 520., 100., 16.)
                    .id("tab")
                    .role(Role::Tab)
                    .aria_selected(open)
                    .child(text("Tab")),
            ))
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
                .relative()
                .size_full()
                .child(self.words())
                .child(self.clicks(cx))
                .child(self.visibility(cx))
                .child(self.typing(cx))
                .child(self.calling(cx))
                .child(self.failing(cx)),
        )
        .data("window-key", cx.global::<Env>().window_key.clone())
    }
}
