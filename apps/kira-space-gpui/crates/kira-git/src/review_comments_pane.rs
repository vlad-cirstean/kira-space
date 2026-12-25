//! The review comments of the branch, grouped by file.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use kira_core::announce::announce;
use kira_core::text::{short_sha, t};
use kira_core::work::review_pane::FileOrigin;
use kira_git_state::review_comments::ReviewComments;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, InlineKind, SpinnerIcon, action_button, inline_state, spinner,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitreview::CommentAnchor;
use kira_wire::gitsession::CommentEntry;

use crate::refs_popover::tipped;
use crate::review::ReviewView;

pub(crate) fn render(view: &mut ReviewView, cx: &mut Context<ReviewView>) -> AnyElement {
    let store = view.comments.read(cx);
    let comments = store.comments().to_vec();
    let loading = store.loading();
    let failed = store.load_error().map(str::to_owned);
    let pending = store.pending();
    let confirming = store.confirming_clear();
    let count = [("count", Arg::Count(comments.len() as i64))];
    let copy = cx.listener(|this, (): &(), _, cx| copy_all(this, cx));
    let ask = cx.listener(|this, (): &(), _, cx| {
        this.comments
            .update(cx, |c, cx| c.set_confirming_clear(true, cx));
    });
    let cancel = cx.listener(|this, (): &(), _, cx| {
        this.comments
            .update(cx, |c, cx| c.set_confirming_clear(false, cx));
    });
    let clear = cx.listener(|this, (): &(), _, cx| {
        this.comments.update(cx, ReviewComments::clear);
    });
    let mut bar = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(lengths::S_2))
        .p(px(lengths::S_2))
        .child(mark(
            "review-comments-count",
            div()
                .flex_1()
                .child(text(t(cx, git::REVIEW_COMMENTS_COUNT_LABEL, &count))),
        ))
        .when(loading && !comments.is_empty(), |el| {
            let label = t(cx, git::REVIEW_COMMENTS_REFRESHING_STATUS, &[]).into();
            el.child(mark(
                "review-comments-refreshing",
                div().child(spinner(12.0, SpinnerIcon::Loading, Some(label))),
            ))
        })
        .child(
            action_button("review-comments-copy")
                .size(ButtonSize::KiraIcon)
                .icon("copy")
                .name(t(cx, git::REVIEW_COMMENTS_COPY_FOR_AI_TOOLTIP, &[]))
                .disabled(comments.is_empty())
                .on_press(move |window, cx| copy(&(), window, cx)),
        );
    bar = if confirming {
        bar.child(
            action_button("review-comments-cancel-clear")
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::Kira)
                .label(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                .on_press(move |window, cx| cancel(&(), window, cx)),
        )
        .child(
            action_button("review-comments-confirm-clear")
                .variant(ButtonVariant::DialogDanger)
                .size(ButtonSize::Kira)
                .label(t(cx, git::REVIEW_COMMENTS_CONFIRM_CLEAR_LABEL, &count))
                .on_press(move |window, cx| clear(&(), window, cx)),
        )
    } else {
        bar.child(
            action_button("review-comments-clear")
                .size(ButtonSize::KiraIcon)
                .icon("clear-all")
                .name(t(cx, git::REVIEW_COMMENTS_CLEAR_ALL_TOOLTIP, &[]))
                .disabled(comments.is_empty() || pending)
                .on_press(move |window, cx| ask(&(), window, cx)),
        )
    };
    let note = |kind, message: String| inline_state(kind).child(text(message)).into_any_element();
    let body = if let Some(error) = failed {
        note(
            InlineKind::Error,
            t(
                cx,
                git::REVIEW_COMMENTS_LOAD_ERROR_ERROR,
                &[("error", error.into())],
            ),
        )
    } else if comments.is_empty() {
        if loading {
            note(
                InlineKind::Loading,
                t(cx, common::STATE_LOADING_LOADING, &[]),
            )
        } else {
            note(
                InlineKind::Empty,
                t(cx, git::REVIEW_COMMENTS_EMPTY_EMPTY_HINT, &[]),
            )
        }
    } else {
        let mut list = div()
            .id("review-comments-list")
            .role(Role::Group)
            .aria_label(t(cx, git::REVIEW_PANE_COMMENTS_LABEL, &[]))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let mut path = None;
        for comment in &comments {
            if path != Some(&comment.path) {
                path = Some(&comment.path);
                list = list.child(
                    div()
                        .px(px(lengths::S_4))
                        .pt(px(lengths::S_2))
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(comment.path.clone())),
                );
            }
            list = list.child(row(comment, pending, cx));
        }
        list.thumbs().into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .child(bar)
        .child(body)
        .into_any_element()
}

