use gpui::{TestAppContext, px};
use kira_core::clock::Clock;

use super::{Markdown, MarkdownEvent, Shown};
use crate::{Fit, Flavour};

#[gpui::test]
fn a_read_document_resolves_references_scrolls_to_headings_and_is_ready_when_empty(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_component::init(cx);
        Clock::install_system(cx);
    });
    let (view, cx) =
        cx.add_window_view(|_, _| Markdown::new("file", "notes.md", Flavour::Reading, Fit::Pane));

    let ready = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = ready.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event, _| {
            if *event == MarkdownEvent::Ready {
                seen.set(seen.get() + 1);
            }
        })
        .detach();
    });
    cx.update(|window, cx| view.update(cx, |view, cx| view.set_text("", window, cx)));
    cx.run_until_parked();
    assert_eq!(ready.get(), 1);

    let filler = "line\n\n".repeat(200);
    let text = format!("[top][ref]\n\n{filler}## Far down\n\n{filler}[ref]: http://h\n");
    cx.update(|window, cx| view.update(cx, |view, cx| view.set_text(text.clone(), window, cx)));
    cx.run_until_parked();
    let rendered = view.read_with(cx, |view, cx| match view.blocks.as_slice() {
        [Shown::Document { state, .. }] => state.read(cx).rendered_text().as_str().to_owned(),
        _ => panic!("one view"),
    });
    assert!(rendered.starts_with("top") && !rendered.contains("[ref]"));

    view.update(cx, |view, cx| view.reveal("far-down", cx));
    cx.run_until_parked();
    let offset = view.read_with(cx, |view, _| view.scroll.offset().y);
    assert!(offset < px(-500.0), "{offset:?}");
}
