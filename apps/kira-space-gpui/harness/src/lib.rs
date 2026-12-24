//! Shared start-up for the GPUI experiments: app tokens, dark theme, one centred window.

#[cfg(feature = "bench")]
pub mod bench;
pub mod hook;
pub mod keys;
mod theme;
mod tokens;
#[cfg(target_os = "linux")]
pub mod xtest;

use gpui::{
    App, AppContext as _, Bounds, Entity, Render, Window, WindowBounds, WindowOptions, px, size,
};
use gpui_component::Root;
pub use tokens::Tokens;

const WINDOW_W: f32 = 1024.0;
const WINDOW_H: f32 = 640.0;

/// `KIRA_POC_WINDOW=WxH` (CSS px) overrides the window size, so a shot can match a web region.
pub fn window_size() -> (f32, f32) {
    let Ok(spec) = std::env::var("KIRA_POC_WINDOW") else {
        return (WINDOW_W, WINDOW_H);
    };
    spec.split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or_else(|| {
            eprintln!("harness: KIRA_POC_WINDOW must be WxH, got {spec}");
            std::process::exit(2)
        })
}

/// Component init, app theme and the `Tokens` global: what every host does before building a view.
pub fn init(cx: &mut App) {
    gpui_component::init(cx);
    let tokens = Tokens::load();
    theme::apply(&tokens, cx);
    cx.set_global(tokens);
}

/// Opens one window holding the view `build` returns, wrapped in `Root`.
pub fn run<V: Render + 'static>(
    title: &'static str,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx: &mut App| {
            init(cx);

            let (width, height) = window_size();
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                // macOS reports no specs; a driver still waits for the line.
                match window.gpu_specs() {
                    Some(specs) => {
                        println!("gpu: {} driver={}", specs.device_name, specs.driver_name)
                    }
                    None => println!("gpu: unknown driver="),
                }
                let view = build(window, cx);
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |cx| match opened.await {
                Ok(handle) if hook::enabled() => hook::serve(handle.into(), cx).await,
                Ok(_) => {}
                Err(err) => {
                    eprintln!("harness: cannot open window: {err:#}");
                    std::process::exit(1);
                }
            })
            .detach();
            cx.activate(true);
        });
}
