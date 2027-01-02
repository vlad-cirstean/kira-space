//! The question whether to make a new storage key, in a window of its own. Closing it, quitting and
//! a window that cannot open all answer "not now".

use gpui::{
    AnyWindowHandle, App, Context, Global, IntoElement, Render, Window, WindowBounds, px, size,
};
use kira_core::log;
use kira_core::view::boot_failure::new_key_question;
use kira_ui::scale::{POPUP_H, POPUP_W};

use crate::window::open_small;

type Answer = Box<dyn FnOnce(bool)>;

/// The one question that is open.
#[derive(Default)]
struct Pending {
    answer: Option<Answer>,
    window: Option<AnyWindowHandle>,
}

impl Global for Pending {}

/// Asks the user and calls `answer` once with the choice.
pub fn ask(answer: impl FnOnce(bool) + 'static, cx: &mut App) {
    if cx.default_global::<Pending>().answer.is_some() {
        answer(false);
        return;
    }
    cx.global_mut::<Pending>().answer = Some(Box::new(answer));
    let bounds = WindowBounds::centered(None, size(px(POPUP_W), px(POPUP_H)), cx);
    let opened = open_small(
        Some(bounds),
        |cx| {
            choose(false, cx);
            true
        },
        || Question,
        cx,
    );
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => cx.update(|cx| cx.global_mut::<Pending>().window = Some(window)),
        Err(error) => {
            log::error("secrets", "cannot open a window", Some(&error));
            cx.update(|cx| choose(false, cx));
        }
    })
    .detach();
}

fn choose(confirmed: bool, cx: &mut App) {
    if let Some(answer) = cx.default_global::<Pending>().answer.take() {
        answer(confirmed);
    }
}

/// A quit answers what is still open and takes its window away.
pub(crate) fn dismiss(cx: &mut App) {
    if cx.default_global::<Pending>().answer.is_none() {
        return;
    }
    choose(false, cx);
    if let Some(window) = cx.global_mut::<Pending>().window.take() {
        // Deferred: the quit key may be this window's own.
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        });
    }
}

/// Runs `end` at quit, once an open question is answered. A system quit passes no window, and
/// `end` waits for the task that waits for this answer.
pub fn end_on_quit(cx: &mut App, mut end: impl FnMut(&mut App) + 'static) {
    cx.on_app_quit(move |cx| {
        dismiss(cx);
        end(cx);
        async {}
    })
    .detach();
}

struct Question;

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pick = |confirmed| {
            move |window: &mut Window, cx: &mut App| {
                choose(confirmed, cx);
                window.remove_window();
            }
        };
        new_key_question(pick(true), pick(false), cx)
    }
}