fn copy_all(view: &mut ReviewView, cx: &mut Context<ReviewView>) {
    let Some(export) = view.comments.update(cx, ReviewComments::export) else {
        return;
    };
    cx.spawn(async move |_, cx| {
        let Ok(copied) = export.await else { return };
        cx.update(|cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied));
            announce(t(cx, git::COPY_REVIEW_COMMENTS_ANNOUNCE, &[]), cx);
        });
    })
    .detach();
}

/// What is wrong with the lines a comment hangs on, if they moved past recovery.
fn anchor_hint(comment: &CommentEntry, cx: &gpui::App) -> Option<String> {
    let message = if comment.anchor == CommentAnchor::REMOVED {
        git::REVIEW_COMMENTS_ANCHOR_REMOVED_HINT
    } else if comment.anchor == CommentAnchor::STALE {
        git::REVIEW_COMMENTS_ANCHOR_STALE_HINT
    } else {
        return None;
    };
    let params = [("sha", Arg::from(short_sha(&comment.anchor_sha)))];
    Some(t(cx, message, &params))
}

fn row(comment: &CommentEntry, pending: bool, cx: &mut Context<ReviewView>) -> AnyElement {
    let start = Arg::Count(comment.range.start);
    let line = if comment.range.start == comment.range.end {
        t(cx, git::REVIEW_COMMENTS_LINE_EXAMPLE, &[("start", start)])
    } else {
        t(
            cx,
            git::REVIEW_COMMENTS_LINE_RANGE_EXAMPLE,
            &[("start", start), ("end", Arg::Count(comment.range.end))],
        )
    };
    let kind = if comment.kind == "question" {
        common::KIND_QUESTION_LABEL
    } else {
        git::REVIEW_COMMENTS_KIND_CHANGE_LABEL
    };
    let state = if comment.state == "addressed" {
        git::REVIEW_COMMENTS_STATE_ADDRESSED_LABEL
    } else {
        common::ACTION_OPEN_LABEL
    };
    let chips = t(
        cx,
        common::DOT_PAIR_LABEL,
        &[
            ("first", t(cx, kind, &[]).into()),
            ("second", t(cx, state, &[]).into()),
        ],
    );
    let (path, id) = (comment.path.clone(), comment.id.clone());
    let origin = if comment.origin == "working" {
        FileOrigin::Working
    } else {
        FileOrigin::Committed
    };
    let open = cx.listener(move |this, (): &(), _, cx| this.select_file(&path, origin, cx));
    let remove = cx.listener(move |this, (): &(), _, cx| {
        let id = id.clone();
        this.comments.update(cx, |c, cx| c.remove(id, cx));
    });
    let opens = t(
        cx,
        git::REVIEW_COMMENTS_OPEN_ARIA,
        &[
            ("path", comment.path.as_str().into()),
            ("line", line.as_str().into()),
        ],
    );
    let head = div()
        .flex()
        .items_center()
        .gap(px(lengths::S_2))
        .child(
            action_button(format!("review-comment-open-{}", comment.id))
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Inline)
                .label(line)
                .name(opens)
                .on_press(move |window, cx| open(&(), window, cx)),
        )
        .when(comment.origin == "working", |el| {
            el.child(mark(
                "review-comment-uncommitted",
                div().text_color(colours::WARN.hsla()).child(text(t(
                    cx,
                    common::CHANGES_UNCOMMITTED_LABEL,
                    &[],
                ))),
            ))
        })
        .children(anchor_hint(comment, cx).map(|hint| {
            tipped(
                format!("review-comment-anchor-{}", comment.id),
                "review-comment-anchor",
                hint,
                div().flex_none().text_color(colours::WARN.hsla()),
                icon("warning").size(crate::ICON),
            )
        }))
        .child(mark(
            "review-comment-chips",
            div()
                .flex_1()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(chips)),
        ))
        .child(
            action_button(format!("review-comment-delete-{}", comment.id))
                .size(ButtonSize::KiraIcon)
                .icon("trash")
                .name(t(cx, git::REVIEW_COMMENTS_DELETE_TOOLTIP, &[]))
                .disabled(pending)
                .on_press(move |window, cx| remove(&(), window, cx)),
        );
    div()
        .id(ElementId::Name(
            format!("review-comment-{}", comment.id).into(),
        ))
        .flex_none()
        .flex()
        .flex_col()
        .px(px(lengths::S_4))
        .py(px(lengths::S_1))
        .child(head)
        .child(mark(
            "review-comment-body",
            div().child(text(comment.body.clone())),
        ))
        .when(!comment.reply.is_empty(), |el| {
            el.child(mark(
                "review-comment-reply",
                div()
                    .pl(px(lengths::S_4))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(comment.reply.clone())),
            ))
        })
        .into_any_element()
}
