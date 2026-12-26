//! A stored secret shown or copied behind the OS gate. The gate is one call that may answer
//! "confirmation-required"; the values it shows belong to their view, each under its own key, and
//! drop after a grace period.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::{App, Context, Task, Window, WindowId};
use kira_query::client::{Call, CallError};
use kira_query::error::error_text;
use kira_wire::bridge::KeptReveal;
use kira_wire::environments::RevealResult;
use serde::de::DeserializeOwned;

use super::confirm::ask_either;
use super::dialog_host::run_later;
use crate::dialogs::confirm::Question;
use crate::timer::Debounce;
use crate::work::git_credential::Secret;

/// How long a shown value stays. Mirrors `localauth.GraceWindow`.
pub const GRACE: Duration = Duration::from_secs(5 * 60);
/// The grace of a kept variable.
pub const KEPT_GRACE: Duration = Duration::from_secs(60);

/// What one call of the gate answered.
pub struct Answer {
    outcome: String,
    value: Option<Secret>,
    error: Option<String>,
}

impl Answer {
    pub fn new(outcome: String, value: Option<String>, error: Option<String>) -> Self {
        Self {
            outcome,
            value: value.map(Secret::from),
            error,
        }
    }
}

impl From<RevealResult> for Answer {
    fn from(r: RevealResult) -> Self {
        Self::new(r.outcome, r.value, r.error)
    }
}

impl From<KeptReveal> for Answer {
    fn from(r: KeptReveal) -> Self {
        Self::new(r.outcome, r.value, r.error)
    }
}

pub type Reply = Task<Result<Answer, CallError>>;

/// The reply of a bridge call whose result is an [`Answer`].
pub fn reply<T: DeserializeOwned + Into<Answer> + 'static>(call: Call<T>, cx: &App) -> Reply {
    cx.spawn(async move |_| call.wait().await.map(Into::into))
}

/// How to reveal one secret: the call, what to ask when it wants a yes, and the text of a failure
/// that brings none.
pub struct Ask {
    call: Rc<dyn Fn(bool, &mut App) -> Reply>,
    question: Question,
    failed: String,
}

impl Ask {
    /// `call` takes whether the user already said yes.
    pub fn new(
        question: Question,
        failed: String,
        call: impl Fn(bool, &mut App) -> Reply + 'static,
    ) -> Self {
        Self {
            call: Rc::new(call),
            question,
            failed,
        }
    }
}

pub enum Outcome {
    /// `None` when the answer carries no value.
    Shown(Option<Secret>),
    Cancelled,
    Failed(String),
}

type Done = Box<dyn FnOnce(Outcome, &mut App)>;

struct Gate {
    call: Rc<dyn Fn(bool, &mut App) -> Reply>,
    /// Taken once: a confirmed call never asks again.
    question: Option<Question>,
    failed: String,
    window: WindowId,
    wanted: Box<dyn Fn(&App) -> bool>,
    done: Done,
}

/// The gate alone, for a use that keeps nothing: call, ask when told to, call again. `wanted` is
/// read after each answer and after the question; once it says no, nothing else happens.
pub fn gate(
    ask: Ask,
    window: WindowId,
    cx: &mut App,
    wanted: impl Fn(&App) -> bool + 'static,
    done: impl FnOnce(Outcome, &mut App) + 'static,
) {
    let gate = Gate {
        call: ask.call,
        question: Some(ask.question),
        failed: ask.failed,
        window,
        wanted: Box::new(wanted),
        done: Box::new(done),
    };
    gate.call(false, cx);
}

impl Gate {
    fn call(self, confirmed: bool, cx: &mut App) {
        let reply = (self.call)(confirmed, cx);
        cx.spawn(async move |cx| {
            let answer = reply.await;
            cx.update(|cx| self.answered(answer, cx));
        })
        .detach();
    }

    fn answered(self, answer: Result<Answer, CallError>, cx: &mut App) {
        if !(self.wanted)(cx) {
            return;
        }
        let outcome = match answer {
            Err(error) => Outcome::Failed(error_text(&error)),
            Ok(answer) => match answer.outcome.as_str() {
                "revealed" => Outcome::Shown(answer.value),
                "cancelled" => Outcome::Cancelled,
                "confirmation-required" if self.question.is_some() => return self.confirm(cx),
                _ => Outcome::Failed(answer.error.unwrap_or(self.failed)),
            },
        };
        (self.done)(outcome, cx);
    }

