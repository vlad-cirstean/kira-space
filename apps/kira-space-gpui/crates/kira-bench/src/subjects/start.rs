//! Process start to the first painted frame and to the first answered call, over the real
//! backend and the empty data directory the caller names in `KIRA_SPACE_HOME`.

use std::sync::Arc;

use anyhow::Context as _;
use gpui::Window;
use kira_backend::fake::FakeHost;
use kira_backend::{Backend, StartOptions, start};
use kira_query::{client, hub};
use kira_wire::bridge::CODE_WORKSPACE_SERVICE_LIST_REPOS;
use kira_wire::channels::APP_METRICS;

use crate::env::{self, Args};
use crate::sample::{self, emit, ms};

/// The version a backend built without a packaging script reports.
const VERSION: &str = "0.0.0-dev";

pub(super) fn run(args: Args) {
    let idle = args.idle;
    let backend = match backend(args) {
        Ok(backend) => backend,
        Err(error) => env::abort(&error),
    };
    env::run(async move |mut cx| {
        let cx = &mut cx;
        cx.update(|cx| kira_app::start(backend, cx));
        let answered = cx.update(|cx| client::call(CODE_WORKSPACE_SERVICE_LIST_REPOS, [], cx));
        // There is no snapshot call: the status bar first fills on the backend's first tick.
        let (ticked, first_tick) = async_channel::bounded(1);
        let _metrics = cx.update(|cx| {
            hub::subscribe(APP_METRICS, cx, move |_, _| {
                ticked.try_send(()).ok();
            })
        });
        let window = env::open_window(cx, |window: &mut Window, cx| {
            kira_app::window::mount("main", window, cx)
        })
        .await?;
        sample::next_frame(window, cx).await?;
        emit(
            "start",
            "empty data directory",
            "first_frame_ms",
            ms(sample::process_age()?),
        );
        answered.await.context("an answer")?;
        emit(
            "start",
            "empty data directory",
            "first_call_ms",
            ms(sample::process_age()?),
        );
        if idle {
            first_tick.recv().await.context("a metrics sample")?;
            sample::idle("start", window, cx).await?;
        }
        Ok(())
    });
}

fn backend(args: Args) -> anyhow::Result<Arc<dyn Backend>> {
    let program = args.backend.context("start needs --backend")?;
    let data = std::env::var_os("KIRA_SPACE_HOME").context("start needs KIRA_SPACE_HOME")?;
    let mut options = StartOptions::new(&program, VERSION);
    options.envs.push(("KIRA_SPACE_HOME".into(), data));
    options.host = Some(Arc::new(FakeHost::default()));
    start(options).context("the backend starts")
}
