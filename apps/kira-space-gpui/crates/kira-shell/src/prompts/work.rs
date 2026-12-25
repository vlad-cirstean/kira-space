//! The routed `quit` and `stop-work` prompts. Every dismissal cancels, and the backend closes the
//! router entry.

use gpui::{App, Context, IntoElement, Render, Window};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_core::view::PRODUCT;
use kira_i18n::format::{join_list, join_sentences};
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client;
use kira_ui::overlay::{Confirm, Tone, confirm};
use kira_wire::bridge::{
    LIFECYCLE_SERVICE_CANCEL_QUIT, LIFECYCLE_SERVICE_CONFIRM_QUIT, LIFECYCLE_SERVICE_QUIT_STATUS,
    LifecycleConfirmQuitArgs, WORK_SERVICE_DISMISS_STOP_ALL, WORK_SERVICE_LIVE,
    WORK_SERVICE_STOP_ALL, WorkHostArgs,
};
use kira_wire::livework::Summary;
use kira_wire::shell::QuitStatus;
use std::cell::Cell;
use std::rc::Rc;

/// "3 agents and 1 script are running."
fn running_work(counts: [i64; 4], cx: &App) -> String {
    let total: i64 = counts.iter().sum();
    if total == 0 {
        return t(cx, common::RUNNING_WORK_NONE_HINT, &[]);
    }
    let labels = [
        common::RUNNING_WORK_AGENTS_LABEL,
        workbench::RUNNING_WORK_RUNS_LABEL,
        workbench::RUNNING_WORK_SCRIPTS_LABEL,
        workbench::RUNNING_WORK_OTHER_LABEL,
    ];
    let parts: Vec<String> = counts
        .iter()
        .zip(labels)
        .filter(|(count, _)| **count > 0)
        .map(|(count, label)| t(cx, label, &[("count", (*count).into())]))
        .collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let work = join_list(Clock::locale(cx), &parts);
    let message = if total == 1 {
        workbench::RUNNING_WORK_SINGLE_BODY
    } else {
        workbench::RUNNING_WORK_MULTIPLE_BODY
    };
    t(cx, message, &[("work", work.into())])
}

/// A read or write of a prompt: its pending flag and failure.
#[derive(Default)]
struct Act {
    pending: bool,
    error: String,
}

