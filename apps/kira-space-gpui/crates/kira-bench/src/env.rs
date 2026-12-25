//! The app a subject runs in: theme, fonts, fake backend and one window.

use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Window, WindowBounds,
    WindowOptions, point, px, size,
};
use gpui_component::Root;
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_core::clock::Clock;
use kira_core::persisted::{MemoryStorage, Persisted};
use kira_core::settings::SettingsStore;
use kira_query::{client, hub};

pub(crate) const WIDTH: f32 = 1280.0;
pub(crate) const HEIGHT: f32 = 800.0;

#[derive(Default)]
pub(crate) struct Args {
    pub rows: Option<u64>,
    pub cols: Option<usize>,
    pub lanes: String,
    pub backend: Option<PathBuf>,
    /// Count the draws of the idle view in place of the other figures.
    pub idle: bool,
}

impl Args {
    pub(crate) fn parse(mut argv: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut args = Self {
            lanes: "repo".into(),
            ..Self::default()
        };
        while let Some(flag) = argv.next() {
            if flag == "--idle" {
                args.idle = true;
                continue;
            }
            let value = argv.next().ok_or_else(|| format!("{flag} needs a value"))?;
            let bad = || format!("bad value for {flag}: {value}");
            match flag.as_str() {
                "--rows" => args.rows = Some(value.parse().map_err(|_| bad())?),
                "--cols" => args.cols = Some(value.parse().map_err(|_| bad())?),
                "--lanes" => args.lanes = value,
                "--backend" => args.backend = Some(value.into()),
                _ => return Err(format!("unknown flag {flag}")),
            }
        }
        Ok(args)
    }
}

/// What a window needs before it can draw.
pub(crate) fn setup(cx: &mut App) -> Result<()> {
    gpui_component::init(cx);
    Clock::install_system(cx);
    cx.text_system()
        .add_fonts(kira_ui::fonts::all())
        .context("bundled fonts")?;
    kira_ui::theme::apply(cx);
    cx.set_global(Persisted(Rc::new(MemoryStorage::new(Default::default()))));
    Ok(())
}

/// A backend that leaves every unanswered call open, installed as the app's.
pub(crate) fn fake_backend(cx: &mut App) -> Arc<Fake> {
    let fake = Fake::new();
    fake.answer_later();
    let backend: Arc<dyn Backend> = fake.clone();
    client::install(backend.clone(), cx);
    hub::install(backend.events(), cx);
    SettingsStore::install(cx);
    fake
}

pub(crate) async fn open_window(
    cx: &mut AsyncApp,
    build: impl FnOnce(&mut Window, &mut App) -> AnyView + 'static,
) -> Result<AnyWindowHandle> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(WIDTH), px(HEIGHT)),
        })),
        ..WindowOptions::default()
    };
    let opened = cx.update(|cx| {
        cx.open_window(options, |window, cx| {
            let view = build(window, cx);
            cx.new(|cx| Root::new(view, window, cx))
        })
    });
    Ok(opened.await.context("window")?.into())
}

/// Runs the app until `script` ends; a failed step ends the run with its error.
pub(crate) fn run<F>(script: impl FnOnce(AsyncApp) -> F + 'static)
where
    F: Future<Output = Result<()>> + 'static,
{
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx: &mut App| {
            if let Err(error) = setup(cx) {
                abort(&error);
            }
            cx.spawn(async move |cx| match script(cx.clone()).await {
                Ok(()) => std::process::exit(0),
                Err(error) => abort(&error),
            })
            .detach();
        });
}

pub(crate) fn abort(error: &anyhow::Error) -> ! {
    eprintln!("kira-bench: {error:#}");
    std::process::exit(1);
}
