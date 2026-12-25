//! The find bar over the response body or both documents of the raw exchange, with matches numbered
//! across them, or over the request's body editor.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, IntoElement as _,
    SharedString, Subscription, WeakEntity, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_editor::{Editor, FindQuery};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::panel::{FindOption, FindOptions, find_bar};

use super::RequestView;

/// Which documents a bar searches. Each side has its own bar state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Request,
    Response,
}

/// What moved since the marks were painted.
pub(crate) enum Moved {
    Nothing,
    Texts,
    Search,
}

/// What the marks were last painted for.
#[derive(PartialEq)]
struct Painted {
    query: FindQuery,
    texts: Vec<SharedString>,
    /// Matches per text, so that a render does not search again.
    counts: Vec<usize>,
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

/// A button handler of one side's bar.
fn sided<V: 'static>(
    view: &WeakEntity<V>,
    side: Side,
    run: fn(&mut V, Side, &mut Context<V>),
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, cx| {
        view.update(cx, |view, cx| run(view, side, cx)).ok();
    }
}

/// A request view with documents to search.
pub(crate) trait FindHost: RequestView {
    fn find_state(&self, side: Side) -> &Find;
    fn find_state_mut(&mut self, side: Side) -> &mut Find;
    /// Whether the shown panes can open a bar.
    fn findable(&self, side: Side) -> bool;
    fn find_targets(&self, side: Side) -> Vec<Entity<Editor>>;
    /// Every editor a search may have painted.
    fn find_editors(&self, side: Side) -> Vec<Entity<Editor>>;

    fn toggle_find(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_state(side).open {
            self.close_find(side, cx);
        } else if self.findable(side) {
            self.find_state_mut(side).open = true;
            let handle = self.find_state(side).input.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
            cx.notify();
        }
    }

    /// The find chord's.
    fn toggle_response_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_find(Side::Response, window, cx);
    }

    fn close_find(&mut self, side: Side, cx: &mut Context<Self>) {
        self.find_state_mut(side).open = false;
        self.find_state_mut(side).painted = None;
        for editor in self.find_editors(side) {
            editor.update(cx, |editor, cx| editor.clear_find(cx));
        }
        cx.notify();
    }

    fn counts(&self, side: Side) -> Vec<usize> {
        self.find_state(side)
            .painted
            .as_ref()
            .map_or_else(Vec::new, |p| p.counts.clone())
    }

    /// The query, the searched texts and their match counts, searched again only when one moved.
    fn refresh_matches(&mut self, side: Side, query: &FindQuery, cx: &mut Context<Self>) -> Moved {
        let texts: Vec<SharedString> = self
            .find_targets(side)
            .iter()
            .map(|editor| editor.read(cx).text(cx))
            .collect();
        let old = self.find_state(side).painted.as_ref();
        if old.is_some_and(|p| p.query == *query && p.texts == texts) {
            return Moved::Nothing;
        }
        let searched = old.is_none_or(|p| p.query != *query || p.texts.len() != texts.len());
        if old.is_none_or(|p| p.query != *query) {
            self.find_state_mut(side).current = 0;
        }
        let counts = texts
            .iter()
            .map(|text| query.matches(text).map_or(0, |found| found.len()))
            .collect();
        self.find_state_mut(side).painted = Some(Painted {
            query: query.clone(),
            texts,
            counts,
        });
        if searched {
            Moved::Search
        } else {
            Moved::Texts
        }
    }

    /// Paints the query's matches and selects the current one.
    fn paint_matches(&self, side: Side, query: &FindQuery, cx: &mut Context<Self>) {
        let mut left = self.find_state(side).current;
        for (editor, count) in self.find_targets(side).into_iter().zip(self.counts(side)) {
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

    fn step_match(&mut self, side: Side, forward: bool, cx: &mut Context<Self>) {
        let query = self.find_state(side).query(cx);
        self.refresh_matches(side, &query, cx);
        let total: usize = self.counts(side).iter().sum();
        if total == 0 {
            return;
        }
        let find = self.find_state_mut(side);
        let step = if forward { 1 } else { total - 1 };
        find.current = (find.current.min(total - 1) + step) % total;
        self.paint_matches(side, &query, cx);
        cx.notify();
    }

    /// The bar, after the pane's documents are up to date; repaints when the query or a text moved.
    /// A typed-in document keeps its caret: its editor marks its own matches after an edit.
    fn find_bar(&mut self, side: Side, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.find_state(side).open || !self.findable(side) {
            return None;
        }
        let query = self.find_state(side).query(cx);
        match self.refresh_matches(side, &query, cx) {
            Moved::Search => self.paint_matches(side, &query, cx),
            Moved::Texts if side == Side::Response => self.paint_matches(side, &query, cx),
            Moved::Texts | Moved::Nothing => {}
        }
        let total: usize = self.counts(side).iter().sum();
        let invalid = !query.text.is_empty() && query.matches("").is_none();
        let counter = if total == 0 {
            t(cx, common::STATE_NO_MATCHES_EMPTY, &[])
        } else {
            let position = self.find_state(side).current.min(total - 1) + 1;
            let args = [
                ("position", Arg::from(position.to_string())),
                ("total", Arg::from(total.to_string())),
            ];
            t(cx, common::MATCH_POSITION_STATUS, &args)
        };
        let labels = kira_editor::find_labels(cx);
        let state = self.find_state(side);
        let options = FindOptions {
            match_case: state.match_case,
            whole_word: state.whole_word,
            regex: state.regex,
        };
        let view = cx.weak_entity();
        let toggled = view.clone();
        let bar = find_bar("http-find", &self.find_state(side).input, counter, labels)
            .options(options, move |option, _, cx| {
                toggled
                    .update(cx, |view, cx| {
                        let find = view.find_state_mut(side);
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
            .on_previous(sided(&view, side, |view, side, cx| {
                view.step_match(side, false, cx);
            }))
            .on_next(sided(&view, side, |view, side, cx| {
                view.step_match(side, true, cx);
            }))
            .on_close(sided(&view, side, |view, side, cx| {
                view.close_find(side, cx)
            }));
        Some(bar.into_any_element())
    }

    fn find_toggle(
        &self,
        side: Side,
        testid: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.findable(side) {
            return None;
        }
        let view = cx.weak_entity();
        let label = t(
            cx,
            match side {
                Side::Request => studio::HTTP_REQUEST_FIND_LABEL,
                Side::Response => studio::HTTP_RESPONSE_FIND_LABEL,
            },
            &[],
        );
        let mut card = kira_ui::overlay::tooltip_card(label);
        // The chord opens the response's bar.
        if side == Side::Response {
            card = card.shortcut(chord(ShortcutId::ViewFind, cx));
        }
        Some(
            action_button(testid)
                .icon("search")
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .pressed(self.find_state(side).open)
                .tooltip(card)
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| view.toggle_find(side, window, cx))
                        .ok();
                })
                .into_any_element(),
        )
    }
}
