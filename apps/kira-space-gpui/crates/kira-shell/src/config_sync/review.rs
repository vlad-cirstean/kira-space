//! The review window of a pull: the changed units by module, the diff of the chosen one, and the
//! conflict choices Pull sends with the single-use token.

use kira_core::text::short_sha;
use kira_ui::ScrollThumbs as _;
use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::{t, toggle_items};
use kira_editor::{DiffView, EditorLanguage};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge, empty_state,
};
use kira_ui::forms::{ToggleSize, form_checkbox, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    CONFIG_SYNC_SERVICE_APPLY, CONFIG_SYNC_SERVICE_CLOSE_REVIEW, CONFIG_SYNC_SERVICE_PREVIEW,
    CONFIG_SYNC_SERVICE_SET_DEACTIVATED, ConfigSyncApplyArgs, ConfigSyncDeactivateArgs,
};
use kira_wire::configsync::{Preview, Row};

use super::module_label;

const LIST_WIDTH: f32 = 384.0;

pub(crate) struct ReviewWindow {
    preview: Option<Query<Preview>>,
    /// The chosen side of each conflicting row; unlisted is mine.
    choices: BTreeMap<String, String>,
    selected: String,
    /// The diff of the chosen row's file, kept while that file stays chosen.
    diff: Option<((String, String), Entity<DiffView>)>,
    action: AsyncAction,
    _subscriptions: Vec<Subscription>,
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
            action: AsyncAction::default(),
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
        self.action.run_latest(
            cx,
            |this| &mut this.action,
            move |_| call.wait(),
            |_, _, cx| client::invalidate(&Prefix::method(CONFIG_SYNC_SERVICE_PREVIEW), cx),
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
        self.action.run(
            cx,
            |this| &mut this.action,
            move |_| call.wait(),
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
        let muted = |content: String| {
            div()
                .truncate()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(content))
        };
        let mut head = div().flex().items_center().gap(px(lengths::S_2)).child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family("monospace")
                .child(text(unit_key(row))),
        );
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
        let mut select = div()
            .id(SharedString::from(format!("config-sync-select:{id}")))
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(head)
            .on_click(move |_, _, cx| {
                weak.update(cx, |this, cx| {
                    this.selected = pick.clone();
                    cx.notify();
                })
                .ok();
            });
        if !repo.is_empty() {
            select = select.child(mark(
                format!("config-sync-row-repo-{id}"),
                muted(repo.clone()),
            ));
        }
        if !row.problem.is_empty() {
            select = select.child(mark(
                format!("config-sync-row-problem-{id}"),
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(row.problem.clone())),
            ));
        }
        if !row.unset_secrets.is_empty() {
            let names = [("names", row.unset_secrets.join(", ").into())];
            select = select.child(muted(t(
                cx,
                space::CONFIG_SYNC_ROW_UNSET_SECRETS_HINT,
                &names,
            )));
        }
        let select = mark(format!("config-sync-select-{id}"), select).flag("pressed", selected);

        let mut controls = div().flex().items_center().gap(px(lengths::S_3));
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
                toggle_group(
                    format!("config-sync-choice-{id}"),
                    items,
                    vec![SharedString::from(chosen.to_owned())],
                )
                .size(ToggleSize::Kira)
                .on_change(move |chosen, _, cx| {
                    let Some(side) = chosen.first().map(ToString::to_string) else {
                        return;
                    };
                    weak.update(cx, |this, cx| {
                        this.choices.insert(key.clone(), side);
                        cx.notify();
                    })
                    .ok();
                }),
            );
        }
        if row.kind != "unmatched" {
            let (weak, held) = (cx.weak_entity(), row.clone());
            let label = t(cx, space::CONFIG_SYNC_ROW_DEACTIVATE_LABEL, &[]);
            controls = controls.child(div().flex_1()).child(
                form_checkbox(format!("config-sync-deactivate-{id}"), label)
                    .checked(row.deactivated)
                    .on_change(move |off, _, cx| {
                        weak.update(cx, |this, cx| this.deactivate(&held, off, cx))
                            .ok();
                    }),
            );
        }
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .px(px(lengths::S_3))
            .py(px(lengths::S_2))
            .border_b_1()
            .border_color(colours::BORDER.hsla())
            .child(select)
            .child(controls);
        if selected {
            body = body.bg(colours::BG_INPUT.hsla());
        }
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
        if let Some((shown, view)) = &self.diff
            && *shown == key
        {
            return Some(view.clone());
        }
        let language = if row.file.ends_with(".md") {
            EditorLanguage::Markdown
        } else if row.file.ends_with(".json") {
            EditorLanguage::Json
        } else {
            EditorLanguage::Yaml
        };
        let (current, after) = (held.current.clone(), held.after.clone());
        let view = cx.new(|cx| DiffView::new(current, after, language, cx));
        self.diff = Some((key, view.clone()));
        Some(view)
    }

    fn content(&mut self, preview: Option<Preview>, cx: &mut Context<Self>) -> AnyElement {
        let Some(preview) = preview else {
            return empty_state(t(cx, space::CONFIG_SYNC_WINDOW_LOADING_LOADING, &[]))
                .fill(true)
                .loading(true)
                .into_any_element();
        };
        let rows = Self::rows(&preview);
        if rows.is_empty() {
            return mark(
                "config-sync-empty",
                div().size_full().child(
                    empty_state(t(cx, space::CONFIG_SYNC_WINDOW_EMPTY_EMPTY, &[]))
                        .icon("check")
                        .fill(true),
                ),
            )
            .into_any_element();
        }
        let mut modules: Vec<&str> = Vec::new();
        for row in &rows {
            if !modules.contains(&row.module.as_str()) {
                modules.push(&row.module);
            }
        }
        let mut list = div()
            .id("config-sync-list")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST_WIDTH))
            .min_h_0()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(colours::BORDER.hsla());
        for module in modules {
            let held: Vec<&Row> = rows.iter().filter(|row| row.module == module).collect();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .px(px(lengths::S_3))
                    .py(px(lengths::S_1))
                    .bg(colours::BG_CHROME.hsla())
                    .child(text(module_label(module, cx)))
                    .child(
                        div()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(held.len().to_string())),
                    ),
            );
            for row in held {
                list = list.child(self.unit(row, cx));
            }
        }
        let diff = match self.diff(&preview, cx) {
            Some(view) => {
                mark("config-sync-diff", div().size_full().child(view)).into_any_element()
            }
            None => mark(
                "config-sync-diff-empty",
                div().size_full().child(
                    empty_state(t(cx, space::CONFIG_SYNC_DIFF_EMPTY_EMPTY, &[]))
                        .icon("file")
                        .fill(true),
                ),
            )
            .into_any_element(),
        };
        div()
            .flex()
            .size_full()
            .min_h_0()
            .child(list.thumbs())
            .child(div().flex_1().min_w_0().min_h_0().child(diff))
            .into_any_element()
    }
}