/// Awaits a call, then applies its answer or records its failure.
fn settle<V: 'static, T: serde::de::DeserializeOwned + 'static>(
    call: kira_query::client::Call<T>,
    act: fn(&mut V) -> &mut Act,
    apply: fn(&mut V, T),
    cx: &mut Context<V>,
) {
    cx.spawn(async move |this, cx| {
        let answer = call.wait().await;
        this.update(cx, |view, cx| {
            act(view).pending = false;
            match answer {
                Ok(value) => {
                    act(view).error.clear();
                    apply(view, value);
                }
                Err(error) => act(view).error = error.to_string(),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

fn run<V: 'static>(
    call: kira_query::client::Call<()>,
    act: fn(&mut V) -> &mut Act,
    view: &mut V,
    cx: &mut Context<V>,
) {
    act(view).pending = true;
    cx.notify();
    settle(call, act, |_, ()| {}, cx);
}

/// A prompt that stops or leaves work, showing its own pending and failure.
fn asks(
    title: String,
    message: String,
    label: String,
    act: &Act,
    top: &Cell<bool>,
    cx: &App,
) -> Confirm {
    confirm(
        title,
        message,
        label,
        t(cx, common::ACTION_CANCEL_LABEL, &[]),
        t(cx, common::ACTION_CLOSE_LABEL, &[]),
    )
    .tone(Tone::Danger)
    .top(top.get())
    .pending(act.pending)
    .error(act.error.clone())
}

/// A button's press: makes its call, if it has one, and follows it in the prompt.
fn press<V: 'static>(
    act: fn(&mut V) -> &mut Act,
    make: impl Fn(&mut App) -> Option<kira_query::client::Call<()>> + 'static,
    cx: &mut Context<V>,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let prompt = cx.weak_entity();
    move |_, cx| {
        let Some(call) = make(cx) else { return };
        prompt.update(cx, |view, cx| run(call, act, view, cx)).ok();
    }
}

pub(super) struct QuitPrompt {
    top: Rc<Cell<bool>>,
    status: Option<QuitStatus>,
    act: Act,
}

impl QuitPrompt {
    pub(super) fn new(top: Rc<Cell<bool>>, cx: &mut Context<Self>) -> Self {
        let call = client::call(LIFECYCLE_SERVICE_QUIT_STATUS, [], cx);
        settle(
            call,
            |v: &mut Self| &mut v.act,
            |v, s| v.status = Some(s),
            cx,
        );
        Self {
            top,
            status: None,
            act: Act::default(),
        }
    }
}

impl Render for QuitPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.status.clone().unwrap_or_default();
        let total = s.agents + s.runs + s.scripts + s.other;
        // Only unsaved files and no work: the quit stops nothing, it discards drafts.
        let discard_only = total == 0 && s.unsaved > 0;
        let mut message = Vec::new();
        if self.status.is_some() {
            if !discard_only {
                message.push(running_work([s.agents, s.runs, s.scripts, s.other], cx));
            }
            if s.unsaved > 0 {
                message.push(t(
                    cx,
                    workbench::QUIT_CONFIRM_UNSAVED_BODY,
                    &[("count", s.unsaved.into())],
                ));
            }
            if s.keepable > 0 && s.keepable < total {
                message.push(t(cx, workbench::QUIT_CONFIRM_ENDING_BODY, &[]));
            }
        }
        let label = if discard_only {
            t(cx, workbench::QUIT_CONFIRM_DISCARD_QUIT_LABEL, &[])
        } else {
            t(cx, common::ACTION_STOP_ALL_LABEL, &[])
        };
        let quit = |work: &'static str| {
            move |cx: &mut App| {
                let args = (LifecycleConfirmQuitArgs {
                    work: work.to_owned(),
                },);
                Some(client::call(LIFECYCLE_SERVICE_CONFIRM_QUIT, args, cx))
            }
        };
        let act: fn(&mut Self) -> &mut Act = |v| &mut v.act;
        let cancel = |cx: &mut App| Some(client::call(LIFECYCLE_SERVICE_CANCEL_QUIT, [], cx));
        let title = t(
            cx,
            workbench::QUIT_CONFIRM_TITLE,
            &[("app", PRODUCT.into())],
        );
        let message = join_sentences(&message.iter().map(String::as_str).collect::<Vec<_>>());
        let mut view = asks(title, message, label, &self.act, &self.top, cx)
            .ring_close(true)
            .on_confirm(press(act, quit("stop"), cx))
            .on_cancel(press(act, cancel, cx));
        if s.keepable > 0 {
            view = view
                .secondary(t(cx, workbench::QUIT_CONFIRM_KEEP_LABEL, &[]))
                .on_secondary(press(act, quit("keep"), cx));
        }
        view
    }
}

pub(super) struct StopWorkPrompt {
    top: Rc<Cell<bool>>,
    /// Empty: every host.
    host: String,
    live: Option<Summary>,
    act: Act,
}

impl StopWorkPrompt {
    pub(super) fn new(r#ref: String, top: Rc<Cell<bool>>, cx: &mut Context<Self>) -> Self {
        let host = if r#ref == "all" { String::new() } else { r#ref };
        let call = client::call(
            WORK_SERVICE_LIVE,
            (WorkHostArgs { host: host.clone() },),
            cx,
        );
        settle(call, |v: &mut Self| &mut v.act, |v, l| v.live = Some(l), cx);
        Self {
            top,
            host,
            live: None,
            act: Act::default(),
        }
    }
}

impl Render for StopWorkPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.live.as_ref().and_then(|l| {
            l.hosts
                .iter()
                .find(|h| h.host == self.host)
                .map(|h| h.name.clone())
        });
        let title = match name {
            Some(name) if !self.host.is_empty() => t(
                cx,
                workbench::STOP_HOST_CONFIRM_TITLE,
                &[("name", name.into())],
            ),
            _ => t(cx, workbench::STOP_WORK_CONFIRM_TITLE, &[]),
        };
        let counts = self
            .live
            .as_ref()
            .map(|l| [l.agents, l.runs, l.scripts, l.other]);
        let message = counts.map_or_else(String::new, |c| running_work(c, cx));
        let something = counts.is_some_and(|c| c.iter().sum::<i64>() > 0);
        let (stop_host, dismiss_host) = (self.host.clone(), self.host.clone());
        let stop = move |cx: &mut App| {
            let args = (WorkHostArgs {
                host: stop_host.clone(),
            },);
            Some(client::call(WORK_SERVICE_STOP_ALL, args, cx))
        };
        let dismiss = move |cx: &mut App| {
            let args = (WorkHostArgs {
                host: dismiss_host.clone(),
            },);
            Some(client::call(WORK_SERVICE_DISMISS_STOP_ALL, args, cx))
        };
        let label = t(cx, common::ACTION_STOP_ALL_LABEL, &[]);
        let act: fn(&mut Self) -> &mut Act = |v| &mut v.act;
        asks(title, message, label, &self.act, &self.top, cx)
            .disabled(!something)
            .on_confirm(press(act, stop, cx))
            .on_cancel(press(act, dismiss, cx))
    }
}
