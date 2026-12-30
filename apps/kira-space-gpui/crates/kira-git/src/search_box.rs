//! The commit search row: an input, its options and the results under it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, EventEmitter,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Role,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::v_flex;
use kira_core::clock::Clock;
use kira_core::text::short_sha;
use kira_core::text::{t, toggle_items};
use kira_git_state::search::{SearchField, SearchQuery, SearchScope};
use kira_git_state::search_state::{CommitHit, MIN_TAIL_QUERY_LENGTH, RefHit, Search};
use kira_git_state::session::GitSession;
use kira_i18n::messages::catalog::{common, git, workbench};
use kira_i18n::{Arg, Translator, format};
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::Press;
use kira_ui::controls::clipped;
use kira_ui::controls::muted;
use kira_ui::controls::{ButtonSize, ButtonVariant, InlineKind, action_button, inline_state};
use kira_ui::forms::section_heading;
use kira_ui::forms::{ToggleSize, ToggleVariant, search_field, single_pick};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::autocomplete::{AutocompleteState, Reply};
use kira_ui::overlay::surface::drop_panel;
use kira_ui::overlay::{OptionState, option_row};
use kira_ui::scale::Height;
use kira_ui::scale::LIST_MAX_H;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;

/// Rows a section draws; the rest is counted.
const SECTION_CAP: usize = 50;

pub(crate) enum SearchEvent {
    /// Show this commit.
    Select(String),
    /// A toggle or the scope changed.
    Options,
    Close,
}

#[derive(Clone)]
enum Hit {
    Ref(Box<RefHit>),
    Commit(CommitHit),
}

impl Hit {
    /// A tag points at the commit it was made on, not at its own object.
    fn sha(&self) -> &str {
        match self {
            Self::Ref(hit) => hit
                .row
                .peeled_object_id
                .as_deref()
                .unwrap_or(&hit.row.object_id),
            Self::Commit(hit) => &hit.sha,
        }
    }
}

struct Section {
    title: String,
    hits: Vec<Hit>,
    hidden: usize,
}

fn section(title: String, hits: Vec<Hit>) -> Option<Section> {
    let hidden = hits.len().saturating_sub(SECTION_CAP);
    let hits: Vec<Hit> = hits.into_iter().take(SECTION_CAP).collect();
    (!hits.is_empty()).then_some(Section {
        title,
        hits,
        hidden,
    })
}

pub(crate) struct SearchBox {
    search: Entity<Search>,
    input: Entity<InputState>,
    cursor: AutocompleteState,
    /// The dropdown was closed; a new query reopens it.
    dismissed: bool,
    translator: Translator,
    /// Where the row was last drawn: a press in it is not one outside the results.
    row_bounds: Rc<Cell<Bounds<Pixels>>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<SearchEvent> for SearchBox {}

impl SearchBox {
    pub(crate) fn new(
        session: &Entity<GitSession>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = session.read(cx).search.clone();
        let value = search.read(cx).query().text.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let changed = cx.subscribe(&input, |this: &mut Self, input, event, cx| {
            if matches!(event, InputEvent::Change) {
                let value = input.read(cx).value().to_string();
                this.change(cx, |query| query.text = value);
            }
        });
        let published = cx.observe(&search, |_, _, cx| cx.notify());
        Self {
            search,
            input,
            cursor: AutocompleteState::default(),
            dismissed: false,
            translator: Translator::new(Clock::locale(cx).clone()),
            row_bounds: Rc::default(),
            _subscriptions: [changed, published],
        }
    }

    pub(crate) fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(crate) fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.input
            .read(cx)
            .presentation()
            .focus_handle()
            .is_focused(window)
    }

