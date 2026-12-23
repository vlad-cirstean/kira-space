//! Test wiring shared by the stores' tests.

use std::sync::Arc;

use gpui::App;

use kira_backend::Backend as _;
use kira_backend::fake::Fake;
use kira_query::{client, hub};

use crate::behaviour::view_state::KeptState;
use crate::clock::Clock;
use crate::windows::FlushBarriers;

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
