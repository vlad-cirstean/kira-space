//! The review window of a pull: the changed units by module, the diff of the chosen one, and the
//! conflict choices Pull sends with the single-use token.

use crate::field_error;
use kira_core::text::short_sha;
use kira_ui::Ground;
use kira_ui::ScrollThumbs as _;
use kira_ui::column;
use kira_ui::controls::data_text;
use kira_ui::controls::muted;
use kira_ui::controls::muted_sm;
use kira_ui::forms::section_heading;
use kira_ui::grow;
use kira_ui::list::{RowLook, list_row};
use kira_ui::pane_root;
use kira_ui::panel::{ToolbarKind, toolbar};
use kira_ui::scale::Space;
use kira_ui::spacer;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Side, ruled, title_band};
use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div,
};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::text::{t, toggle_items};
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_editor::{DiffView, EditorLanguage};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, empty_state, error_alert,
};
use kira_ui::forms::{ToggleSize, form_checkbox, single_pick};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::colours;
use kira_wire::bridge::{
    CONFIG_SYNC_SERVICE_APPLY, CONFIG_SYNC_SERVICE_CLOSE_REVIEW, CONFIG_SYNC_SERVICE_PREVIEW,
    CONFIG_SYNC_SERVICE_SET_DEACTIVATED, ConfigSyncApplyArgs, ConfigSyncDeactivateArgs,
};
use kira_wire::configsync::{Preview, Row};

use super::module_label;

pub(crate) struct ReviewWindow {
    preview: Option<Query<Preview>>,
    /// The chosen side of each conflicting row; unlisted is mine.
    choices: BTreeMap<String, String>,
    selected: String,
    /// The diff of the chosen row's file, kept while that file stays chosen.
    diff: Option<ShownDiff>,
    /// Pull and Deactivate each have their own, or a Deactivate would drop the pull's answer.
    pulling: AsyncAction,
    deactivating: AsyncAction,
    _subscriptions: Vec<Subscription>,
}

struct ShownDiff {
    /// Module and file.
    key: (String, String),
    /// Current and after, as the view holds them.
    texts: (String, String),
    view: Entity<DiffView>,
}

/// The key `SetDeactivated` takes: the file, or file#entry.
fn unit_key(row: &Row) -> String {
    if row.entry.is_empty() {
        row.file.clone()
    } else {
        format!("{}#{}", row.file, row.entry)
    }
}

fn kind_label(kind: &str) -> Message {
    match kind {
        "add" => common::ACTION_ADD_LABEL,
        "modify" => space::CONFIG_SYNC_KIND_MODIFY_LABEL,
        "delete" => common::ACTION_DELETE_LABEL,
        "conflict" => space::ADE_BOARD_BRANCH_TAG_CONFLICT_LABEL,
        "blocked" => space::COMMON_STATUS_BLOCKED_STATUS,
        "unmatched" => space::CONFIG_SYNC_KIND_UNMATCHED_LABEL,
        _ => common::DIFF_UNCHANGED_ROW_STATUS,
    }
}

fn kind_badge(kind: &str) -> BadgeVariant {
    match kind {
        "add" => BadgeVariant::Ok,
        "modify" => BadgeVariant::Warn,
        "delete" | "conflict" | "blocked" => BadgeVariant::Error,
        _ => BadgeVariant::Default,
    }
}

fn close(cx: &App) {
    let call = client::call(CONFIG_SYNC_SERVICE_CLOSE_REVIEW, [], cx);
    kira_core::log::fire(call, "configSync", "cannot close the review window", cx);
}

impl ReviewWindow {
    pub(crate) fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let preview = Key::new(CONFIG_SYNC_SERVICE_PREVIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let _subscriptions = preview.iter().map(|q| q.observe(cx)).collect();
        Self {
            preview,
            choices: BTreeMap::new(),
            selected: String::new(),
            diff: None,
            pulling: AsyncAction::default(),
            deactivating: AsyncAction::default(),
            _subscriptions,
        }
    }

