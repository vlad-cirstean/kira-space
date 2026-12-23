//! Test wiring shared by the stores' tests.

use std::sync::Arc;

use gpui::App;
use kira_backend::Backend as _;
use kira_backend::fake::Fake;
use kira_query::{client, hub};

/// Routes the query client and the event hub through `fake`.
pub(crate) fn install_backend(fake: &Arc<Fake>, cx: &mut App) {
    client::install(fake.clone(), cx);
    hub::install(fake.events(), cx);
}
