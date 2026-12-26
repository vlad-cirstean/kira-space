//! The changed files of the reviewed branch, each with its reviewed box.

use gpui_component::v_flex;
use kira_ui::controls::Tone;
use kira_ui::controls::clipped_medium;
use kira_ui::controls::muted;
use kira_ui::controls::muted_sm;
use kira_ui::controls::toned;
use kira_ui::icon::icon;
use kira_ui::panel::toolbar;
use kira_ui::scale::FILES_SHARE;
use kira_ui::scale::{IconSize, Space};
use kira_ui::style::KiraStyle as _;
use std::collections::HashMap;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled as _,
    Subscription, Window, prelude::FluentBuilder as _,
};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::{t, toggle_items};
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_core::work::review_pane::FileOrigin;
use kira_git_state::review::Review;
use kira_git_state::review_files::DiffMode;
use kira_git_state::view_state::FileListMode;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::git;
use kira_review::changed::{ChangedFiles, FilesEvent, ReviewToggled};
use kira_review::model::Attention;
use kira_ui::controls::{ButtonSize, Chord, action_button};
use kira_ui::forms::icon_switch;
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip::{TooltipCard, tooltip_card};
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
        let (filter, list_mode) = (self.list_filter.clone(), self.list_mode);
        self.files_pane.tree.update(cx, |tree, cx| {
            tree.embed(&filter, list_mode, cx);
            tree.set_files(&changes, cx);
            tree.set_reviewed(states, cx);
        });
    }

    /// The chord is bound in the locked window only, so only there is it shown.
    fn step_tip(&self, label: Message, chord: Chord, cx: &mut Context<Self>) -> TooltipCard {
        let card = tooltip_card(t(cx, label, &[]));
        match self.locked {
            true => card.shortcut(chord),
            false => card,
        }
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
            return query_state(
                QueryVariant::Inline,
                QueryState::Failed {
                    message: message.into(),
                    retry: None,
                },
                cx,
            )
            .element();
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
        let items = toggle_items(
            &[
                ("sinceReview", git::REVIEW_FILES_SINCE_REVIEW_LABEL),
                ("range", git::REVIEW_FILES_FULL_RANGE_LABEL),
            ],
            cx,
        );
        let full = matches!(mode, DiffMode::Full);
        let weak = cx.weak_entity();
        let compare = icon_switch(
            "review-diff-mode",
            items,
            ["diff", "diff-multiple"],
            full,
            move |full, _, cx| {
                let mode = if full {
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
        let mut bar = toolbar()
            .children((!working_only).then_some(compare))
            .child(
                action_button("review-prev-unreviewed")
                    .size(ButtonSize::KiraIcon)
                    .icon("arrow-up")
                    .name(t(cx, git::REVIEW_FILES_PREV_UNREVIEWED_TOOLTIP, &[]))
                    .tooltip(self.step_tip(
                        git::REVIEW_FILES_PREV_UNREVIEWED_TOOLTIP,
                        chord(ShortcutId::ReviewPreviousUnreviewed, cx),
                        cx,
                    ))
                    .disabled(!steps)
                    .on_press(move |window, cx| previous(&(), window, cx)),
            )
            .child(
                action_button("review-next-unreviewed")
                    .size(ButtonSize::KiraIcon)
                    .icon("arrow-down")
                    .name(t(cx, git::REVIEW_FILES_NEXT_UNREVIEWED_TOOLTIP, &[]))
                    .tooltip(self.step_tip(
                        git::REVIEW_FILES_NEXT_UNREVIEWED_TOOLTIP,
                        chord(ShortcutId::ReviewNextUnreviewed, cx),
                        cx,
                    ))
                    .disabled(!steps)
                    .on_press(move |window, cx| next(&(), window, cx)),
            );
        if let Some(message) = compared {
            bar = bar.child(mark(
                "review-delta-status",
                muted_sm(t(cx, message, &[])).min_w_0().ml_auto(),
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
        let marked = (changed > 0).then(|| {
            let params = [("count", Arg::Count(changed as i64))];
            mark(
                "review-committed-changed-count",
                toned(Tone::Warn, t(cx, git::REVIEW_CHANGED_COUNT_LABEL, &params)).min_w_0(),
            )
        });
        let header = kira_ui::row(Space::S3)
            .flex_none()
            .section_head()
            .child(icon("git-commit").sized(IconSize::Sm))
            .child(clipped_medium(t(cx, git::REVIEW_COMMITTED_TITLE, &[])).flex_none())
            .children(marked)
            .child(muted(counted).min_w_0().ml_auto());
        let failed = errors.into_iter().map(|(error, message)| {
            query_state(
                QueryVariant::Inline,
                QueryState::Failed {
                    message: t(cx, message, &[("error", error.into())]).into(),
                    retry: None,
                },
                cx,
            )
            .element()
        });
        let failed: Vec<_> = failed.collect();
        let tree = v_flex()
            .flex_1()
            .min_h_0()
            .child(self.files_pane.tree.clone());
        let committed = (!working_only).then(|| {
            v_flex()
                .flex_1()
                .min_h_0()
                .child(mark("review-committed-header", header))
                .child(mark("review-files-tree", tree))
        });
        let empty = working_only.then(|| {
            let params = branch_and_base(self.review.read(cx));
            let note = t(cx, git::REVIEW_EMPTY_BODY, &params);
            mark(
                "review-empty",
                muted_sm(note).pad_x(Space::S4).pad_y(Space::S2),
            )
        });
        let working = self.working_section(working_only, cx).map(|section| {
            v_flex()
                .min_h_0()
                .when(!working_only, |el| el.max_h(gpui::relative(FILES_SHARE)))
                .when(working_only, |el| el.flex_1())
                .child(section)
        });
        v_flex()
            .size_full()
            .min_h_0()
            .child(bar)
            .children(failed)
            .children(committed)
            .children(empty)
            .children(working)
            .children(
                (loading && states.is_empty())
                    .then(|| query_state(QueryVariant::Inline, QueryState::Loading, cx).element()),
            )
            .into_any_element()
    }
}