    /// The rows a review is about: every change, and the units kept out.
    fn rows(preview: &Preview) -> Vec<Row> {
        preview
            .rows
            .iter()
            .filter(|row| row.kind != "unchanged" || row.deactivated)
            .cloned()
            .collect()
    }

    fn deactivate(&mut self, row: &Row, off: bool, cx: &mut Context<Self>) {
        let args = ConfigSyncDeactivateArgs {
            module: row.module.clone(),
            unit: unit_key(row),
            off,
        };
        let call = client::call(CONFIG_SYNC_SERVICE_SET_DEACTIVATED, (args,), cx);
        self.deactivating.run_latest(
            cx,
            |this| &mut this.deactivating,
            move |cx| {
                held(cx, call.wait(), |result, cx| {
                    if result.is_ok() {
                        client::invalidate(&Prefix::method(CONFIG_SYNC_SERVICE_PREVIEW), cx);
                    }
                })
            },
            |_, _, _| {},
        );
    }

    fn pull(&mut self, token: String, rows: &[Row], cx: &mut Context<Self>) {
        let choices = rows
            .iter()
            .filter(|row| row.kind == "conflict")
            .map(|row| {
                let side = self.choices.get(&row.id).cloned();
                (row.id.clone(), side.unwrap_or_else(|| "mine".to_owned()))
            })
            .collect();
        let call = client::call(
            CONFIG_SYNC_SERVICE_APPLY,
            (ConfigSyncApplyArgs { token, choices },),
            cx,
        );
        self.pulling.run(
            cx,
            |this| &mut this.pulling,
            move |cx| held(cx, call.wait(), |_, _| {}),
            |_, _, cx| close(cx),
        );
        cx.notify();
    }