    fn confirm(mut self, cx: &mut App) {
        let Some(question) = self.question.take() else {
            return;
        };
        let window = self.window;
        // Held here too, for a window that can show no question.
        let gate = Rc::new(std::cell::Cell::new(Some(self)));
        let answered = gate.clone();
        let asked = ask_either(question, window, cx, move |agreed, cx| {
            let Some(gate) = answered.take() else {
                return;
            };
            if !(gate.wanted)(cx) {
                return;
            }
            if agreed {
                gate.call(true, cx);
            } else {
                (gate.done)(Outcome::Cancelled, cx);
            }
        });
        if !asked && let Some(gate) = gate.take() {
            (gate.done)(Outcome::Cancelled, cx);
        }
    }
}

/// A view that reveals: it holds the values and shows the failures.
pub trait Reveals: Sized + 'static {
    type Key: Clone + Eq + Hash + 'static;

    fn revealed(&mut self) -> &mut Revealed<Self>;

    fn ask(&self, key: &Self::Key, cx: &App) -> Ask;

    fn failed(&mut self, key: &Self::Key, message: String);

    /// A value landed under `key`.
    fn shown(&mut self, _key: &Self::Key, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// The grace of `key` ended; its value is already gone.
    fn expired(&mut self, _key: &Self::Key, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// The reveal of `key` is over, however it ended.
    fn settled(&mut self, _key: &Self::Key, _window: &mut Window, _cx: &mut Context<Self>) {}
}

struct Held<V: 'static> {
    value: Secret,
    /// Shown once, then hidden again: a second look needs no new gate.
    masked: bool,
    _expiry: Debounce<V>,
}

/// The revealed secrets of one view. A value stays for the grace, never in a query cache.
pub struct Revealed<V: Reveals> {
    grace: Duration,
    /// The reveal under way per key. Its answer counts only while the ticket is still here, so
    /// forgetting a key drops a late answer too.
    pending: HashMap<V::Key, Rc<()>>,
    held: HashMap<V::Key, Held<V>>,
}

impl<V: Reveals> Revealed<V> {
    pub fn new(grace: Duration) -> Self {
        Self {
            grace,
            pending: HashMap::new(),
            held: HashMap::new(),
        }
    }

    /// The value, also while masked.
    pub fn get(&self, key: &V::Key) -> Option<&str> {
        self.held.get(key).map(|held| held.value.expose())
    }

    pub fn is_visible(&self, key: &V::Key) -> bool {
        self.held.get(key).is_some_and(|held| !held.masked)
    }

    /// Until the last answer, the question included.
    pub fn is_pending(&self, key: &V::Key) -> bool {
        self.pending.contains_key(key)
    }

    /// Flips a held value; `false` when nothing is held.
    pub fn toggle_mask(&mut self, key: &V::Key) -> bool {
        let Some(held) = self.held.get_mut(key) else {
            return false;
        };
        held.masked = !held.masked;
        true
    }

    /// Moves the text out; the key stays shown, its grace running.
    pub fn take(&mut self, key: &V::Key) -> Option<Secret> {
        self.held
            .get_mut(key)
            .map(|held| std::mem::take(&mut held.value))
    }

    pub fn forget(&mut self, key: &V::Key) {
        self.pending.remove(key);
        self.held.remove(key);
    }

    pub fn forget_where(&mut self, matches: impl Fn(&V::Key) -> bool) {
        self.pending.retain(|key, _| !matches(key));
        self.held.retain(|key, _| !matches(key));
    }

    pub fn forget_all(&mut self) {
        self.pending.clear();
        self.held.clear();
    }

    fn issue(&mut self, key: V::Key) -> Weak<()> {
        let ticket = Rc::new(());
        let weak = Rc::downgrade(&ticket);
        self.pending.insert(key, ticket);
        weak
    }
}

