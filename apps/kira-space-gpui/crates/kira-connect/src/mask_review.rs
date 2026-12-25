//! Column review: a live column no rule masks and the user did not allow is hidden from the agent.
//! "Allowed" is `mask_review.columns`.

use kira_ui::Fit;
use kira_ui::Height;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::hint;
use kira_ui::controls::tool_button;
use kira_ui::list::list_box;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::Question;
use kira_core::text::t;
use kira_core::view::confirm::ask_view;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::tree_panel::row_height;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::mask::review::{
    ColumnRule, Filter, State, Status, allow, allow_all, applies, effective_filter, rows, shown,
    status, waiting,
};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, detail_section, field_help,
};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleVariant, form_checkbox, search_field, toggle_group,
};
use kira_ui::list::{ListRow, virtual_list};
use kira_wire::Json;
use kira_wire::bridge::{MASK_RULES_SERVICE_REVIEW_COLUMNS, MaskReviewColumnsArgs};
use kira_wire::maskreview::{ListedColumn, Listing};

use crate::file_dialog::FileDialog;
use crate::file_form::note;
use crate::listing::{Listed, Memo};
use crate::paint::{mark, text};
use crate::privacy_tab::kind_button;

/// The listing, the chosen filter and the refresh in flight.
pub(crate) struct ReviewView {
    list: Listed<Listing>,
    filter: Option<Filter>,
    refresh: AsyncAction,
    derived: Memo<DerivedKey, Derived>,
}

/// The listing's address and time, the model revision, the search and the picked filter.
type DerivedKey = (usize, i64, u64, SharedString, Option<Filter>);

#[derive(Default)]
struct Derived {
    lines: Vec<Line>,
    keys: Vec<ListRow>,
    /// Columns no rule masks and nobody allowed.
    open: usize,
}

fn columns_args(id: &str, refresh: bool) -> MaskReviewColumnsArgs {
    MaskReviewColumnsArgs {
        id: id.to_owned(),
        refresh,
    }
}

/// The cached answer; a refresh writes into it.
fn columns_key(id: &str) -> Option<Key<(MaskReviewColumnsArgs,), Listing>> {
    Key::new(
        MASK_RULES_SERVICE_REVIEW_COLUMNS,
        &(columns_args(id, false),),
    )
    .ok()
}

impl ReviewView {
    pub(crate) fn new(
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<FileDialog>,
    ) -> Self {
        Self {
            list: Listed::new(
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_SEARCH_PLACEHOLDER,
                    &[],
                )
                .into(),
                subscriptions,
                window,
                cx,
            ),
            filter: None,
            refresh: AsyncAction::default(),
            derived: Memo::default(),
        }
    }
}

/// One row as the list draws it.
struct Line {
    column: ListedColumn,
    state: State,
    rule_kind: Option<String>,
}