impl Render for ReviewWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.preview.as_ref().map(|q| q.state(cx));
        let preview = state.as_ref().and_then(|s| s.data).cloned();
        let failure = state
            .as_ref()
            .and_then(|s| s.error)
            .map(error_text)
            .or_else(|| self.action.error().map(str::to_owned));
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
            .disabled(token.is_none() || self.action.pending())
            .on_press(move |_, cx| {
                if let Some((token, rows)) = &token {
                    weak.update(cx, |this, cx| this.pull(token.clone(), rows, cx))
                        .ok();
                }
            });
        let title = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(lengths::TITLEBAR_H))
            .pl(px(lengths::TITLEBAR_INSET_LEFT))
            .bg(colours::BG_CHROME.hsla())
            .child(mark(
                "config-sync-title",
                div().child(text(t(cx, space::CONFIG_SYNC_WINDOW_TITLE, &[]))),
            ));
        let content = self.content(preview, cx);
        let mut view = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(colours::BG.hsla())
            .child(title);
        if let Some(failure) = failure {
            view = view.child(mark(
                "config-sync-error",
                div()
                    .mx(px(lengths::S_3))
                    .mt(px(lengths::S_2))
                    .child(alert(AlertVariant::Error).child(text(failure))),
            ));
        }
        mark(
            "config-sync-window",
            view.child(div().flex_1().min_h_0().child(content)).child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .px(px(lengths::S_3))
                    .py(px(lengths::S_2))
                    .border_t_1()
                    .border_color(colours::BORDER.hsla())
                    .child(mark("config-sync-commit", div().child(text(footer_commit))))
                    .child(div().flex_1())
                    .child(cancel)
                    .child(pull),
            ),
        )
    }
}
