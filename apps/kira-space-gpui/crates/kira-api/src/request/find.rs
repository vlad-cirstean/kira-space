//! The find bar over the response body, or over both documents of the raw exchange: matches are
//! numbered across them.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, IntoElement as _,
    Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_editor::{Editor, FindQuery};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::panel::{FindLabels, FindOption, FindOptions, find_bar};

use super::{RequestView, pressed};

/// What the marks were last painted for.
#[derive(PartialEq)]
struct Painted {
    query: FindQuery,
    texts: Vec<String>,
}

pub(crate) struct Find {
    pub(crate) open: bool,
    input: Entity<InputState>,
    match_case: bool,
    whole_word: bool,
    regex: bool,
    current: usize,
    painted: Option<Painted>,
    _subscription: Subscription,
}

impl Find {
    pub(crate) fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            open: false,
            input,
            match_case: false,
            whole_word: false,
            regex: false,
            current: 0,
            painted: None,
            _subscription: subscription,
        }
    }

    fn query(&self, cx: &App) -> FindQuery {
        FindQuery {
            text: self.input.read(cx).value().to_string(),
            match_case: self.match_case,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }
}

/// A request view with documents to search.
pub(crate) trait FindHost: RequestView {
    fn find_state(&self) -> &Find;
    fn find_state_mut(&mut self) -> &mut Find;
    /// Whether the shown pane holds documents to search.
    fn findable(&self) -> bool;
    fn find_targets(&self) -> Vec<Entity<Editor>>;
    /// Every editor a search may have painted.
    fn find_editors(&self) -> Vec<Entity<Editor>>;

    fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_state().open {
            self.close_find(window, cx);
        } else if self.findable() {
            self.find_state_mut().open = true;
            let handle = self.find_state().input.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
            cx.notify();
        }
    }

    fn close_find(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.find_state_mut().open = false;
        self.find_state_mut().painted = None;
        for editor in self.find_editors() {
            editor.update(cx, |editor, cx| editor.clear_find(cx));
        }
        cx.notify();
    }

    fn counts(&self, query: &FindQuery, cx: &App) -> Vec<usize> {
        self.find_targets()
            .iter()
            .map(|editor| {
                query
                    .matches(&editor.read(cx).text(cx))
                    .map_or(0, |found| found.len())
            })
            .collect()
    }

    /// Paints the query's matches and selects the current one.
    fn paint_matches(&self, query: &FindQuery, cx: &mut Context<Self>) {
        let mut left = self.find_state().current;
        for (editor, count) in self.find_targets().into_iter().zip(self.counts(query, cx)) {
            let step = (left < count).then_some(left);
            left = left.checked_sub(count).unwrap_or(usize::MAX);
            let query = query.clone();
            editor.update(cx, |editor, cx| {
                editor.set_selection(0..0, cx);
                editor.find(query, cx);
                for _ in 0..step.unwrap_or_default() {
                    editor.find_step(true, cx);
                }
            });
        }
    }

    fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let query = self.find_state().query(cx);
        let total: usize = self.counts(&query, cx).iter().sum();
        if total == 0 {
            return;
        }
        let find = self.find_state_mut();
        let step = if forward { 1 } else { total - 1 };
        find.current = (find.current.min(total - 1) + step) % total;
        self.paint_matches(&query, cx);
        cx.notify();
    }

    /// The bar, after the pane's documents are up to date; repaints when the query or a text moved.
    fn find_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.find_state().open || !self.findable() {
            return None;
        }
        let query = self.find_state().query(cx);
        let painted = Painted {
            query: query.clone(),
            texts: self
                .find_targets()
                .iter()
                .map(|editor| editor.read(cx).text(cx).to_string())
                .collect(),
        };
        if self.find_state().painted.as_ref() != Some(&painted) {
            let same_query = self
                .find_state()
                .painted
                .as_ref()
                .is_some_and(|p| p.query == query);
            if !same_query {
                self.find_state_mut().current = 0;
            }
            self.find_state_mut().painted = Some(painted);
            self.paint_matches(&query, cx);
        }
        let total: usize = self.counts(&query, cx).iter().sum();
        let invalid = !query.text.is_empty() && query.matches("").is_none();
        let counter = if total == 0 {
            "0/0".to_owned()
        } else {
            let position = self.find_state().current.min(total - 1) + 1;
            let args = [
                ("position", Arg::from(position.to_string())),
                ("total", Arg::from(total.to_string())),
            ];
            t(cx, common::MATCH_POSITION_STATUS, &args)
        };
        let labels = FindLabels::new(
            t(cx, common::ACTION_PREVIOUS_MATCH_LABEL, &[]),
            t(cx, common::ACTION_NEXT_MATCH_LABEL, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .toggles(
            t(cx, workbench::SEARCH_MATCH_CASE_LABEL, &[]),
            t(cx, workbench::SEARCH_WHOLE_WORD_LABEL, &[]),
            t(cx, workbench::SEARCH_REGEX_LABEL, &[]),
        );
        let options = FindOptions {
            match_case: self.find_state().match_case,
            whole_word: self.find_state().whole_word,
            regex: self.find_state().regex,
        };
        let view = cx.weak_entity();
        let press = |run| pressed(view.clone(), run);
        let toggled = view.clone();
        let bar = find_bar("http-find", &self.find_state().input, counter, labels)
            .options(options, move |option, _, cx| {
                toggled
                    .update(cx, |view, cx| {
                        let find = view.find_state_mut();
                        match option {
                            FindOption::MatchCase => find.match_case ^= true,
                            FindOption::WholeWord => find.whole_word ^= true,
                            FindOption::Regex => find.regex ^= true,
                        }
                        cx.notify();
                    })
                    .ok();
            })
            .invalid(invalid)
            .no_matches(total == 0)
            .on_previous(press(|view, _, cx| view.step_match(false, cx)))
            .on_next(press(|view, _, cx| view.step_match(true, cx)))
            .on_close(press(Self::close_find));
        Some(bar.into_any_element())
    }

    fn find_toggle(&self, testid: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.findable() {
            return None;
        }
        let view = cx.weak_entity();
        let label = t(cx, studio::HTTP_RESPONSE_FIND_LABEL, &[]);
        Some(
            action_button(testid)
                .icon("search")
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .pressed(self.find_state().open)
                .tooltip(
                    kira_ui::overlay::tooltip_card(label).shortcut(chord(ShortcutId::ViewFind, cx)),
                )
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| view.toggle_find(window, cx))
                        .ok();
                })
                .into_any_element(),
        )
    }
}
