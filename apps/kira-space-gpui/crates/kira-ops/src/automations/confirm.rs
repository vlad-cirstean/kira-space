//! Asks before a scheduled run: the resolved run and the secrets the schedule never stores.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Empty, Entity, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div, px,
};
use kira_core::clock::Clock;
use kira_core::shortcuts::ShortcutId;
use kira_core::slices::RoutedPrompt;
use kira_core::text::t;
use kira_core::view::chord::{chorded, in_text_surface};
use kira_core::view::dialog_host::DialogView;
use kira_i18n::format;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge as b;
use kira_wire::scriptruns::{ConfirmArgs, IdArgs, Preview, ScheduleArgs, ScheduleStartArgs};
use kira_wire::scripts::CustomScript;

use super::data::Automations;
use super::dialogs::Dialogs;
use super::flow::{TabKey, Win, open_run};
use super::host::{Slot, close, lost};
use super::params::{Changed, ParamsForm};
use super::preview::run_preview;

const PREVIEW_DELAY: Duration = Duration::from_millis(250);

type Secrets = BTreeMap<String, Vec<String>>;

/// Which run is asked about.
enum Source {
    /// Run now, on the schedule's script.
    Now(String),
    /// A scheduled run that waits.
    Waiting(String),
}

pub(crate) struct ScheduleConfirm {
    win: Win,
    source: Source,
    store: Entity<Automations>,
    /// Hides the window's prompt, or empties its dialog slot.
    hide: Rc<dyn Fn(&mut App)>,
    /// Prompts waiting behind this one.
    more: Rc<Cell<usize>>,
    top: Rc<Cell<bool>>,
    /// Made once the script is known.
    params: Option<(Entity<ParamsForm>, Subscription)>,
    preview: Option<Preview>,
    /// The secrets `preview` was asked with.
    previewed: Option<Secrets>,
    preview_error: Option<String>,
    error: Option<String>,
    accepting: bool,
    declining: bool,
    delay: Debounce<Self>,
    _watch: Subscription,
}

impl DialogView for ScheduleConfirm {
    fn set_top(&mut self, top: bool) {
        self.top.set(top);
    }
}

impl Slot for ScheduleConfirm {
    type Key = String;

    fn wanted(dialogs: &Dialogs) -> Option<String> {
        dialogs.run_now.clone()
    }

    fn clear(dialogs: &mut Dialogs) {
        dialogs.run_now = None;
    }

    fn build(script_id: String, win: &Win, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dialogs = Dialogs::of(&win.key, cx);
        let hide = Rc::new(move |cx: &mut App| close::<Self>(&dialogs, cx));
        Self::new(
            win.clone(),
            Source::Now(script_id),
            hide,
            Rc::default(),
            Rc::new(Cell::new(true)),
            window,
            cx,
        )
    }
}

