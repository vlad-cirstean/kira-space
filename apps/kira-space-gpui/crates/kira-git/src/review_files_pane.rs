//! The changed files of the reviewed branch, each with its reviewed box.

use std::collections::HashMap;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use kira_core::text::{t, toggle_items};
use kira_core::work::review_pane::FileOrigin;
use kira_git_state::review::Review;
use kira_git_state::review_files::DiffMode;
use kira_git_state::view_state::FileListMode;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_review::changed::{ChangedFiles, FilesEvent, ReviewToggled};
use kira_review::model::Attention;
use kira_ui::controls::{ButtonSize, InlineKind, action_button, inline_state};
use kira_ui::forms::toggle_group;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitsession::ReviewFileStatus;
use kira_wire::porcelain::FileChange;

use crate::review::ReviewView;

pub(crate) struct FilesPane {
    pub(crate) tree: Entity<ChangedFiles>,
    _subscriptions: [Subscription; 2],
}

impl FilesPane {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ReviewView>) -> Self {
        let (tree, subscriptions) = review_tree(
            |this, path, pinned, cx| {
                this.set_cursor(FileOrigin::Committed, path.clone(), cx);
                this.files
                    .update(cx, |files, cx| files.select(&path, pinned, cx));
            },
            |this, toggled, cx| {
                let (mut paths, reviewed) = (toggled.paths.clone(), toggled.reviewed);
                this.files.update(cx, |files, cx| {
                    if paths.len() == 1 {
                        files.mark(paths.remove(0), reviewed, None, cx);
                    } else {
                        files.mark_many(paths, reviewed, cx);
                    }
                });
            },
            window,
            cx,
        );
        Self {
            tree,
            _subscriptions: subscriptions,
        }
    }
}

