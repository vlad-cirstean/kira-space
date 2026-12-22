//! Shared start-up for the GPUI experiments: app tokens, dark theme, one centred window.

mod theme;
mod tokens;

use gpui::{
    App, AppContext as _, Bounds, Entity, Render, Window, WindowBounds, WindowOptions, px, size,
};
use gpui_component::Root;
pub use tokens::Tokens;

const WINDOW_W: f32 = 1024.0;
const WINDOW_H: f32 = 640.0;

/// Opens one window holding the view `build` returns, wrapped in `Root`.
pub fn run<V: Render + 'static>(
    title: &'static str,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            let tokens = Tokens::load();
            theme::apply(&tokens, cx);
            cx.set_global(tokens);

            let bounds = Bounds::centered(None, size(px(WINDOW_W), px(WINDOW_H)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                if let Some(specs) = window.gpu_specs() {
                    println!("gpu: {} driver={}", specs.device_name, specs.driver_name);
                }
                let view = build(window, cx);
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |_| {
                if let Err(err) = opened.await {
                    eprintln!("harness: cannot open window: {err:#}");
                    std::process::exit(1);
                }
            })
            .detach();
            cx.activate(true);
        });
}
