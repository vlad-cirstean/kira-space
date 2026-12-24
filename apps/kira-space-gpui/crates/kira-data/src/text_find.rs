//! The find bar over one code editor, docked beside it by its host.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_editor::{Editor, FindQuery};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::panel::{FindLabels, FindOption, FindOptions, find_bar};

use crate::view::{say, say_with};

pub(crate) struct TextFind {
    editor: Entity<Editor>,
    /// The query field, while the bar is open.
    input: Option<(Entity<InputState>, Subscription)>,
    options: FindOptions,
}

impl TextFind {
    /// A closed bar over `editor`.
    pub(crate) fn new(editor: Entity<Editor>) -> Self {
        Self {
            editor,
            input: None,
            options: FindOptions::default(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.input.is_some()
    }
}

pub(crate) trait TextFindHost: Sized + 'static {
    fn text_find(&self) -> &TextFind;
    fn text_find_mut(&mut self) -> &mut TextFind;
    /// The bar closed: the host takes the focus back.
    fn find_closed(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

pub(crate) fn open<H: TextFindHost>(host: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let input = cx.new(|cx| InputState::new(window, cx));
    let changes = cx.subscribe_in(&input, window, |host, _, event, _, cx| {
        if matches!(event, InputEvent::Change) {
            search(host, cx);
        }
    });
    input.update(cx, |input, cx| input.focus(window, cx));
    host.text_find_mut().input = Some((input, changes));
    cx.notify();
}

/// Drops the bar and its marks, leaving the focus where it is.
pub(crate) fn discard<H: TextFindHost>(host: &mut H, cx: &mut Context<H>) -> bool {
    if host.text_find_mut().input.take().is_none() {
        return false;
    }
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
    let find = host.text_find();
    let Some((input, _)) = &find.input else {
        return;
    };
    let query = FindQuery {
        text: input.read(cx).value().to_string(),
        match_case: find.options.match_case,
        whole_word: find.options.whole_word,
        regex: find.options.regex,
    };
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
    let find = host.text_find();
    let (input, _) = find.input.as_ref()?;
    let counter = host.text_find().editor.read(cx).find_counter();
    let counter = counter
        .split_once('/')
        .map_or_else(String::new, |(value, total)| {
            let args = [("value", Arg::from(value)), ("total", Arg::from(total))];
            say_with(common::OF_TOTAL_LABEL, &args, cx)
        });
    let labels = FindLabels::new(
        say(common::ACTION_PREVIOUS_MATCH_LABEL, cx),
        say(common::ACTION_NEXT_MATCH_LABEL, cx),
        say(common::ACTION_CLOSE_SEARCH_LABEL, cx),
    )
    .toggles(
        say(workbench::SEARCH_MATCH_CASE_LABEL, cx),
        say(workbench::SEARCH_WHOLE_WORD_LABEL, cx),
        say(workbench::SEARCH_REGEX_LABEL, cx),
    );
    let host = cx.entity().downgrade();
    let act = |press: fn(&mut H, &mut Window, &mut Context<H>)| {
        let host = host.clone();
        move |window: &mut Window, cx: &mut App| {
            host.update(cx, |host, cx| press(host, window, cx)).ok();
        }
    };
    let toggles = host.clone();
    let bar = find_bar("http-find", input, counter, labels)
        .options(find.options, move |option, _, cx| {
            toggles
                .update(cx, |host, cx| {
                    let options = &mut host.text_find_mut().options;
                    match option {
                        FindOption::MatchCase => options.match_case ^= true,
                        FindOption::WholeWord => options.whole_word ^= true,
                        FindOption::Regex => options.regex ^= true,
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
