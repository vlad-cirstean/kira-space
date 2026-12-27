//! Test wiring shared by the stores' tests.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, SharedString, Subscription};

use kira_backend::Backend as _;
use kira_backend::fake::Fake;
use kira_query::{client, hub};

use crate::behaviour::view_state::KeptState;
use crate::clock::Clock;
use crate::tabs::Redraw;
use crate::tabs::kinds::{RunState, SpaceTabHooks};
use crate::terminals::Status;
use crate::windows::FlushBarriers;

/// The other stores' answers to a tab kind, each set by the test that reads it.
#[derive(Default)]
pub(crate) struct StubHooks {
    pub repo_name: Option<&'static str>,
    pub colour: Option<&'static str>,
    pub session: Option<(Status, Option<i64>)>,
    pub all_dirty: bool,
    pub dirty: Rc<RefCell<BTreeSet<String>>>,
    pub dropped: Rc<RefCell<Vec<String>>>,
}

impl SpaceTabHooks for StubHooks {
    fn repo_name(&self, _: &str, _: &App) -> Option<SharedString> {
        self.repo_name.map(Into::into)
    }
    fn file_dirty(&self, id: &str, _: &App) -> bool {
        self.all_dirty || self.dirty.borrow().contains(id)
    }
    fn drop_file(&self, id: &str, _: &mut App) {
        self.dropped.borrow_mut().push(id.to_owned());
    }
    fn drop_terminal(&self, _: &str, _: &mut App) {}
    fn repo_colour(&self, _: &str, _: &App) -> Option<SharedString> {
        self.colour.map(Into::into)
    }
    fn session_status(&self, _: &str, _: &App) -> Option<(Status, Option<i64>)> {
        self.session
    }
    fn run_state(&self, _: &str, _: &App) -> Option<RunState> {
        None
    }
    fn watch(&self, _: Redraw, _: &mut App) -> Vec<Subscription> {
        Vec::new()
    }
}

/// Routes the query client and the event hub through `fake`.
pub(crate) fn install_backend(fake: &Arc<Fake>, cx: &mut App) {
    client::install(fake.clone(), cx);
    hub::install(fake.events(), cx);
}

/// [`install_backend`] plus what a tabs store reads: clock, flush barriers, kept state.
pub(crate) fn install_tabs_env(fake: &Arc<Fake>, cx: &mut App) {
    install_backend(fake, cx);
    Clock::install_system(cx);
    FlushBarriers::install(cx);
    cx.set_global(KeptState::default());
}
