//! The gallery window: `kira-gallery [controls|forms|overlay|lists|panels]`.

use gpui::{App, AppContext as _, WindowOptions};
use gpui_component::Root;
use kira_gallery::{Page, build};

fn main() {
    let page = std::env::args()
        .nth(1)
        .map_or(Some(Page::Controls), |name| Page::parse(&name));
    let Some(page) = page else {
        let names: Vec<_> = Page::ALL.into_iter().map(Page::name).collect();
        eprintln!("kira-gallery: page is one of {}", names.join(", "));
        std::process::exit(2);
    };
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            if let Err(error) = cx.text_system().add_fonts(kira_ui::fonts::all()) {
                eprintln!("kira-gallery: fonts: {error:#}");
            }
            kira_ui::theme::apply(cx);
            let opened = cx.open_window(WindowOptions::default(), move |window, cx| {
                let view = build(page, window, cx);
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    eprintln!("kira-gallery: window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