    /// Drops the query with the row; the toggles stay.
    pub(crate) fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.search.update(cx, |search, cx| search.clear(cx));
        self.cursor = AutocompleteState::default();
        self.dismissed = false;
    }

    /// Edits the query; a changed one drops the arrow cursor and reopens the dropdown.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut SearchQuery)) {
        let mut query = self.search.read(cx).query().clone();
        edit(&mut query);
        if &query == self.search.read(cx).query() {
            return;
        }
        self.cursor = AutocompleteState::default();
        self.dismissed = false;
        let options = |q: &SearchQuery| (q.case_sensitive, q.whole_word, q.regex, q.scope);
        let toggled = options(&query) != options(self.search.read(cx).query());
        self.search
            .update(cx, |search, cx| search.set_query(query, cx));
        if toggled {
            cx.emit(SearchEvent::Options);
        }
        cx.notify();
    }

    fn sections(&self, cx: &App) -> Vec<Section> {
        let search = self.search.read(cx);
        let scope = search.query().scope;
        let mut sections = Vec::new();
        if scope != SearchScope::Commits {
            let hits = search.ref_hits(cx);
            for (kind, title) in [
                ("branch", common::MODULE_BRANCHES_LABEL),
                ("remoteBranch", git::PICKER_REMOTE_BRANCHES_LABEL),
                ("tag", git::TAG_LIST_LABEL),
            ] {
                let of_kind = hits
                    .iter()
                    .filter(|hit| hit.row.kind == kind)
                    .map(|hit| Hit::Ref(Box::new(hit.clone())))
                    .collect();
                sections.extend(section(t(cx, title, &[]), of_kind));
            }
        }
        if scope != SearchScope::Refs {
            let hits = search.hits().iter().cloned().map(Hit::Commit).collect();
            sections.extend(section(t(cx, common::MODULE_COMMITS_LABEL, &[]), hits));
        }
        sections
    }

    fn options(&self, cx: &App) -> Vec<Hit> {
        self.sections(cx).into_iter().flat_map(|s| s.hits).collect()
    }

    fn visible(&self, cx: &App) -> bool {
        let search = self.search.read(cx);
        !self.dismissed && search.error().is_none() && !search.query().text.is_empty()
    }

    fn select(&mut self, hit: &Hit, cx: &mut Context<Self>) {
        self.dismissed = true;
        cx.emit(SearchEvent::Select(hit.sha().to_owned()));
        cx.notify();
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let sha = self.search.update(cx, |search, cx| {
            if back {
                search.previous(cx);
            } else {
                search.next(cx);
            }
            search.active_hit().map(|hit| hit.sha.clone())
        });
        if let Some(sha) = sha {
            cx.emit(SearchEvent::Select(sha));
        }
    }

    /// Enter takes the arrowed row, else steps the commit matches. Escape closes the dropdown,
    /// then clears the query.
    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let shown = self.visible(cx);
        match key {
            "up" | "down" if shown => {
                let len = self.options(cx).len();
                if self.cursor.key(len, key) != Reply::Moved {
                    return;
                }
                cx.notify();
            }
            "enter" => match self.cursor.selected.filter(|_| shown) {
                Some(at) => {
                    if let Some(hit) = self.options(cx).get(at).cloned() {
                        self.select(&hit, cx);
                    }
                }
                None => self.step(event.keystroke.modifiers.shift, cx),
            },
            "escape" if shown => {
                self.dismissed = true;
                cx.notify();
            }
            "escape" if !self.search.read(cx).query().text.is_empty() => {
                cx.emit(SearchEvent::Close);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn count_label(&self, cx: &App) -> Option<String> {
        let search = self.search.read(cx);
        let query = search.query();
        if query.text.is_empty() || search.error().is_some() || query.scope == SearchScope::Refs {
            return None;
        }
        let (n, exact) = search.match_count();
        if n == 0 {
            return Some(t(cx, common::STATE_NO_MATCHES_EMPTY, &[]));
        }
        let position = search.active_index().map_or(1, |at| at + 1).to_string();
        let total = if exact {
            n.to_string()
        } else {
            format!("{n}+")
        };
        Some(t(
            cx,
            common::MATCH_POSITION_STATUS,
            &[
                ("position", Arg::from(position.as_str())),
                ("total", Arg::from(total.as_str())),
            ],
        ))
    }

    fn row(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.search.read(cx).query().clone();
        let value = query.text.clone();
        let value_empty = value.is_empty();
        let label = t(cx, common::ACTION_SEARCH_LABEL, &[]);
        let field = mark(
            "search-field",
            div().w_full().max_w(Width::W50.px()).child(search_field(
                "search-box",
                &self.input,
                label.clone(),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            )),
        )
        .text_input(value)
        .role(Role::ComboBox, label)
        .focus(self.input.read(cx).presentation().focus_handle());
        let field = match self.cursor.selected.filter(|_| !value_empty) {
            Some(at) => field.active_descendant(&format!("search-option-{at}")),
            None => field,
        };
        let mut row = kira_ui::row(Space::S2)
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .child(mark("search-input", div().flex_1().min_w_0().child(field)));
        let toggles = [
            (
                "search-toggle-case",
                "case-sensitive",
                query.case_sensitive,
                workbench::SEARCH_MATCH_CASE_LABEL,
            ),
            (
                "search-toggle-whole-word",
                "whole-word",
                query.whole_word,
                workbench::SEARCH_WHOLE_WORD_LABEL,
            ),
            (
                "search-toggle-regex",
                "regex",
                query.regex,
                workbench::SEARCH_REGEX_LABEL,
            ),
        ];
        for (id, glyph, on, label) in toggles {
            let this = cx.entity().downgrade();
            row = row.child(
                action_button(id)
                    .size(ButtonSize::KiraIcon)
                    .icon(glyph)
                    .name(t(cx, label, &[]))
                    .pressed(on)
                    .on_press(move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.change(cx, |query| match glyph {
                                "case-sensitive" => query.case_sensitive = !on,
                                "whole-word" => query.whole_word = !on,
                                _ => query.regex = !on,
                            });
                        })
                        .ok();
                    }),
            );
        }
        let scopes = [
            ("both", git::SEARCH_SCOPE_BOTH_OPTION),
            ("commits", common::MODULE_COMMITS_LABEL),
            ("refs", git::COMMON_REFS_LABEL),
        ];
        let items = toggle_items(&scopes, cx);
        let chosen = match query.scope {
            SearchScope::Both => "both",
            SearchScope::Commits => "commits",
            SearchScope::Refs => "refs",
        };
        let this = cx.entity().downgrade();
        row = row.child(
            single_pick("search-scope", items, chosen, move |value, _, cx| {
                let scope = match value.as_ref() {
                    "commits" => SearchScope::Commits,
                    "refs" => SearchScope::Refs,
                    _ => SearchScope::Both,
                };
                this.update(cx, |this, cx| {
                    this.change(cx, |query| query.scope = scope);
                })
                .ok();
            })
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::Sm),
        );
        if let Some(count) = self.count_label(cx) {
            row = row.child(mark("search-count", muted(count).whitespace_nowrap()));
        }
        let this = cx.entity().downgrade();
        row.child(
            action_button("search-close-button")
                .size(ButtonSize::KiraIcon)
                .icon("close")
                .name(t(cx, common::ACTION_CLOSE_SEARCH_LABEL, &[]))
                .on_press(move |_, cx| {
                    this.update(cx, |_, cx| cx.emit(SearchEvent::Close)).ok();
                }),
        )
        .into_any_element()
    }

    fn field_label(&self, fields: &[SearchField], cx: &App) -> Option<String> {
        let search = self.search.read(cx);
        let short = search.change_request_short(cx);
        let params = [("changeRequestShort", Arg::from(short.as_str()))];
        let names: Vec<String> = fields
            .iter()
            .filter_map(|field| {
                let message = match field {
                    SearchField::Subject | SearchField::RefName => return None,
                    SearchField::Body => common::BODY_LABEL,
                    SearchField::AuthorName => common::FIELD_AUTHOR_LABEL,
                    SearchField::AuthorEmail => git::SEARCH_FIELD_AUTHOR_EMAIL_LABEL,
                    SearchField::CommitterName => git::COMMIT_COMMITTER_LABEL,
                    SearchField::CommitterEmail => git::SEARCH_FIELD_COMMITTER_EMAIL_LABEL,
                    SearchField::Sha => git::SEARCH_FIELD_SHA_LABEL,
                    SearchField::TagAnnotation => git::SEARCH_FIELD_TAG_MESSAGE_LABEL,
                    SearchField::ChangeRequestNumber => {
                        git::SEARCH_FIELD_CHANGE_REQUEST_NUMBER_LABEL
                    }
                    SearchField::ChangeRequestTitle => git::SEARCH_FIELD_CHANGE_REQUEST_TITLE_LABEL,
                };
                Some(t(cx, message, &params))
            })
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    fn option(&self, at: usize, hit: Hit, cx: &mut Context<Self>) -> AnyElement {
        let on = self.cursor.selected == Some(at);
        let muted = |content: String| muted(content).flex_none();
        let (mut body, fields, name) = match &hit {
            Hit::Ref(found) => {
                let glyph = match found.row.kind.as_str() {
                    "branch" => "git-branch",
                    "remoteBranch" => "cloud",
                    _ => "tag",
                };
                let name = found.row.short_name.clone();
                let body = vec![
                    icon(glyph).into_any_element(),
                    clipped(name.clone()).flex_1().into_any_element(),
                ];
                (body, &found.fields, name)
            }
            Hit::Commit(found) => {
                let short = short_sha(&found.sha).to_owned();
                let age = format::age_compact(
                    &self.translator,
                    found.author_time,
                    Clock::now(cx).as_millisecond(),
                );
                let body = vec![
                    muted(short).into_any_element(),
                    clipped(found.subject.clone()).flex_1().into_any_element(),
                    muted(found.author_name.clone()).into_any_element(),
                    muted(age).into_any_element(),
                ];
                (body, &found.fields, found.subject.clone())
            }
        };
        if let Some(label) = self.field_label(fields, cx) {
            body.push(muted(label).into_any_element());
        }
        let state = OptionState {
            active: on,
            ..OptionState::default()
        };
        let weak = cx.weak_entity();
        let pick: Press = Rc::new(move |_, cx| {
            weak.update(cx, |this, cx| this.select(&hit, cx)).ok();
        });
        let row = option_row(("search-option", at), state, Some(pick))
            .gap_by(Space::S2)
            .w_full()
            .tall(Height::Row)
            .pad_x(Space::S4)
            .children(body)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                // Enter picks the row under the pointer, as in every popup list.
                if *over && this.cursor.selected != Some(at) {
                    this.cursor.selected = Some(at);
                    cx.notify();
                }
            }));
        mark("search-option", row)
            .selected(on)
            .role(Role::ListBoxOption, name)
            .into_any_element()
    }

    /// What the search says under its rows: the history not asked, not all of it, or failed.
    fn footers(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let search = self.search.read(cx);
        let note = |id: &'static str, content: String| {
            mark(id, muted(content).pad_x(Space::S4).pad_y(Space::S1)).into_any_element()
        };
        let mut out = Vec::new();
        if search.tail_stale() {
            let content = t(cx, git::SEARCH_TAIL_STALE_HINT, &[]);
            out.push(note("search-tail-stale", content));
        }
        if let Some((scanned, loaded)) = search.loaded_partial(cx) {
            let scanned = scanned.to_string();
            let content = t(
                cx,
                git::SEARCH_LOADED_FOOTER_STATUS,
                &[
                    ("scanned", Arg::from(scanned.as_str())),
                    ("count", Arg::Count(i64::from(loaded))),
                ],
            );
            out.push(note("search-loaded-footer", content));
        }
        let tail = search.tail();
        if let Some(tail) = tail.filter(|tail| tail.kind == "ok" && tail.truncated) {
            let count = tail.total - tail.hits.len() as i64;
            let content = t(
                cx,
                git::SEARCH_TAIL_FOOTER_STATUS,
                &[("count", Arg::Count(count))],
            );
            out.push(note("search-tail-footer", content));
        }
        let notice = match tail.filter(|tail| tail.kind == "invalidPattern") {
            Some(tail) => Some(tail.message.clone()),
            None => search.tail_error().map(|error| {
                t(
                    cx,
                    git::SEARCH_TAIL_FAILED_ERROR,
                    &[("error", Arg::from(error))],
                )
            }),
        };
        if let Some(notice) = notice {
            out.push(note("search-tail-notice", notice));
        }
        let ask = search.query().scope != SearchScope::Refs
            && search.query().text.encode_utf16().count() >= MIN_TAIL_QUERY_LENGTH
            && tail.is_none()
            && search.tail_skipped(cx);
        if ask {
            let this = cx.entity().downgrade();
            out.push(
                action_button("search-body-button")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("search")
                    .align_start()
                    .label(t(cx, git::SEARCH_BODY_SEARCH_LABEL, &[]))
                    .on_press(move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.search.update(cx, |search, cx| search.run_tail(cx));
                        })
                        .ok();
                    })
                    .into_any_element(),
            );
        }
        out
    }

    fn panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.search.read(cx).error().map(str::to_owned);
        if let Some(error) = error {
            // The engine names the compiled source; only the kind is worth saying.
            let said = error
                .rsplit_once(": ")
                .map_or(error.as_str(), |(_, said)| said);
            let line = inline_state(InlineKind::Error)
                .marked("search-error")
                .child(text(said.to_owned()));
            return Some(line.into_any_element());
        }
        if !self.visible(cx) {
            return None;
        }
        let sections = self.sections(cx);
        let empty = sections.is_empty();
        let mut list = v_flex().id("search-listbox").role(Role::ListBox);
        if self.search.read(cx).searching() {
            list = list.child(
                inline_state(InlineKind::Loading)
                    .marked("search-status")
                    .child(text(t(cx, common::SEARCHING_LOADING, &[]))),
            );
        }
        let mut at = 0;
        for section in sections {
            let count = text(section.hits.len().to_string());
            list = list.child(
                section_heading(section.title)
                    .justify_between()
                    .child(count),
            );
            for hit in section.hits {
                list = list.child(self.option(at, hit, cx));
                at += 1;
            }
            if section.hidden > 0 {
                let hidden = t(
                    cx,
                    git::SEARCH_HIDDEN_HINT,
                    &[("count", Arg::Count(section.hidden as i64))],
                );
                list = list.child(inline_state(InlineKind::Empty).child(text(hidden)));
            }
        }
        if empty {
            let none = t(cx, common::STATE_NO_MATCHES_EMPTY, &[]);
            list = list.child(inline_state(InlineKind::Empty).child(text(none)));
        }
        let label = t(cx, common::SEARCH_RESULTS_ARIA, &[]);
        let list = mark("search-listbox", list).role(Role::ListBox, label);
        let body = v_flex()
            .id("search-results-scroll")
            .max_h(px(LIST_MAX_H))
            .overflow_y_scroll()
            .child(list)
            .children(self.footers(cx))
            .thumbs();
        Some(mark("search-results", body).into_any_element())
    }
}

impl Render for SearchBox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = self.row(cx);
        let shown = self.visible(cx);
        let close = cx.weak_entity();
        let panel = self.panel(cx).map(|panel| {
            let panel = drop_panel(Space::S4, Width::W120, panel);
            // The error line stays while its query does.
            if !shown {
                return panel;
            }
            panel.keep(self.row_bounds.clone()).on_close(move |_, cx| {
                close
                    .update(cx, |this, cx| {
                        this.dismissed = true;
                        cx.notify();
                    })
                    .ok();
            })
        });
        let held = self.row_bounds.clone();
        let row = div()
            .on_children_prepainted(move |drawn, _, _| {
                if let Some(bounds) = drawn.first() {
                    held.set(*bounds);
                }
            })
            .child(row);
        div()
            .id("search-row")
            .relative()
            .flex_none()
            .capture_key_down(cx.listener(Self::on_key))
            .child(row)
            .children(panel)
    }
}
