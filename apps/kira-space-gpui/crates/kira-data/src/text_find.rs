//! The find bar over one code editor, docked beside it by its host.

use gpui::{AnyElement, App, Context, Entity, IntoElement as _, Window};
use kira_editor::{Editor, FindField, find_labels};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::common;
use kira_ui::panel::{FindOptions, find_bar};

use crate::view::say_with;

pub(crate) struct TextFind {
    editor: Entity<Editor>,
    /// The query field, while the bar is open.
    field: Option<FindField>,
    /// The toggles, kept while the bar is closed.
    options: FindOptions,
}

impl TextFind {
    /// A closed bar over `editor`.
    pub(crate) fn new(editor: Entity<Editor>) -> Self {
        Self {
            editor,
            field: None,
            options: FindOptions::default(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.field.is_some()
    }
}

pub(crate) trait TextFindHost: Sized + 'static {
    fn text_find(&self) -> &TextFind;
    fn text_find_mut(&mut self) -> &mut TextFind;
    /// The bar closed: the host takes the focus back.
    fn find_closed(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

pub(crate) fn open<H: TextFindHost>(host: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let options = host.text_find().options;
    let field = FindField::new(options, window, cx, search);
    let input = field.input().clone();
    input.update(cx, |input, cx| input.focus(window, cx));
    host.text_find_mut().field = Some(field);
    cx.notify();
}

/// Drops the bar and its marks, leaving the focus where it is.
pub(crate) fn discard<H: TextFindHost>(host: &mut H, cx: &mut Context<H>) -> bool {
    let find = host.text_find_mut();
    let Some(field) = find.field.take() else {
        return false;
    };
    find.options = field.options();
    host.text_find()
        .editor
        .clone()
        .update(cx, |editor, cx| editor.clear_find(cx));
    cx.notify();
    true
}

pub(crate) fn close<H: TextFindHost>(host: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if discard(host, cx) {
        host.find_closed(window, cx);
    }
}

/// Runs the typed query again, over the text as it is now.
pub(crate) fn search<H: TextFindHost>(host: &mut H, cx: &mut Context<H>) {
    let Some(field) = &host.text_find().field else {
        return;
    };
    let query = field.query(cx);
    host.text_find()
        .editor
        .clone()
        .update(cx, |editor, cx| editor.find(query, cx));
    cx.notify();
}

fn step<H: TextFindHost>(host: &mut H, forward: bool, cx: &mut Context<H>) {
    host.text_find()
        .editor
        .clone()
        .update(cx, |editor, cx| editor.find_step(forward, cx));
    cx.notify();
}

pub(crate) fn bar<H: TextFindHost>(host: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let field = host.text_find().field.as_ref()?;
    let counter = host.text_find().editor.read(cx).find_counter();
    let counter = counter
        .split_once('/')
        .map_or_else(String::new, |(value, total)| {
            let args = [("value", Arg::from(value)), ("total", Arg::from(total))];
            say_with(common::OF_TOTAL_LABEL, &args, cx)
        });
    let labels = find_labels(common::ACTION_CLOSE_SEARCH_LABEL, cx);
    let host = cx.entity().downgrade();
    let act = |press: fn(&mut H, &mut Window, &mut Context<H>)| {
        let host = host.clone();
        move |window: &mut Window, cx: &mut App| {
            host.update(cx, |host, cx| press(host, window, cx)).ok();
        }
    };
    let toggles = host.clone();
    let bar = find_bar("http-find", field.input(), counter, labels)
        .options(field.options(), move |option, _, cx| {
            toggles
                .update(cx, |host, cx| {
                    if let Some(field) = &mut host.text_find_mut().field {
                        field.toggle(option);
                    }
                    search(host, cx);
                })
                .ok();
        })
        .on_next(act(|host, _, cx| step(host, true, cx)))
        .on_previous(act(|host, _, cx| step(host, false, cx)))
        .on_close(act(close));
    Some(bar.into_any_element())
}