impl FileDialog {
    fn reviewed(&self) -> Vec<String> {
        self.leaf_of(&["mask_review", "columns"])
            .and_then(Json::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn set_reviewed(&mut self, columns: Vec<String>, cx: &mut Context<Self>) {
        let list = columns.into_iter().map(Json::from).collect();
        self.set_leaf(&["mask_review", "columns"], Some(Json::Array(list)), cx);
    }

    fn live_columns(&self, cx: &App) -> Vec<ListedColumn> {
        self.privacy
            .review
            .list
            .query()
            .and_then(|query| query.state(cx).data)
            .map(|listing| listing.columns.clone())
            .unwrap_or_default()
    }

    fn review_switch(&mut self, on: bool, window: &Window, cx: &mut Context<Self>) {
        if on {
            let live = self.live_columns(cx);
            self.set_reviewed(live.into_iter().map(|c| c.r#ref).collect(), cx);
            return;
        }
        let question = Question::danger(
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_OFF_CONFIRM_TITLE,
                &[],
            ),
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_OFF_CONFIRM_BODY,
                &[],
            ),
            t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_OFF_CONFIRM_LABEL,
                &[],
            ),
        );
        ask_view(question, window, cx, |this, _, cx| this.drop_review(cx));
    }

    fn drop_review(&mut self, cx: &mut Context<Self>) {
        self.set_leaf(&["mask_review"], None, cx);
    }

    fn refresh_columns(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.connection_id(cx) else {
            return;
        };
        let Some(key) = columns_key(&id) else {
            return;
        };
        let call = client::call(
            MASK_RULES_SERVICE_REVIEW_COLUMNS,
            (columns_args(&id, true),),
            cx,
        );
        self.privacy.review.refresh.run(
            cx,
            |this| &mut this.privacy.review.refresh,
            |_| call.wait(),
            move |listing, _, cx| client::set(&key, listing, cx),
        );
    }

    pub(crate) fn mask_review(&mut self, kind: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut view = div().flex().flex_col().gap_by(Space::S4);
        let title = t(
            cx,
            studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_TITLE,
            &[],
        );
        let section = move |view: gpui::Div| {
            detail_section(Some("connection-privacy-review"), title, None, view)
        };
        if !applies(kind) {
            view = view.child(note(
                "connection-privacy-review-na",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_NA_BODY,
                    &[],
                ),
            ));
            return section(view);
        }
        let id = self.connection_id(cx);
        if let Some(id) = &id {
            self.privacy.review.list.listen(
                id,
                |id, cx| {
                    let query = Query::new(&columns_key(id)?, Keep::Idle, cx);
                    let watch = query.observe(cx);
                    Some((query, watch))
                },
                cx,
            );
        }
        let state = self
            .privacy
            .review
            .list
            .query()
            .filter(|_| id.is_some())
            .map(|query| query.state(cx));
        let loaded = state
            .as_ref()
            .and_then(|s| s.data)
            .is_some_and(|l| l.applicable);
        let failed = state.as_ref().and_then(|s| s.error).cloned();
        let pending = state.as_ref().is_some_and(|s| s.data.is_none()) && failed.is_none();
        let incomplete = state
            .as_ref()
            .and_then(|s| s.data)
            .map(|l| l.incomplete.clone())
            .unwrap_or_default();
        let derived = self.derived_review(cx);
        let open = derived.open;
        let on = self.leaf_of(&["mask_review"]).is_some();
        let filter = effective_filter(self.privacy.review.filter, open);
        view = view.child(self.review_head(on, loaded, open, id.is_some(), cx));
        let offline = studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_OFFLINE_BODY;
        if id.is_none() || (!pending && failed.is_none() && !loaded) {
            view = view.child(note(
                "connection-privacy-review-offline",
                t(cx, offline, &[]),
            ));
        } else if pending || failed.is_some() {
            let loading = studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_REFRESH_TOOLTIP;
            let retry = |_: &mut Window, cx: &mut App| {
                let method = Prefix::method(MASK_RULES_SERVICE_REVIEW_COLUMNS);
                client::invalidate(&method, cx);
            };
            let read = match &failed {
                Some(error) => query_failed(error, retry),
                None => QueryState::Loading,
            };
            let state = query_state(QueryVariant::Inline, read, cx)
                .loading_label(t(cx, loading, &[]))
                .error_label(t(cx, offline, &[]))
                .error_testid("connection-privacy-review-offline");
            view = view.child(state.element());
        } else {
            view = view.child(self.review_bar(filter, on, open, cx));
            view = view.child(self.review_list(derived, on, cx));
            if !incomplete.is_empty() {
                view = view.child(note(
                    "connection-privacy-review-truncated",
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_TRUNCATED_BODY,
                        &[("limit", incomplete.into())],
                    ),
                ));
            }
        }
        section(view)
    }

    /// The switch, what it leaves waiting, and the refresh button.
    fn review_head(
        &self,
        on: bool,
        loaded: bool,
        open: usize,
        saved: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let summary = match status(on, loaded, open) {
            Status::Off => t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_OFF_STATUS,
                &[],
            ),
            Status::Done => t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_DONE_STATUS,
                &[],
            ),
            Status::Waiting(count) => t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_WAITING_STATUS,
                &[("count", count.into())],
            ),
        };
        let refresh = cx.listener(|this, _: &(), _, cx| this.refresh_columns(cx));
        div()
            .flex()
            .flex_col()
            .gap_by(Space::S4)
            .child(
                div()
                    .flex()
                    .flex_col()
                    // No gap: the box makes this row as tall as web's label and its gap.
                    .child(
                        form_checkbox(
                            "connection-privacy-review-on",
                            t(
                                cx,
                                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_SWITCH_LABEL,
                                &[],
                            ),
                        )
                        .field_label()
                        .checked(on)
                        .disabled(self.form.undecodable || (!on && (!loaded || !saved)))
                        .on_change(move |on, window, cx| {
                            this.update(cx, |this, cx| this.review_switch(on, window, cx))
                                .ok();
                        }),
                    )
                    .child(
                        div()
                            .pl(Height::Inline.px() + Space::S3.px())
                            .child(field_help(t(
                                cx,
                                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_SWITCH_DESCRIPTION,
                                &[],
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S4)
                    .child(
                        div()
                            .flex_1()
                            .child(note("connection-privacy-review-status", summary)),
                    )
                    .child(
                        tool_button(
                            "connection-privacy-review-refresh",
                            "refresh",
                            t(
                                cx,
                                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_REFRESH_TOOLTIP,
                                &[],
                            ),
                        )
                        .variant(ButtonVariant::Ghost)
                        .disabled(!saved)
                        .pending(self.privacy.review.refresh.pending())
                        .on_press(move |window, cx| refresh(&(), window, cx)),
                    ),
            )
            .into_any_element()
    }

    /// Search, the waiting or all filter, and "allow all".
    fn review_bar(
        &self,
        filter: Filter,
        on: bool,
        open: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = |value: &'static str, label: String| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        };
        let items = vec![
            item(
                "pending",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_FILTER_WAITING_OPTION,
                    &[],
                ),
            ),
            item(
                "all",
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_FILTER_ALL_OPTION,
                    &[],
                ),
            ),
        ];
        let selected = if filter == Filter::All {
            "all"
        } else {
            "pending"
        };
        let this = cx.entity().downgrade();
        let all = cx.listener(|this, _: &(), _, cx| {
            let live = this.live_columns(cx);
            let next = allow_all(&this.reviewed(), &live);
            this.set_reviewed(next, cx);
        });
        div()
            .flex()
            .items_center()
            .gap_by(Space::S4)
            .child(
                search_field(
                    "connection-privacy-review-search",
                    &self.privacy.review.list.search,
                    t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_SEARCH_PLACEHOLDER,
                        &[],
                    ),
                    t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
                )
                .fit(Fit::Grow),
            )
            .child(
                toggle_group(
                    "connection-privacy-review-filter",
                    items,
                    vec![selected.into()],
                )
                .variant(ToggleVariant::Outline)
                .size(ToggleSize::Kira)
                .on_change(move |values, _, cx| {
                    let Some(value) = values.first() else {
                        return;
                    };
                    let next = if value.as_ref() == "all" {
                        Filter::All
                    } else {
                        Filter::Pending
                    };
                    this.update(cx, |this, cx| {
                        this.privacy.review.filter = Some(next);
                        cx.notify();
                    })
                    .ok();
                }),
            )
            .child(
                action_button("connection-privacy-review-allow-all")
                    .label(t(
                        cx,
                        studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_ALLOW_ALL_LABEL,
                        &[],
                    ))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::Kira)
                    .disabled(!on || open == 0 || self.form.undecodable)
                    .on_press(move |window, cx| all(&(), window, cx)),
            )
            .into_any_element()
    }

    /// The rows as listed, filtered and searched.
    fn derived_review(&mut self, cx: &mut Context<Self>) -> Rc<Derived> {
        let search = self.privacy.review.list.search.read(cx).value();
        let listing = self
            .privacy
            .review
            .list
            .query()
            .filter(|_| self.connection_id(cx).is_some())
            .and_then(|query| query.state(cx).data);
        let stamp = listing.map_or((0, 0), |l| (std::ptr::from_ref(l).addr(), l.checked_at));
        let picked = self.privacy.review.filter;
        let key = (stamp.0, stamp.1, self.form.revision, search.clone(), picked);
        if let Some(held) = self.privacy.review.derived.held(&key) {
            return held;
        }
        let rules = self.rules();
        let covering: Vec<ColumnRule<'_>> = rules
            .iter()
            .filter_map(|r| {
                Some(ColumnRule {
                    column: r["column"].as_str()?,
                    kind: r["kind"].as_str().unwrap_or_default(),
                })
            })
            .collect();
        let live = listing.map_or(&[][..], |l| l.columns.as_slice());
        let all = rows(live, &covering, &self.reviewed());
        let open = waiting(&all);
        let lines: Vec<Line> = shown(&all, effective_filter(picked, open), &search)
            .into_iter()
            .map(|r| Line {
                column: r.column.clone(),
                state: r.state,
                rule_kind: r.rule_kind.map(str::to_owned),
            })
            .collect();
        let keys = lines
            .iter()
            .map(|l| ListRow::new(l.column.r#ref.clone(), "connection-privacy-review-row"))
            .collect();
        let derived = Derived { lines, keys, open };
        self.privacy.review.derived.keep(key, derived)
    }

    fn review_list(&self, derived: Rc<Derived>, on: bool, cx: &mut Context<Self>) -> AnyElement {
        if derived.lines.is_empty() {
            return mark(
                "connection-privacy-review-list",
                div().child(hint(t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_EMPTY_EMPTY,
                    &[],
                ))),
            )
            .into_any_element();
        }
        let height = row_height(cx);
        let keys = derived.keys.clone();
        let count = keys.len();
        let this = cx.entity().downgrade();
        let list = virtual_list(
            "connection-privacy-review-list",
            keys,
            height,
            move |at, _, cx| {
                let line = &derived.lines[at.index];
                this.update(cx, |this, cx| this.review_line(line, on, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            },
        );
        list_box("connection-privacy-review-box", Height::ListTall)
            .virtual_rows(list, count, height)
            .into_any_element()
    }

    /// Allows or takes back one column.
    fn allow_button(
        &self,
        testid: &'static str,
        label: String,
        column_ref: &str,
        allowed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let press = cx.listener(move |this, column_ref: &String, _, cx| {
            let next = allow(&this.reviewed(), column_ref, allowed);
            this.set_reviewed(next, cx);
        });
        let column_ref = column_ref.to_owned();
        action_button(testid)
            .focus_key(format!("{testid}-{column_ref}"))
            .label(label)
            .variant(if allowed {
                ButtonVariant::DialogApprove
            } else {
                ButtonVariant::Dialog
            })
            .size(ButtonSize::Kira)
            .disabled(self.form.undecodable)
            .on_press(move |window, cx| press(&column_ref, window, cx))
            .into_any_element()
    }

    fn review_line(&mut self, line: &Line, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let column = &line.column;
        let key = column.r#ref.clone();
        let (state_name, variant, message) = match line.state {
            State::Masked => (
                "masked",
                BadgeVariant::Ok,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_MASKED_STATUS,
            ),
            State::Reviewed => (
                "reviewed",
                BadgeVariant::Default,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_ALLOWED_STATUS,
            ),
            State::Pending => (
                "pending",
                BadgeVariant::Warn,
                if on {
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_HIDDEN_STATUS
                } else {
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_UNMASKED_STATUS
                },
            ),
        };
        let mut label = t(cx, message, &[]);
        if let Some(kind) = &line.rule_kind {
            label = format!("{label} · {kind}");
        }
        let mut row = div()
            .flex()
            .items_center()
            .gap_by(Space::S4)
            .pad_x(Space::S4)
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_data()
                    .child(text(key.clone())),
            )
            .child(hint(column.data_type.clone()))
            .child(
                badge("connection-privacy-review-state")
                    .variant(variant)
                    .label(label),
            );
        if line.state == State::Pending && on {
            let label = t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_ALLOW_LABEL, &[]);
            row = row.child(self.allow_button(
                "connection-privacy-review-allow",
                label,
                &key,
                true,
                cx,
            ));
        }
        if line.state == State::Reviewed {
            let label = t(
                cx,
                studio::PROJECT_CONNECTION_DIALOG_PRIVACY_REVIEW_UNDO_LABEL,
                &[],
            );
            row = row.child(self.allow_button(
                "connection-privacy-review-undo",
                label,
                &key,
                false,
                cx,
            ));
        }
        if line.state == State::Pending {
            let name = column.column.clone();
            row = row.child(kind_button(
                "connection-privacy-review-mask-as",
                format!("connection-privacy-review-mask-as-{key}"),
                t(
                    cx,
                    studio::PROJECT_CONNECTION_DIALOG_PRIVACY_MASK_AS_LABEL,
                    &[],
                ),
                false,
                Rc::new(move |this, kind, cx| this.add_rule(&name, kind, cx)),
                self.form.undecodable,
                cx,
            ));
        }
        mark("connection-privacy-review-row", row)
            .data("ref", key)
            .data("review-state", state_name)
            .into_any_element()
    }
}
