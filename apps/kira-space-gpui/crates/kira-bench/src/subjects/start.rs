//! Process start to the first painted frame and to the first answered call, over the real
//! backend and the empty data directory the caller names in `KIRA_SPACE_HOME`.

use std::sync::Arc;
use std::time::Instant;

use gpui::Window;
use kira_backend::fake::FakeHost;
use kira_backend::{StartOptions, start};
use kira_query::client;
use kira_wire::bridge::CODE_WORKSPACE_SERVICE_LIST_REPOS;

use crate::env::{self, Args};
use crate::sample::{self, emit, ms};

/// The version a backend built without a packaging script reports.
const VERSION: &str = "0.0.0-dev";

pub(super) fn run(args: Args) {
    let program = args.backend.expect("start needs --backend");
    let data = std::env::var_os("KIRA_SPACE_HOME").expect("start needs KIRA_SPACE_HOME");
    let begun = args.begun.unwrap_or_else(Instant::now);
    let mut options = StartOptions::new(&program, VERSION);
    options.envs.push(("KIRA_SPACE_HOME".into(), data));
    options.host = Some(Arc::new(FakeHost::default()));
    let backend = start(options).expect("the backend starts");
    env::run(async move |mut cx| {
        let cx = &mut cx;
        cx.update(|cx| kira_app::start(backend, cx));
        let answered = cx.update(|cx| client::call(CODE_WORKSPACE_SERVICE_LIST_REPOS, [], cx));
        let window = env::open_window(cx, |window: &mut Window, cx| {
            kira_app::window::mount("main", window, cx)
        })
        .await;
        sample::next_frame(window, cx).await;
        emit(
            "start",
            "empty data directory",
            "first_frame_ms",
            ms(begun.elapsed()),
        );
        answered.await.expect("an answer");
        emit(
            "start",
            "empty data directory",
            "first_call_ms",
            ms(begun.elapsed()),
        );
    });
}