    fn unit(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let id = row.id.clone();
        let selected = self.selected == id;
        let repo = if row.repo.is_empty() {
            &row.origin
        } else {
            &row.repo
        };
        let muted = |content: String| muted(content).truncate();
        let mut head =
            kira_ui::row(Space::S2).child(data_text(unit_key(row)).flex_1().min_w_0().truncate());
        if row.runs_commands {
            head = head.child(mark(
                "config-sync-row-runs",
                div().child(
                    badge("config-sync-row-runs-badge")
                        .variant(BadgeVariant::Warn)
                        .child(text(t(cx, space::CONFIG_SYNC_ROW_RUNS_COMMANDS_LABEL, &[]))),
                ),
            ));
        }
        head = head.child(
            badge(format!("config-sync-row-kind-{id}"))
                .variant(kind_badge(&row.kind))
                .child(text(t(cx, kind_label(&row.kind), &[]))),
        );
        let weak = cx.weak_entity();
        let pick = id.clone();
        let press = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.selected = pick.clone();
                cx.notify();
            })
            .ok();
        };
        let mut lines = column(Space::S1).child(head);
        if !repo.is_empty() {
            lines = lines.child(mark(
                format!("config-sync-row-repo-{id}"),
                muted(repo.clone()),
            ));
        }
        if !row.problem.is_empty() {
            lines = lines.child(field_error(
                format!("config-sync-row-problem-{id}"),
                row.problem.clone(),
            ));
        }
        if !row.unset_secrets.is_empty() {
            let names = [("names", row.unset_secrets.join(", ").into())];
            lines = lines.child(muted(t(
                cx,
                space::CONFIG_SYNC_ROW_UNSET_SECRETS_HINT,
                &names,
            )));
        }
        let select = list_row(format!("config-sync-select-{id}"), unit_key(row))
            .focus_key(SharedString::from(format!("config-sync-select:{id}")))
            .inset(Space::S0)
            .look(RowLook {
                ring: true,
                plain_cursor: true,
                ..RowLook::default()
            })
            .body(lines)
            .on_press(press)
            .data("pressed", selected.to_string());

        let mut controls = kira_ui::row(Space::S3);
        if row.kind == "conflict" {
            let items = toggle_items(
                &[
                    ("mine", space::CONFIG_SYNC_ROW_MINE_OPTION),
                    ("shared", space::CONFIG_SYNC_ROW_SHARED_OPTION),
                ],
                cx,
            );
            let chosen = self.choices.get(&id).map_or("mine", String::as_str);
            let (weak, key) = (cx.weak_entity(), id.clone());
            controls = controls.child(
                single_pick(
                    format!("config-sync-choice-{id}"),
                    items,
                    chosen.to_owned(),
                    move |side, _, cx| {
                        weak.update(cx, |this, cx| {
                            this.choices.insert(key.clone(), side.to_string());
                            cx.notify();
                        })
                        .ok();
                    },
                )
                .size(ToggleSize::Kira),
            );
        }
        if row.kind != "unmatched" {
            let (weak, held) = (cx.weak_entity(), row.clone());
            let label = t(cx, space::CONFIG_SYNC_ROW_DEACTIVATE_LABEL, &[]);
            controls = controls.child(spacer()).child(
                form_checkbox(format!("config-sync-deactivate-{id}"), label)
                    .checked(row.deactivated)
                    .on_change(move |off, _, cx| {
                        weak.update(cx, |this, cx| this.deactivate(&held, off, cx))
                            .ok();
                    }),
            );
        }
        let fill = selected.then(|| colours::BG_INPUT.hsla());
        let body = ruled(Side::Bottom, Space::S1, fill)
            .pad_x(Space::S3)
            .pad_y(Space::S2)
            .child(select)
            .child(controls);
        mark(format!("config-sync-row-{id}"), body).into_any_element()
    }

    /// The diff of the selected row; a repos row's is its target file, not the shared one.
    fn diff(&mut self, preview: &Preview, cx: &mut Context<Self>) -> Option<Entity<DiffView>> {
        let row = preview.rows.iter().find(|row| row.id == self.selected)?;
        let file = if row.target.is_empty() {
            &row.file
        } else {
            &row.target
        };
        let held = preview
            .files
            .iter()
            .find(|f| f.module == row.module && &f.file == file)?;
        let key = (held.module.clone(), held.file.clone());
        let texts = (held.current.clone(), held.after.clone());
        if let Some(shown) = &mut self.diff
            && shown.key == key
        {
            if shown.texts != texts {
                shown.texts = texts.clone();
                let (current, after) = texts;
                shown
                    .view
                    .update(cx, |view, cx| view.set_texts(current, after, cx));
            }
            return Some(shown.view.clone());
        }
        let language = if row.file.ends_with(".md") {
            EditorLanguage::Markdown
        } else if row.file.ends_with(".json") {
            EditorLanguage::Json
        } else {
            EditorLanguage::Yaml
        };
        let (current, after) = texts.clone();
        let view = cx.new(|cx| {
            DiffView::new(current, after, language, cx)
                .with_fixed_font()
                .wrapped()
        });
        self.diff = Some(ShownDiff {
            key,
            texts,
            view: view.clone(),
        });
        Some(view)
    }

    fn content(&mut self, preview: Option<Preview>, cx: &mut Context<Self>) -> AnyElement {
        let Some(preview) = preview else {
            let words = t(cx, space::CONFIG_SYNC_WINDOW_LOADING_LOADING, &[]);
            return query_state(QueryVariant::Pane, QueryState::Loading, cx)
                .loading_label(words)
                .element();
        };
        let rows = Self::rows(&preview);
        if rows.is_empty() {
            return empty_state(t(cx, space::CONFIG_SYNC_WINDOW_EMPTY_EMPTY, &[]))
                .testid("config-sync-empty")
                .icon("check")
                .fill(true)
                .into_any_element();
        }
        let mut modules: Vec<&str> = Vec::new();
        for row in &rows {
            if !modules.contains(&row.module.as_str()) {
                modules.push(&row.module);
            }
        }
        let mut list = ruled(Side::Right, Space::S0, None)
            .id("config-sync-list")
            .flex_none()
            .w(kira_ui::scale::Width::W96.px())
            .min_h_0()
            .overflow_y_scroll();
        for module in modules {
            let held: Vec<&Row> = rows.iter().filter(|row| row.module == module).collect();
            list = list.child(
                section_heading(module_label(module, cx))
                    .count(held.len())
                    .banded(),
            );
            for row in held {
                list = list.child(self.unit(row, cx));
            }
        }
        let diff = match self.diff(&preview, cx) {
            Some(view) => {
                mark("config-sync-diff", div().size_full().child(view)).into_any_element()
            }
            None => empty_state(t(cx, space::CONFIG_SYNC_DIFF_EMPTY_EMPTY, &[]))
                .testid("config-sync-diff-empty")
                .icon("file")
                .fill(true)
                .into_any_element(),
        };
        div()
            .flex()
            .size_full()
            .min_h_0()
            .child(list.thumbs())
            .child(grow().min_h_0().child(diff))
            .into_any_element()
    }
}

