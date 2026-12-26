//! The proof window: one closed proof, its steps as tabs, and whether it changed since.

mod page;
#[cfg(test)]
pub(crate) use page::table;
mod saved;
mod shot;
mod step;

use kira_query::error::{error_text, has_code};
use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, canvas, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::{Question, Run};
use kira_core::layout::LayoutStore;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_core::view::confirm::ask;
use kira_core::view::hue::task_face;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::task_bar::task_bar;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{CallError, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_query::{client, hub};
use kira_ui::ScrollThumbs as _;
use kira_ui::column;
use kira_ui::controls::muted_sm;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, DATA_FONT, action_button, alert};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::scale::{BODY_LINE, PREVIEW_BOX_H};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{Ground, IconSize, Space, pane_root};
use kira_ui::{mark, selectable, text};
use kira_wire::adewire::Board;
use kira_wire::bridge::{
    ADE_TASK_SERVICE_BOARD, PROOF_SERVICE_DELETE, PROOF_SERVICE_OPEN_FOLDER,
    PROOF_SERVICE_REVEAL_FOLDER, PROOF_SERVICE_SESSION, PROOF_SERVICE_WINDOW_TARGET,
    ProofSessionArgs, ProofWindowKeyArgs,
};
use kira_wire::channels::PROOF_CHANGED;
use kira_wire::proof::Detail;

use crate::view::say;
use saved::ViewStates;
use shot::{ShotRun, Source};
use step::StepView;