/// The `branch` and `base` a review message names.
pub(crate) fn branch_and_base(review: &Review) -> [(&'static str, Arg); 2] {
    let base = review.resolution().and_then(|r| r.base.clone());
    [
        (
            "branch",
            Arg::from(review.branch().unwrap_or_default().to_owned()),
        ),
        ("base", Arg::from(base.unwrap_or_default())),
    ]
}

/// A file tree of the review: `open` follows a picked file, `toggled` a reviewed box.
pub(crate) fn review_tree(
    open: fn(&mut ReviewView, String, bool, &mut Context<ReviewView>),
    toggled: fn(&mut ReviewView, &ReviewToggled, &mut Context<ReviewView>),
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> (Entity<ChangedFiles>, [Subscription; 2]) {
    let tree = cx.new(|cx| ChangedFiles::new(FileListMode::Tree, window, cx));
    let subscriptions = [
        cx.subscribe(&tree, move |this, tree, event: &FilesEvent, cx| {
            if let Some((path, pinned)) = tree.read(cx).opened(event) {
                open(this, path.clone(), pinned, cx);
            }
        }),
        cx.subscribe(&tree, move |this, _, event: &ReviewToggled, cx| {
            toggled(this, event, cx);
        }),
    ];
    (tree, subscriptions)
}

fn delta_status(source: &str) -> Option<Message> {
    match source {
        "noSnapshot" => Some(git::REVIEW_FILES_NEVER_REVIEWED_STATUS),
        "unchanged" => Some(git::REVIEW_FILES_UNCHANGED_STATUS),
        "fast" | "slow" => Some(git::REVIEW_CHANGED_SINCE_HINT),
        "snapshotUnavailable" => Some(git::REVIEW_FILES_SNAPSHOT_UNAVAILABLE_STATUS),
        _ => None,
    }
}

pub(crate) fn attention(status: &ReviewFileStatus) -> Attention {
    if status.kind == "none" {
        Attention::Unreviewed
    } else if status.changed_since_review {
        Attention::Changed
    } else if status.kind == "full" {
        Attention::Reviewed
    } else {
        Attention::Partial
    }
}

impl ReviewView {
    pub(crate) fn sync_committed_tree(&mut self, cx: &mut Context<Self>) {
        let store = self.files.read(cx);
        let changes: Vec<FileChange> = store.files().iter().map(|e| e.change.clone()).collect();
        let states: HashMap<String, Attention> = store
            .files()
            .iter()
            .map(|e| (e.change.path.clone(), attention(&e.review)))
            .collect();
        let (filter, list_mode) = (self.filter.read(cx).value().to_string(), self.list_mode);
        self.files_pane.tree.update(cx, |tree, cx| {
            tree.embed(&filter, list_mode, cx);
            tree.set_files(&changes, cx);
            tree.set_reviewed(states, cx);
        });
    }

    pub(crate) fn files_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.files.read(cx);
        let working_only = self.working.count() > 0 && store.files().is_empty();
        if let Some(error) = store.load_error().filter(|_| !working_only) {
            let message = t(
                cx,
                git::REVIEW_FILES_LOAD_ERROR_ERROR,
                &[("error", error.into())],
            );
            return inline_state(InlineKind::Error)
                .child(text(message))
                .into_any_element();
        }
        let states: Vec<Attention> = store.files().iter().map(|e| attention(&e.review)).collect();
        let loading = store.loading();
        let mode = store.mode();
        // What the open file's diff compares.
        let compared = store
            .diff()
            .filter(|diff| !working_only && store.selected() == Some(diff.path.as_str()))
            .and_then(|diff| delta_status(&diff.delta_source));
        let errors = [
            (store.diff_error(), git::REVIEW_FILES_DIFF_ERROR_ERROR),
            (store.mark_error(), git::REVIEW_FILES_MARK_ERROR_ERROR),
        ]
        .into_iter()
        .filter_map(|(error, message)| Some((error?.to_owned(), message)))
        .collect::<Vec<_>>();
        let count = |wanted| states.iter().filter(|a| **a == wanted).count();
        let (reviewed, changed) = (count(Attention::Reviewed), count(Attention::Changed));
        let steps = self.can_step(cx);
        let mut items = toggle_items(
            &[
                ("sinceReview", git::REVIEW_FILES_SINCE_REVIEW_LABEL),
                ("range", git::REVIEW_FILES_FULL_RANGE_LABEL),
            ],
            cx,
        );
        for (item, icon) in items.iter_mut().zip(["diff-single", "diff-multiple"]) {
            item.icon = Some(icon.into());
        }
        let selected = SharedString::from(match mode {
            DiffMode::SinceReview => "sinceReview",
            DiffMode::Full => "range",
        });
        let weak = cx.weak_entity();
        let compare = toggle_group("review-diff-mode", items, vec![selected]).on_change(
            move |values, _, cx| {
                let mode = if values.iter().any(|v| v == "range") {
                    DiffMode::Full
                } else {
                    DiffMode::SinceReview
                };
                weak.update(cx, |this, cx| {
                    this.files.update(cx, |files, cx| files.set_mode(mode, cx));
                    this.save(cx);
                })
                .ok();
            },
        );
        let previous = cx.listener(|this, (): &(), _, cx| this.step(false, cx));
        let next = cx.listener(|this, (): &(), _, cx| this.step(true, cx));
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_2))
            .py(px(lengths::S_1))
            .children((!working_only).then_some(compare))
            .child(
                action_button("review-prev-unreviewed")
                    .size(ButtonSize::KiraIcon)
                    .icon("arrow-up")
                    .name(t(cx, git::REVIEW_FILES_PREV_UNREVIEWED_TOOLTIP, &[]))
                    .disabled(!steps)
                    .on_press(move |window, cx| previous(&(), window, cx)),
            )
            .child(
                action_button("review-next-unreviewed")
                    .size(ButtonSize::KiraIcon)
                    .icon("arrow-down")
                    .name(t(cx, git::REVIEW_FILES_NEXT_UNREVIEWED_TOOLTIP, &[]))
                    .disabled(!steps)
                    .on_press(move |window, cx| next(&(), window, cx)),
            );
        if changed > 0 {
            let params = [("count", Arg::Count(changed as i64))];
            bar = bar.child(mark(
                "review-committed-changed-count",
                div().text_color(colours::WARN.hsla()).child(text(t(
                    cx,
                    git::REVIEW_CHANGED_COUNT_LABEL,
                    &params,
                ))),
            ));
        }
        if let Some(message) = compared {
            let line = div().ml_auto().text_color(colours::FG_MUTED.hsla());
            bar = bar.child(mark(
                "review-delta-status",
                line.child(text(t(cx, message, &[]))),
            ));
        }
        let counted = t(
            cx,
            git::REVIEW_REVIEWED_COUNT_LABEL,
            &[
                ("reviewed", Arg::Count(reviewed as i64)),
                ("total", Arg::Count(states.len() as i64)),
            ],
        );
        let header = div()
            .flex()
            .flex_none()
            .justify_between()
            .px(px(lengths::S_2))
            .child(text(t(cx, git::REVIEW_COMMITTED_TITLE, &[])))
            .child(
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(counted)),
            );
        let failed = errors.into_iter().map(|(error, message)| {
            inline_state(InlineKind::Error).child(text(t(cx, message, &[("error", error.into())])))
        });
        let failed: Vec<_> = failed.collect();
        let tree = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.files_pane.tree.clone());
        let committed = (!working_only).then(|| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(mark("review-committed-header", header))
                .child(mark("review-files-tree", tree))
        });
        let empty = working_only.then(|| {
            let params = branch_and_base(self.review.read(cx));
            let note = t(cx, git::REVIEW_EMPTY_BODY, &params);
            mark("review-empty", div().px(px(lengths::S_2)).child(text(note)))
        });
        let working = self.working_section(working_only, cx).map(|section| {
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .when(!working_only, |el| el.max_h(gpui::relative(0.4)))
                .when(working_only, |el| el.flex_1())
                .child(section)
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(bar)
            .children(failed)
            .children(committed)
            .children(empty)
            .children(working)
            .children((loading && states.is_empty()).then(|| {
                inline_state(InlineKind::Loading).child(text(t(
                    cx,
                    common::STATE_LOADING_LOADING,
                    &[],
                )))
            }))
            .into_any_element()
    }
}
