//! An `InlineEdit` owned by a view: the one place that builds one.

use gpui::{App, AppContext as _, Context, Entity, SharedString, Task, Window};
use kira_ui::forms::InlineEdit;

/// A field over `value`. `commit` persists the text and resolves to the refusal, if any; `cancel`
/// runs on the view; `set` applies the field's setters.
pub fn inline_edit<V: 'static>(
    (testid, label): (impl Into<SharedString>, impl Into<SharedString>),
    value: &str,
    commit: impl Fn(String, &mut App) -> Task<Result<(), SharedString>> + 'static,
    cancel: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    set: impl FnOnce(InlineEdit) -> InlineEdit,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InlineEdit> {
    let view = cx.weak_entity();
    let (testid, label) = (testid.into(), label.into());
    cx.new(|cx| {
        set(InlineEdit::new(
            testid,
            label,
            value,
            move |text, _, cx| commit(text.to_owned(), cx),
            move |window, cx| {
                view.update(cx, |this, cx| cancel(this, window, cx)).ok();
            },
            window,
            cx,
        ))
    })
}

/// A field whose text the view takes at once, focused with its text selected once it is drawn.
pub fn applied_edit<V: 'static>(
    ids: (impl Into<SharedString>, impl Into<SharedString>),
    value: &str,
    allow_empty: bool,
    commit: impl Fn(&mut V, String, &mut Context<V>) + Clone + 'static,
    cancel: impl Fn(&mut V, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InlineEdit> {
    let view = cx.weak_entity();
    let field = inline_edit(
        ids,
        value,
        move |text, cx: &mut App| {
            let (view, commit) = (view.clone(), commit.clone());
            // Outside the key or blur that asked, which may hold the view.
            cx.spawn(async move |cx| {
                cx.update(|cx| {
                    view.update(cx, |this, cx| commit(this, text, cx)).ok();
                });
                Ok(())
            })
        },
        move |this, _, cx| {
            cancel(this, cx);
            cx.notify();
        },
        |field| field.allow_empty(allow_empty),
        window,
        cx,
    );
    let focused = field.clone();
    window.defer(cx, move |window, cx| {
        focused.update(cx, |field, cx| field.focus(window, cx));
    });
    field
}