pub(crate) fn window_content(win: &SliceWindow, cx: &mut App) -> AnyView {
    let (key, layout) = (win.key.clone(), win.stores.layout.clone());
    cx.new(|cx| ProofWindow::new(key, layout, cx)).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stale {
    Changed,
    Removed,
}

impl Stale {
    fn words(self) -> (&'static str, Message) {
        match self {
            Self::Changed => ("changed", studio::PROOF_STALE_CHANGED_STATUS),
            Self::Removed => ("removed", studio::PROOF_STALE_REMOVED_STATUS),
        }
    }
}

struct ProofWindow {
    /// `None` until the backend says which proof this window shows.
    target: Option<Option<String>>,
    session: Option<Result<Detail, CallError>>,
    /// The chosen step's number; `None` follows the first.
    chosen: Option<i64>,
    step: Option<(i64, i64, Entity<StepView>)>,
    /// The saved views of the shown revision.
    states: Option<(i64, Entity<ViewStates>)>,
    layout: Entity<LayoutStore>,
    stale: Option<Stale>,
    action: AsyncAction,
    /// Names and colours the proof's task.
    board: Option<Query<Board>>,
    shot: Entity<ShotRun>,
    /// The pane as last laid out; a screenshot is as large.
    pane: Rc<Cell<Bounds<Pixels>>>,
    /// A change told while a screenshot ran, to read once it ends.
    missed: bool,
    _shot: Subscription,
    _changed: Subscription,
    _board: Option<Subscription>,
}

impl ProofWindow {
    fn new(window_key: String, layout: Entity<LayoutStore>, cx: &mut Context<Self>) -> Self {
        let call = client::call(
            PROOF_SERVICE_WINDOW_TARGET,
            (ProofWindowKeyArgs { key: window_key },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let target = call.wait().await.ok().and_then(|t| t.session_id);
            this.update(cx, |this, cx| this.show(target, cx)).ok();
        })
        .detach();
        let me = cx.weak_entity();
        let changed = hub::subscribe(PROOF_CHANGED, cx, move |push, cx| {
            let Ok(event) = push.payload else {
                return;
            };
            me.update(cx, |this, cx| this.changed(&event.session_id, cx))
                .ok();
        });
        let board = Key::new(ADE_TASK_SERVICE_BOARD, &[])
            .ok()
            .map(|key: Key<_, Board>| Query::new(&key, Keep::Idle, cx));
        let observed = board.as_ref().map(|board| board.observe(cx));
        let shot = cx.new(ShotRun::new);
        let ran = cx.observe(&shot, |this, shot, cx| {
            if this.missed && !shot.read(cx).running() {
                this.missed = false;
                this.changed("", cx);
            }
            cx.notify();
        });
        Self {
            shot,
            pane: Rc::default(),
            missed: false,
            _shot: ran,
            board,
            _board: observed,
            target: None,
            session: None,
            chosen: None,
            step: None,
            states: None,
            layout,
            stale: None,
            action: AsyncAction::default(),
            _changed: changed,
        }
    }

    fn id(&self) -> Option<&str> {
        self.target.as_ref()?.as_deref()
    }

    fn show(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        self.target = Some(target);
        self.load(cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id() else {
            return;
        };
        let args = ProofSessionArgs {
            session_id: id.to_owned(),
        };
        let call = client::call(PROOF_SERVICE_SESSION, (args,), cx);
        cx.spawn(async move |this, cx| {
            let session = call.wait().await;
            this.update(cx, |this, cx| {
                this.session = Some(session);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn detail(&self) -> Option<&Detail> {
        self.session.as_ref()?.as_ref().ok()
    }

    /// Rereads the proof without showing it, to mark the window stale.
    fn changed(&mut self, session: &str, cx: &mut Context<Self>) {
        let Some(id) = self.id().map(str::to_owned) else {
            return;
        };
        if !session.is_empty() && session != id {
            return;
        }
        if self.shot.read(cx).running() {
            self.missed = true;
            return;
        }
        let args = ProofSessionArgs { session_id: id };
        let call = client::call(PROOF_SERVICE_SESSION, (args,), cx);
        cx.spawn(async move |this, cx| {
            let latest = call.wait().await;
            this.update(cx, |this, cx| {
                let shown = this.detail().map(|d| d.version.clone());
                this.stale = match latest {
                    Err(error) if has_code(&error, "E_NOT_FOUND") => Some(Stale::Removed),
                    Ok(latest) if shown.is_some_and(|v| v != latest.version) => {
                        Some(Stale::Changed)
                    }
                    Ok(_) => None,
                    Err(_) => return,
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.stale = None;
        self.step = None;
        self.states = None;
        self.load(cx);
        cx.notify();
    }

    fn open_folder(&mut self, reveal: bool, cx: &mut Context<Self>) {
        let Some(id) = self.id() else {
            return;
        };
        let method = if reveal {
            PROOF_SERVICE_REVEAL_FOLDER
        } else {
            PROOF_SERVICE_OPEN_FOLDER
        };
        let args = ProofSessionArgs {
            session_id: id.to_owned(),
        };
        let call = client::call(method, (args,), cx);
        self.action.run(
            cx,
            |this| &mut this.action,
            move |_| call.wait(),
            |(), _, _| {},
        );
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(name)) = (
            self.id().map(str::to_owned),
            self.detail().map(|d| d.name.clone()),
        ) else {
            return;
        };
        let run: Run = Box::new(move |cx| {
            let args = ProofSessionArgs { session_id: id };
            let call = client::call(PROOF_SERVICE_DELETE, (args,), cx);
            cx.spawn(async move |_| call.wait().await.map_err(|e| error_text(&e)))
        });
        let question = Question {
            run: Some(run),
            ..Question::delete(
                t(cx, studio::PROOF_DELETE_TITLE, &[]),
                t(cx, studio::PROOF_DELETE_BODY, &[("name", name.into())]),
                cx,
            )
        };
        ask(question, window.window_handle().window_id(), cx, |_| {});
    }

    fn header(&self, detail: Option<&Detail>, cx: &mut Context<Self>) -> AnyElement {
        let face = detail.and_then(|detail| {
            let board = self.board.as_ref()?.state(cx).data?;
            task_face(board, &detail.task_id, "")
        });
        let (task, hue) =
            face.map_or_else(|| (String::new(), None), |(title, hue)| (title, Some(hue)));
        let bar = task_bar(
            "proof-header",
            "proof-title",
            say(studio::PROOF_KIND_LABEL, cx),
            "beaker",
            detail.map(|d| d.name.clone()).unwrap_or_default(),
        )
        .hue(hue)
        .loading(self.session.is_none() && self.target != Some(None));
        let Some(detail) = detail else {
            return bar.into_any_element();
        };
        let fact = |words: String| muted_sm(words).flex_none();
        let clipped = |words: String| muted_sm(words).min_w_0().truncate();
        let date =
            kira_i18n::format::date_time(Clock::locale(cx), detail.closed_at, &Clock::zone(cx));
        let steps = t(
            cx,
            studio::PROOF_SESSION_STEPS_LABEL,
            &[("count", Arg::from(detail.current.steps.len() as i64))],
        );
        let button = |testid: &'static str, glyph: &'static str, tip| {
            action_button(testid)
                .icon(glyph)
                .icon_size(f32::from(IconSize::Md.px()))
                .variant(ButtonVariant::Title)
                .size(ButtonSize::Title)
                .tooltip(tooltip_card(say(tip, cx)))
        };
        let view = cx.entity().downgrade();
        let (open, reveal, delete) = (view.clone(), view.clone(), view);
        let me = cx.entity().downgrade();
        let read = move |cx: &mut App| me.upgrade()?.read(cx).source(cx);
        let tabs = !detail.current.steps.is_empty();
        let shot = ShotRun::button(&self.shot, tabs, read, cx);
        bar.when(!task.is_empty(), |bar| {
            bar.meta(mark("proof-task", clipped(task)))
        })
        .meta(mark("proof-steps", fact(steps)))
        .when_some(date, |bar, date| bar.meta(fact(date)))
        .meta(mark(
            "proof-path",
            clipped(format!("proofs/{}", detail.slug)).font_family(DATA_FONT),
        ))
        .action(shot)
        .action(
            button(
                "proof-folder-open",
                "folder-opened",
                studio::PROOF_FOLDER_OPEN_LABEL,
            )
            .on_press(move |_, cx| {
                open.update(cx, |this, cx| this.open_folder(false, cx)).ok();
            }),
        )
        .action(
            button(
                "proof-folder-reveal",
                "folder",
                studio::PROOF_FOLDER_REVEAL_LABEL,
            )
            .on_press(move |_, cx| {
                reveal
                    .update(cx, |this, cx| this.open_folder(true, cx))
                    .ok();
            }),
        )
        .action(
            button("proof-delete", "trash", studio::PROOF_DELETE_TOOLTIP).on_press(
                move |window, cx| {
                    delete
                        .update(cx, |this, cx| this.ask_delete(window, cx))
                        .ok();
                },
            ),
        )
        .into_any_element()
    }

    /// What a screenshot started now draws.
    fn source(&self, cx: &App) -> Option<Source> {
        let detail = self.detail()?.clone();
        let (_, states) = self.states.as_ref()?;
        let (_, active, view) = self.step.as_ref()?;
        Some(Source {
            detail,
            pane: self.pane.get(),
            active: *active,
            stale: self.stale.map(|stale| say(stale.words().1, cx).to_string()),
            states: states.clone(),
            view: view.clone(),
            layout: self.layout.clone(),
        })
    }

    fn stale_strip(&self, stale: Stale, cx: &mut Context<Self>) -> AnyElement {
        let (state, message) = stale.words();
        let mut strip = alert(AlertVariant::Warn)
            .strip(true)
            .child(text(say(message, cx)));
        if stale == Stale::Changed {
            let view = cx.entity().downgrade();
            strip = strip.child(
                action_button("proof-stale-reload")
                    .label(say(common::ACTION_REFRESH_LABEL, cx))
                    .variant(ButtonVariant::DialogPrimary)
                    .disabled(self.shot.read(cx).running())
                    .on_press(move |_, cx| {
                        view.update(cx, Self::reload).ok();
                    }),
            );
        }
        mark("proof-stale", strip)
            .data("stale", state)
            .into_any_element()
    }

    fn centre(
        &mut self,
        detail: Option<&Detail>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = column(Space::S0).flex_1().min_h_0();
        if let Some(strip) = ShotRun::strip(&self.shot, cx) {
            column = column.child(strip);
        }
        if let Some(stale) = self.stale {
            column = column.child(self.stale_strip(stale, cx));
        }
        let Some(detail) = detail else {
            let empty = self.target.as_ref().is_some_and(Option::is_none);
            let error = self
                .session
                .as_ref()
                .and_then(|s| s.as_ref().err().cloned());
            let shown = match error {
                Some(error) => {
                    let view = cx.entity();
                    let failed = query_failed(&error, move |_, cx| {
                        view.update(cx, |this, cx| {
                            this.session = None;
                            this.load(cx);
                            cx.notify();
                        });
                    });
                    query_state(QueryVariant::Pane, failed, cx).element()
                }
                None if empty => {
                    let state = QueryState::Empty {
                        glyph: "checklist",
                        title: say(studio::PROOF_SESSION_EMPTY_EMPTY_HINT, cx),
                        hint: None,
                        testid: "proof-empty",
                    };
                    query_state(QueryVariant::Pane, state, cx).element()
                }
                None => query_state(QueryVariant::Pane, QueryState::Loading, cx).element(),
            };
            let column = column.child(shown).bg(colours::BG.hsla());
            return framed(mark("proof-centre", column.radius().overflow_hidden()));
        };
        if !detail.summary.is_empty() {
            let summary = div()
                .id("proof-summary-scroll")
                .max_h(px(PREVIEW_BOX_H))
                .flex_none()
                .overflow_y_scroll()
                .pad_x(Space::S5)
                .pad_y(Space::S4)
                .child(selectable("proof-summary-text", detail.summary.clone()))
                .thumbs();
            column = column.child(mark("proof-summary", summary));
        }
        let steps = &detail.current.steps;
        let active = self
            .chosen
            .and_then(|n| steps.iter().find(|s| s.ordinal == n))
            .or_else(|| steps.first());
        let specs = steps
            .iter()
            .map(|s| {
                let label = format!("#{} {}", s.ordinal, s.description);
                TabSpec::new(s.ordinal.to_string(), label)
                    .testid("tab")
                    .icon(step::step_icon(&s.view))
            })
            .collect();
        let selected = active.map(|s| s.ordinal.to_string()).unwrap_or_default();
        let view = cx.entity().downgrade();
        let strip = tabs("proof-step-tabs", specs, selected)
            .chips()
            .on_select(move |id, _, cx| {
                let chosen = id.parse().ok();
                view.update(cx, |this, cx| {
                    this.chosen = chosen;
                    cx.notify();
                })
                .ok();
            });
        column = column.child(mark("proof-tabs", div().flex_none().child(strip)));
        if let Some(active) = active {
            let (rev, ordinal) = (detail.current.rev, active.ordinal);
            if self
                .step
                .as_ref()
                .is_none_or(|(r, o, _)| (*r, *o) != (rev, ordinal))
            {
                let session = detail.id.clone();
                let states = match &self.states {
                    Some((of, states)) if *of == rev => states.clone(),
                    _ => ViewStates::load(&session, rev, cx),
                };
                self.states = Some((rev, states.clone()));
                let layout = self.layout.clone();
                let step =
                    cx.new(|cx| StepView::new(&session, rev, ordinal, states, layout, window, cx));
                self.step = Some((rev, ordinal, step));
            }
            if let Some((_, _, step)) = &self.step {
                let body = div().flex_1().min_h_0().child(step.clone());
                column = column.child(mark("proof-body", body));
            }
        }
        let pane = self.pane.clone();
        let measure = canvas(move |bounds, _, _| pane.set(bounds), |_, _, _, _| {})
            .absolute()
            .size_full();
        framed(mark(
            "proof-centre",
            column
                .relative()
                .child(measure)
                .radius()
                .overflow_hidden()
                .bg(colours::BG.hsla()),
        ))
    }
}

/// The window body: a rounded pane in a chrome gutter.
fn framed(pane: impl IntoElement) -> AnyElement {
    pane_root(Ground::Chrome)
        .flex_1()
        .min_h_0()
        .pad_x(Space::S3)
        .pb(Space::S1.px())
        .child(pane)
        .into_any_element()
}

impl Render for ProofWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let detail = self.detail().cloned();
        let header = self.header(detail.as_ref(), cx);
        let centre = self.centre(detail.as_ref(), window, cx);
        let column = column(Space::S0)
            .size_full()
            .line_height(gpui::relative(BODY_LINE))
            .bg(colours::BG_CHROME.hsla())
            .child(header)
            .child(centre);
        mark("proof-window", column)
    }
}
