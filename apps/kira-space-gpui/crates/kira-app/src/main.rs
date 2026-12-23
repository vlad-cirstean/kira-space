//! Kira Space, the desktop app: it starts the backend and shows its windows.

mod host;
mod start;
mod window;

use std::process::ExitCode;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, IntoElement, Render, Window, WindowOptions, div};
use gpui_component::Root;
use kira_backend::Backend;
use kira_core::clock::Clock;

fn main() -> ExitCode {
    let (exit, exited) = async_channel::bounded(1);
    let host = Arc::new(host::Host::new(exit));
    let backend = match start::backend(env!("CARGO_PKG_VERSION"), host) {
        Ok(backend) => backend,
        Err(error) => {
            let title = kira_i18n::messages::boot_failure_title("Kira Space");
            eprintln!("{title}: {error}");
            return ExitCode::FAILURE;
        }
    };
    run(backend, exited);
    ExitCode::SUCCESS
}

struct Shell;

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Runs the app until it quits or the backend asks it to exit, then ends the backend.
fn run(backend: Arc<dyn Backend>, exited: async_channel::Receiver<()>) {
    let running = backend.clone();
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            kira_query::client::install(running.clone(), cx);
            kira_query::hub::install(running.events(), cx);
            Clock::install_system(cx);
            cx.spawn(async move |cx| {
                if exited.recv().await.is_ok() {
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            let opened = cx.open_window(WindowOptions::default(), |window, cx| {
                let view = cx.new(|_| Shell);
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    eprintln!("kira-app: cannot open the window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    backend.shutdown();
}
