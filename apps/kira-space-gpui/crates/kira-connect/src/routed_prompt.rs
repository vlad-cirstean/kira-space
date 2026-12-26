//! A routed prompt about one connection: a body, its file on one tab, and Mod+Enter to open it.

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Empty, Entity, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use kira_core::dialogs::confirm::Tone;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::slices::RoutedPrompt;
use kira_core::view::chord::chorded;
use kira_core::view::dialog_host::{framed, primary_button};
use kira_core::view::waiting::waiting_footer;
use kira_core::windows::Windows;
use kira_studio::Connections;
use kira_ui::controls::ActionButton;
use kira_ui::overlay::DialogSize;

use crate::dialogs::Dialogs;
use crate::file_dialog::Section;

/// The view `build` makes over the dialogs of `window`; nothing in a window that is gone.
pub(crate) fn in_window<V: Render>(
    window: &mut Window,
    cx: &mut App,
    build: impl FnOnce(Entity<Dialogs>, &mut Context<V>) -> V,
) -> AnyView {
    let Some(key) = Windows::key_of(window.window_handle().window_id(), cx) else {
        return cx.new(|_| Empty).into();
    };
    let dialogs = Dialogs::of(&key, cx);
    cx.new(|cx| build(dialogs, cx)).into()
}

pub(crate) struct Words {
    pub(crate) testid: &'static str,
    pub(crate) more_testid: &'static str,
    pub(crate) open: String,
    pub(crate) section: Section,
}

/// `other` is a second answer, left of the one that opens the file. The test ids are
/// `<testid>-dialog`, `-close` and `-open`.
pub(crate) fn show(
    prompt: &RoutedPrompt,
    dialogs: &Entity<Dialogs>,
    words: Words,
    body: AnyElement,
    other: Option<ActionButton>,
    cx: &App,
) -> impl IntoElement + use<> {
    let Words {
        testid,
        more_testid,
        open,
        section,
    } = words;
    let id = prompt.prompt.r#ref.clone();
    let dialogs = dialogs.clone();
    let hide = prompt.hide.clone();
    let close = hide.clone();
    let review = std::rc::Rc::new(move |cx: &mut App| {
        let connections = Connections::shared(cx);
        if let Some(file) = connections.read(cx).record(&id).map(|r| r.file.clone()) {
            dialogs.update(cx, |d, cx| d.open_file_on(&file, section, cx));
        }
        hide(cx);
    });
    let press = review.clone();
    let more = prompt.more.get();
    let mut view = framed(format!("{testid}-dialog"), prompt.prompt.title.clone(), cx)
        .close_testid(format!("{testid}-close"))
        .top(prompt.top.get())
        .size(DialogSize::Sm)
        .prompt(true)
        .on_close(move |_, cx| close(cx))
        .description(body);
    if more > 0 {
        view = view.footer(waiting_footer(more_testid, more, cx));
    }
    if let Some(other) = other {
        view = view.footer(other);
    }
    let view = view.footer(
        primary_button(format!("{testid}-open"), open, Tone::Primary)
            .shortcut(chord(ShortcutId::FormSubmit, cx))
            .on_press(move |_, cx| press(cx)),
    );
    chorded(div().absolute().inset_0(), move |approve, _, cx| {
        if approve {
            review(cx);
        }
    })
    .child(view)
}