/// Runs the gate for `key` and keeps what it shows. A newer reveal of the key, a `forget` or a
/// gone view drops the answer.
pub fn reveal<V: Reveals>(view: &mut V, key: V::Key, window: &mut Window, cx: &mut Context<V>) {
    let ask = view.ask(&key, cx);
    let ticket = view.revealed().issue(key.clone());
    let handle = window.window_handle();
    let owner = cx.weak_entity();
    let live = ticket.clone();
    let alive = owner.clone();
    gate(
        ask,
        handle.window_id(),
        cx,
        move |_| alive.upgrade().is_some() && live.strong_count() > 0,
        move |outcome, cx| {
            run_later(owner, handle, cx, move |view, window, cx| {
                if ticket.strong_count() > 0 {
                    land(view, key, outcome, window, cx);
                }
            });
        },
    );
    cx.notify();
}

fn land<V: Reveals>(
    view: &mut V,
    key: V::Key,
    outcome: Outcome,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    view.revealed().pending.remove(&key);
    match outcome {
        Outcome::Shown(Some(value)) => {
            keep(view, key.clone(), value, window, cx);
            view.shown(&key, window, cx);
        }
        Outcome::Shown(None) | Outcome::Cancelled => {}
        Outcome::Failed(message) => view.failed(&key, message),
    }
    view.settled(&key, window, cx);
    cx.notify();
}

