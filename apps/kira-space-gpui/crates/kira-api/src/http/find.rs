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
use kira_studio::api::request::ResponsePane;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::panel::{FindLabels, FindOption, FindOptions, find_bar};

use super::view::HttpView;

/// What the marks were last painted for.
#[derive(PartialEq)]
struct Painted {
    query: FindQuery,
    texts: Vec<String>,
}

pub(super) struct Find {
    pub(super) open: bool,
    input: Entity<InputState>,
    match_case: bool,
    whole_word: bool,
    regex: bool,
    current: usize,
    painted: Option<Painted>,
    _subscription: Subscription,
}

impl Find {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HttpView>) -> Self {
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

impl HttpView {
    /// Whether the shown pane holds documents to search.
    pub(super) fn findable(&self) -> bool {
        matches!(
            self.state.response_pane,
            ResponsePane::Body | ResponsePane::Raw
        )
    }

    fn find_targets(&self) -> Vec<Entity<Editor>> {
        match self.state.response_pane {
            ResponsePane::Body => vec![self.response.body_editor()],
            ResponsePane::Raw => self.response.raw.editors(),
            _ => Vec::new(),
        }
    }

    pub(super) fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.response.find.open {
            self.close_find(window, cx);
        } else if self.findable() {
            self.response.find.open = true;
            let handle = self.response.find.input.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
            cx.notify();
        }
    }

    fn close_find(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.response.find.open = false;
        self.response.find.painted = None;
        let mut editors = self.response.raw.editors();
        editors.push(self.response.body_editor());
        for editor in editors {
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
        let mut left = self.response.find.current;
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
        let query = self.response.find.query(cx);
        let total: usize = self.counts(&query, cx).iter().sum();
        if total == 0 {
            return;
        }
        let find = &mut self.response.find;
        let step = if forward { 1 } else { total - 1 };
        find.current = (find.current.min(total - 1) + step) % total;
        self.paint_matches(&query, cx);
        cx.notify();
    }

    /// The bar, after the pane's documents are up to date; repaints when the query or a text moved.
    pub(super) fn find_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.response.find.open || !self.findable() {
            return None;
        }
        let query = self.response.find.query(cx);
        let painted = Painted {
            query: query.clone(),
            texts: self
                .find_targets()
                .iter()
                .map(|editor| editor.read(cx).text(cx).to_string())
                .collect(),
        };
        if self.response.find.painted.as_ref() != Some(&painted) {
            let same_query = self
                .response
                .find
                .painted
                .as_ref()
                .is_some_and(|p| p.query == query);
            if !same_query {
                self.response.find.current = 0;
            }
            self.response.find.painted = Some(painted);
            self.paint_matches(&query, cx);
        }
        let total: usize = self.counts(&query, cx).iter().sum();
        let invalid = !query.text.is_empty() && query.matches("").is_none();
        let counter = if total == 0 {
            "0/0".to_owned()
        } else {
            let position = self.response.find.current.min(total - 1) + 1;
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
            match_case: self.response.find.match_case,
            whole_word: self.response.find.whole_word,
            regex: self.response.find.regex,
        };
        let view = cx.weak_entity();
        let press = |run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| run(view, window, cx)).ok();
            }
        };
        let toggled = view.clone();
        let bar = find_bar("http-find", &self.response.find.input, counter, labels)
            .options(options, move |option, _, cx| {
                toggled
                    .update(cx, |view, cx| {
                        let find = &mut view.response.find;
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

    pub(super) fn find_toggle(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.findable() {
            return None;
        }
        let view = cx.weak_entity();
        let label = t(cx, studio::HTTP_RESPONSE_FIND_LABEL, &[]);
        Some(
            action_button("http-find-toggle")
                .icon("search")
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .pressed(self.response.find.open)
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