impl Render for ReviewWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.preview.as_ref().map(|q| q.state(cx));
        let preview = state.as_ref().and_then(|s| s.data).cloned();
        // A read with nothing to show is the whole content; over a read one, only an alert.
        let unread = match (&preview, state.as_ref().and_then(|s| s.error)) {
            (None, Some(error)) => Some(query_failed(error, |_, cx| {
                client::invalidate(&Prefix::method(CONFIG_SYNC_SERVICE_PREVIEW), cx);
            })),
            _ => None,
        };
        let failure = state
            .as_ref()
            .filter(|_| unread.is_none())
            .and_then(|s| s.error)
            .map(error_text)
            .or_else(|| self.pulling.error().map(str::to_owned))
            .or_else(|| self.deactivating.error().map(str::to_owned));
        let commit = preview
            .as_ref()
            .map_or_else(String::new, |p| p.commit.clone());
        let short = short_sha(&commit);
        let footer_commit = format!(
            "{} {short}",
            t(cx, space::CONFIG_SYNC_FOOTER_COMMIT_LABEL, &[])
        );
        let cancel = action_button("config-sync-cancel")
            .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(|_, cx| close(cx));
        let token = preview.as_ref().map(|p| (p.token.clone(), Self::rows(p)));
        let weak = cx.weak_entity();
        let pull = action_button("config-sync-pull")
            .label(t(cx, common::ACTION_PULL_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .disabled(token.is_none())
            .pending(self.pulling.pending())
            .on_press(move |_, cx| {
                if let Some((token, rows)) = &token {
                    weak.update(cx, |this, cx| this.pull(token.clone(), rows, cx))
                        .ok();
                }
            });
        let title = title_band().flex_none().child(mark(
            "config-sync-title",
            div().child(text(t(cx, space::CONFIG_SYNC_WINDOW_TITLE, &[]))),
        ));
        let content = match unread {
            Some(state) => query_state(QueryVariant::Pane, state, cx)
                .error_testid("config-sync-error")
                .element(),
            None => self.content(preview, cx),
        };
        let mut view = pane_root(Ground::Base).child(title);
        if let Some(failure) = failure {
            view = view.child(
                div()
                    .mx(Space::S3.px())
                    .mt(Space::S2.px())
                    .children(error_alert("config-sync-error", Some(failure))),
            );
        }
        mark(
            "config-sync-window",
            view.child(grow().min_h_0().child(content)).child(
                toolbar()
                    .kind(ToolbarKind::WindowFooter)
                    .child(mark(
                        "config-sync-commit",
                        muted_sm(footer_commit).font_data(),
                    ))
                    .end(cancel)
                    .end(pull),
            ),
        )
    }
}