fn keep<V: Reveals>(
    view: &mut V,
    key: V::Key,
    value: Secret,
    window: &Window,
    cx: &mut Context<V>,
) {
    let mut expiry = Debounce::new(view.revealed().grace);
    let handle = window.window_handle();
    let expired = key.clone();
    expiry.call(cx, move |view: &mut V, cx| {
        // Forgotten first: a window that is gone by now never keeps the value.
        view.revealed().forget(&expired);
        cx.notify();
        run_later(cx.weak_entity(), handle, cx, move |view, window, cx| {
            view.expired(&expired, window, cx);
        });
    });
    view.revealed().held.insert(
        key,
        Held {
            value,
            masked: false,
            _expiry: expiry,
        },
    );
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use async_channel::Sender;
    use gpui::{AppContext as _, Empty, Entity, TestAppContext, WindowHandle};

    use super::*;
    use crate::persisted::{MemoryStorage, Persisted};
    use crate::view::overlays::{OverlayRegistry, WindowOverlays};

    type Calls = Rc<RefCell<Vec<(bool, Sender<Answer>)>>>;

    struct Screen {
        revealed: Revealed<Self>,
        calls: Calls,
        shown: usize,
        expired: usize,
        failed: usize,
    }

    impl Reveals for Screen {
        type Key = &'static str;

        fn revealed(&mut self) -> &mut Revealed<Self> {
            &mut self.revealed
        }

        fn ask(&self, _: &&'static str, _: &App) -> Ask {
            let calls = self.calls.clone();
            let question = Question {
                title: "t".into(),
                message: "m".into(),
                confirm_label: "ok".into(),
                tone: crate::dialogs::confirm::Tone::Primary,
                secondary_label: String::new(),
                run: None,
            };
            Ask::new(question, "no".into(), move |confirmed, cx| {
                let (send, answer) = async_channel::bounded(1);
                calls.borrow_mut().push((confirmed, send));
                cx.spawn(async move |_| Ok(answer.recv().await.expect("answered")))
            })
        }

        fn failed(&mut self, _: &&'static str, _: String) {
            self.failed += 1;
        }

        fn shown(&mut self, _: &&'static str, _: &mut Window, _: &mut Context<Self>) {
            self.shown += 1;
        }

        fn expired(&mut self, _: &&'static str, _: &mut Window, _: &mut Context<Self>) {
            self.expired += 1;
        }
    }

    struct Rig {
        screen: Entity<Screen>,
        window: WindowHandle<Empty>,
        calls: Calls,
        overlays: WindowOverlays,
    }

    fn rig(cx: &mut TestAppContext) -> Rig {
        cx.update(|cx| {
            OverlayRegistry::install(cx);
            cx.set_global(Persisted(Rc::new(MemoryStorage::new(Default::default()))));
        });
        let window = cx.add_window(|_, _| Empty);
        let overlays = cx.update(WindowOverlays::new);
        cx.update(|cx| OverlayRegistry::register(window.window_id(), overlays.clone(), cx));
        let calls = Calls::default();
        let kept = calls.clone();
        let screen = cx.new(|_| Screen {
            revealed: Revealed::new(GRACE),
            calls: kept,
            shown: 0,
            expired: 0,
            failed: 0,
        });
        Rig {
            screen,
            window,
            calls,
            overlays,
        }
    }

    impl Rig {
        fn reveal(&self, cx: &mut TestAppContext) {
            self.window
                .update(cx, |_, window, cx| {
                    self.screen
                        .update(cx, |screen, cx| reveal(screen, "k", window, cx));
                })
                .expect("window");
            cx.run_until_parked();
        }

        fn answer(&self, call: usize, outcome: &str, value: &str, cx: &mut TestAppContext) {
            let answer = Answer::new(outcome.into(), Some(value.into()), None);
            self.calls.borrow()[call]
                .1
                .try_send(answer)
                .expect("waiting");
            cx.run_until_parked();
        }

        fn held(&self, cx: &mut TestAppContext) -> Option<String> {
            self.screen
                .read_with(cx, |s, _| s.revealed.get(&"k").map(str::to_owned))
        }

        fn pending(&self, cx: &mut TestAppContext) -> bool {
            self.screen
                .read_with(cx, |s, _| s.revealed.is_pending(&"k"))
        }

        fn forget(&self, cx: &mut TestAppContext) {
            self.screen.update(cx, |s, _| s.revealed.forget(&"k"));
        }
    }

    #[gpui::test]
    fn an_answer_to_a_forgotten_key_is_dropped(cx: &mut TestAppContext) {
        let rig = rig(cx);
        rig.reveal(cx);
        rig.screen
            .update(cx, |s, _| s.revealed.forget_where(|k| *k == "k"));
        rig.answer(0, "revealed", "old", cx);
        assert_eq!(rig.held(cx), None);
        assert!(!rig.pending(cx));
        rig.screen.read_with(cx, |s, _| {
            assert_eq!((s.shown, s.failed), (0, 0));
        });

        rig.reveal(cx);
        rig.answer(1, "revealed", "new", cx);
        assert_eq!(rig.held(cx).as_deref(), Some("new"));
    }

    #[gpui::test]
    fn a_yes_after_the_key_moved_on_calls_nothing(cx: &mut TestAppContext) {
        let rig = rig(cx);
        rig.reveal(cx);
        rig.answer(0, "confirmation-required", "", cx);
        rig.forget(cx);
        rig.overlays.confirm.update(cx, |d, cx| d.accept(cx));
        cx.run_until_parked();
        assert_eq!(rig.calls.borrow().len(), 1);

        // The decline the second question deals to the first leaves the newer ask alone.
        rig.reveal(cx);
        rig.answer(1, "confirmation-required", "", cx);
        rig.reveal(cx);
        rig.answer(2, "confirmation-required", "", cx);
        assert!(rig.pending(cx));
        rig.overlays.confirm.update(cx, |d, cx| d.accept(cx));
        cx.run_until_parked();
        assert!(rig.calls.borrow()[3].0, "the second call says yes");
        rig.answer(3, "revealed", "new", cx);
        assert_eq!(rig.held(cx).as_deref(), Some("new"));
        assert!(!rig.pending(cx));
    }

    #[gpui::test]
    fn a_value_is_held_for_the_whole_grace_and_no_longer(cx: &mut TestAppContext) {
        let rig = rig(cx);
        let tick = Duration::from_millis(1);
        rig.reveal(cx);
        rig.answer(0, "revealed", "word", cx);
        cx.executor().advance_clock(GRACE - tick);
        cx.run_until_parked();
        assert_eq!(rig.held(cx).as_deref(), Some("word"));
        cx.executor().advance_clock(tick);
        cx.run_until_parked();
        assert_eq!(rig.held(cx), None);

        rig.reveal(cx);
        rig.answer(1, "revealed", "word", cx);
        cx.executor().advance_clock(GRACE - tick);
        cx.run_until_parked();
        assert_eq!(rig.held(cx).as_deref(), Some("word"));
        cx.executor().advance_clock(tick);
        cx.run_until_parked();
        assert_eq!(rig.held(cx), None);
        rig.screen.read_with(cx, |s, _| assert_eq!(s.expired, 2));
    }
}