impl ScheduleConfirm {
    /// The dialog of a waiting run the backend routed to this window.
    pub(crate) fn routed(prompt: RoutedPrompt, window: &mut Window, cx: &mut App) -> AnyView {
        let Some(win) = Win::current(window, cx) else {
            return cx.new(|_| Empty).into();
        };
        cx.new(|cx| {
            let source = Source::Waiting(prompt.prompt.r#ref);
            Self::new(
                win,
                source,
                prompt.hide,
                prompt.more,
                prompt.top,
                window,
                cx,
            )
        })
        .into()
    }

    fn new(
        win: Win,
        source: Source,
        hide: Rc<dyn Fn(&mut App)>,
        more: Rc<Cell<usize>>,
        top: Rc<Cell<bool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = Automations::of(cx);
        let watch = cx.observe(&store, |this, _, cx| {
            this.previewed = None;
            this.resolve(cx);
            cx.notify();
        });
        cx.defer_in(window, |this, _, cx| this.resolve(cx));
        Self {
            win,
            source,
            store,
            hide,
            more,
            top,
            params: None,
            preview: None,
            previewed: None,
            preview_error: None,
            error: None,
            accepting: false,
            declining: false,
            delay: Debounce::new(PREVIEW_DELAY),
            _watch: watch,
        }
    }

    fn script_id(&self, cx: &App) -> Option<String> {
        match &self.source {
            Source::Now(id) => Some(id.clone()),
            Source::Waiting(run_id) => self
                .store
                .read(cx)
                .runs()
                .iter()
                .find(|r| &r.id == run_id)
                .map(|r| r.script_id.clone()),
        }
    }

    fn script(&self, cx: &App) -> Option<CustomScript> {
        let id = self.script_id(cx)?;
        self.store.read(cx).script(&id, cx).cloned()
    }

    fn resolve(&mut self, cx: &mut Context<Self>) {
        if self.params.is_none()
            && let Some(script) = self.script(cx)
        {
            let secrets = script.params.into_iter().filter(|p| p.secret).collect();
            let params =
                cx.new(|_| ParamsForm::new(secrets, script.saved_secrets, BTreeMap::new()));
            let changed = cx.subscribe(&params, |this, _, _: &Changed, cx| {
                this.error = None;
                this.delay.call(cx, Self::ask_preview);
                cx.notify();
            });
            self.params = Some((params, changed));
        }
        self.ask_preview(cx);
    }

    fn secrets(&self, cx: &App) -> Secrets {
        self.params
            .as_ref()
            .map(|(p, _)| p.read(cx).values().clone())
            .unwrap_or_default()
    }

    fn ask_preview(&mut self, cx: &mut Context<Self>) {
        let Some(script_id) = self.script_id(cx) else {
            return;
        };
        let secrets = self.secrets(cx);
        if self.previewed.as_ref() == Some(&secrets) {
            return;
        }
        let args = ScheduleArgs {
            script_id,
            secrets: secrets.clone(),
        };
        let call = client::call(b::SCRIPT_RUNS_SERVICE_SCHEDULE_PREVIEW, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if this.secrets(cx) != secrets {
                    return;
                }
                match result {
                    Ok(preview) => {
                        this.preview = Some(preview);
                        this.preview_error = None;
                    }
                    Err(error) => this.preview_error = Some(error_text(&error)),
                }
                this.previewed = Some(secrets);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn can_run(&self, cx: &App) -> bool {
        !self.accepting
            && self.preview_error.is_none()
            && self.previewed.as_ref() == Some(&self.secrets(cx))
            && self
                .preview
                .as_ref()
                .is_some_and(|p| p.missing.is_empty() && p.blocker.is_empty())
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        if !self.can_run(cx) {
            return;
        }
        let Some(script) = self.script(cx) else {
            return;
        };
        let hash = self
            .preview
            .as_ref()
            .map(|p| p.hash.clone())
            .unwrap_or_default();
        let secrets = self.secrets(cx);
        let call = match &self.source {
            Source::Waiting(run_id) => client::call(
                b::SCRIPT_RUNS_SERVICE_CONFIRM_ACCEPT,
                (ConfirmArgs {
                    run_id: run_id.clone(),
                    hash,
                    secrets,
                },),
                cx,
            ),
            Source::Now(script_id) => client::call(
                b::SCRIPT_RUNS_SERVICE_RUN_SCHEDULE_NOW,
                (ScheduleStartArgs {
                    script_id: script_id.clone(),
                    secrets,
                    hash,
                },),
                cx,
            ),
        };
        self.accepting = true;
        self.error = None;
        cx.notify();
        // Held until the answer: closing the dialog must not lose what follows.
        let held = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = call.wait().await;
            held.update(cx, |this, cx| {
                this.accepting = false;
                match result {
                    Ok(started) => {
                        let schedule = script.schedule.unwrap_or_default();
                        let key = TabKey {
                            script_id: script.id,
                            task_id: schedule.task_id,
                            branch_id: schedule.branch_id,
                        };
                        open_run(&this.win, &key, &started.run_id, &script.name, cx);
                        (this.hide)(cx);
                    }
                    Err(error) => {
                        this.error = Some(error_text(&error));
                        if let Source::Now(script_id) = &this.source
                            && Dialogs::of(&this.win.key, cx).read(cx).run_now.as_ref()
                                != Some(script_id)
                        {
                            lost(error_text(&error), cx);
                        }
                        this.previewed = None;
                        this.ask_preview(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Not now": declines a waiting run; a Run now only closes.
    fn decline(&mut self, cx: &mut Context<Self>) {
        let Source::Waiting(run_id) = &self.source else {
            (self.hide)(cx);
            return;
        };
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_CONFIRM_DECLINE,
            (IdArgs { id: run_id.clone() },),
            cx,
        );
        self.declining = true;
        self.error = None;
        cx.notify();
        // Held until the answer: closing the dialog must not lose what follows.
        let held = cx.entity();
        cx.spawn(async move |_, cx| {
            let result = call.wait().await;
            held.update(cx, |this, cx| {
                this.declining = false;
                match result {
                    Ok(()) => (this.hide)(cx),
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn due(&self, script: Option<&CustomScript>, cx: &App) -> String {
        let waiting = match &self.source {
            Source::Now(_) => None,
            Source::Waiting(run_id) => self.store.read(cx).runs().iter().find(|r| &r.id == run_id),
        };
        let zone = script
            .and_then(|s| s.schedule.as_ref())
            .map_or("UTC", |s| s.timezone.as_str());
        let clock = waiting
            .and_then(|run| format::zoned_weekday_clock(Clock::locale(cx), run.created_at, zone));
        match clock {
            Some(full) => {
                let time = full.split_once(' ').map_or(full.as_str(), |(_, rest)| rest);
                t(
                    cx,
                    msg::SCHEDULE_DUE_STATUS,
                    &[("time", time.to_owned().into())],
                )
            }
            None => t(cx, common::NOW_STATUS, &[]),
        }
    }

    fn body(&self, script: Option<&CustomScript>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(script) = script else {
            return vec![
                alert(AlertVariant::Error)
                    .child(text(t(cx, msg::SCRIPT_GONE_ERROR, &[])))
                    .into_any_element(),
            ];
        };
        let mut out = Vec::new();
        let preview = self.preview.as_ref();
        if let Some(ade) = preview.and_then(|p| p.ade.as_ref())
            && !ade.task_id.is_empty()
        {
            let words = if ade.branch_label.is_empty() {
                let task = [("task", ade.task_title.clone().into())];
                t(cx, msg::RUN_TASK_ONLY_LABEL, &task)
            } else {
                t(
                    cx,
                    msg::RUN_TASK_ON_BRANCH_LABEL,
                    &[
                        ("task", ade.task_title.clone().into()),
                        ("branch", ade.branch_label.clone().into()),
                    ],
                )
            };
            out.push(mark("schedule-confirm-ade", div().child(text(words))).into_any_element());
        }
        if script.kind == "smart"
            && let Some(preview) = preview
        {
            let words: String = preview
                .prompt
                .iter()
                .map(|p| {
                    if p.var.is_empty() {
                        p.text.as_str()
                    } else {
                        p.value.as_str()
                    }
                })
                .collect();
            out.push(
                mark(
                    "schedule-confirm-prompt",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(lengths::S_1))
                        .child(text(t(cx, common::PROMPT_LABEL, &[])))
                        .child(text(words))
                        .child(
                            div()
                                .text_color(colours::FG_MUTED.hsla())
                                .child(text(preview.suffix.clone())),
                        ),
                )
                .into_any_element(),
            );
        }
        if let Some((params, _)) = &self.params
            && !params.read(cx).is_empty()
        {
            out.push(params.clone().into_any_element());
        }
        let error_line = |id: &'static str, words: String| {
            mark(
                id,
                div().text_color(colours::ERROR.hsla()).child(text(words)),
            )
            .into_any_element()
        };
        if let Some(error) = &self.preview_error {
            out.push(error_line("schedule-confirm-preview-error", error.clone()));
        } else if let Some(preview) = preview {
            let agent = self.store.read(cx).agent_label(cx);
            out.push(run_preview(preview, agent, cx));
        }
        if let Some(preview) = preview {
            if !preview.missing.is_empty() {
                let names = preview.missing.join(", ");
                let words = t(cx, msg::RUN_FILL_IN_ERROR, &[("names", names.into())]);
                out.push(error_line("schedule-confirm-missing", words));
            }
            if !preview.blocker.is_empty() {
                out.push(error_line(
                    "schedule-confirm-blocker",
                    preview.blocker.clone(),
                ));
            }
        }
        if let Some(error) = &self.error {
            out.push(
                mark(
                    "schedule-confirm-error",
                    alert(AlertVariant::Error).child(text(error.clone())),
                )
                .into_any_element(),
            );
        }
        out
    }
}

impl Render for ScheduleConfirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let script = self.script(cx);
        let title = match &script {
            Some(s) => t(
                cx,
                msg::DIALOG_SCHEDULE_CONFIRM_TITLE,
                &[("name", s.name.clone().into())],
            ),
            None => t(cx, msg::DIALOG_SCHEDULE_CONFIRM_UNTITLED_CONFIRM_TITLE, &[]),
        };
        let mut due = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .text_color(colours::FG_MUTED.hsla());
        if script.as_ref().is_some_and(|s| s.kind == "smart") {
            due = due.child(mark("script-ai-badge", icon("sparkle").size(12.0)));
        }
        let due = due.child(mark(
            "schedule-confirm-due",
            div().child(text(self.due(script.as_ref(), cx))),
        ));
        let body = self.body(script.as_ref(), cx);
        let dirty = self
            .params
            .as_ref()
            .is_some_and(|(p, _)| p.read(cx).dirty());
        let mac = cfg!(target_os = "macos");
        let chord = |id: ShortcutId| id.binding().chord_for(mac).text(mac);
        let hide = self.hide.clone();
        let mut surface = dialog(
            "schedule-confirm",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("schedule-confirm-close")
        .size(DialogSize::Lg)
        .prompt(true)
        .dirty(dirty)
        .top(self.top.get())
        .on_close(move |_, cx| hide(cx))
        .body(due);
        for child in body {
            surface = surface.body(child);
        }
        let more = self.more.get();
        if more > 0 {
            let words = t(cx, common::MORE_WAITING_STATUS, &[("count", more.into())]);
            surface = surface.footer(mark(
                "schedule-confirm-more",
                div().flex_1().min_w_0().child(text(words)),
            ));
        }
        if matches!(self.source, Source::Waiting(_)) {
            let weak = cx.weak_entity();
            surface = surface.footer(
                action_button("schedule-confirm-decline")
                    .label(t(cx, common::ACTION_NOT_NOW_LABEL, &[]))
                    .shortcut(chord(ShortcutId::PromptDeny))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .pending(self.declining)
                    .on_press(move |_, cx| {
                        weak.update(cx, |this, cx| this.decline(cx)).ok();
                    }),
            );
        }
        let weak = cx.weak_entity();
        surface = surface.footer(
            action_button("schedule-confirm-run")
                .label(t(cx, common::ACTION_RUN_LABEL, &[]))
                .shortcut(chord(ShortcutId::FormSubmit))
                .variant(ButtonVariant::DialogApprove)
                .size(ButtonSize::KiraLg)
                .disabled(!self.can_run(cx))
                .pending(self.accepting)
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| this.run(cx)).ok();
                }),
        );
        let weak = cx.weak_entity();
        chorded(div().absolute().inset_0(), move |approve, window, cx| {
            // The deny chord deletes a word in a typed value.
            if !approve && in_text_surface(window) {
                return;
            }
            weak.update(cx, |this, cx| {
                if approve {
                    this.run(cx);
                } else {
                    this.decline(cx);
                }
            })
            .ok();
        })
        .child(surface)
    }
}
