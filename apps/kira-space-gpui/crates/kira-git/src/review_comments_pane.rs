//! The review comments of the branch, grouped by file.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _,
};
use gpui_component::v_flex;
use kira_core::announce;
use kira_core::text::{short_sha, t};
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_core::work::review_pane::FileOrigin;
use kira_git_state::review_comments::{CommentState, ReviewComments, author_label};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::Tone;
use kira_ui::controls::data_of;
use kira_ui::controls::data_text;
use kira_ui::controls::muted;
use kira_ui::controls::muted_sm;
use kira_ui::controls::toned;
use kira_ui::controls::toned_icon;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, InlineKind, SpinnerIcon, action_button, disclosure, error_alert,
    inline_state, spinner,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::tipped;
use kira_ui::panel::toolbar;
use kira_ui::scale::IconSize;
use kira_ui::scale::SPINNER_SM;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_wire::gitreview::CommentAnchor;
use kira_wire::gitsession::CommentEntry;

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
    let mut bar = toolbar()
        .child(mark(
            "review-comments-count",
            muted_sm(t(cx, git::REVIEW_COMMENTS_COUNT_LABEL, &count)).flex_1(),
        ))
        .when(loading && !comments.is_empty(), |el| {
            let label = t(cx, git::REVIEW_COMMENTS_REFRESHING_STATUS, &[]).into();
            el.child(mark(
                "review-comments-refreshing",
                div().child(spinner(SPINNER_SM, SpinnerIcon::Loading, Some(label))),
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
        query_state(
            QueryVariant::Inline,
            QueryState::Failed {
                message: t(
                    cx,
                    git::REVIEW_COMMENTS_LOAD_ERROR_ERROR,
                    &[("error", error.into())],
                )
                .into(),
                retry: None,
            },
            cx,
        )
        .element()
    } else if comments.is_empty() {
        if loading {
            query_state(QueryVariant::Inline, QueryState::Loading, cx).element()
        } else {
            note(
                InlineKind::Empty,
                t(cx, git::REVIEW_COMMENTS_EMPTY_EMPTY_HINT, &[]),
            )
        }
    } else {
        let mut list = v_flex()
            .id("review-comments-list")
            .role(Role::Group)
            .aria_label(t(cx, git::REVIEW_PANE_COMMENTS_LABEL, &[]))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let (resolved, live): (Vec<_>, Vec<_>) = comments
            .iter()
            .partition(|c| CommentState::of(c) == CommentState::Resolved);
        list = list.children(grouped(view, &live, pending, cx));
        if !resolved.is_empty() {
            list = list.child(resolved_group(view, &resolved, pending, cx));
        }
        list.thumbs().into_any_element()
    };
    v_flex()
        .size_full()
        .min_h_0()
        .child(bar)
        .child(body)
        .into_any_element()
}

/// The rows of `comments`, each path named once.
fn grouped(
    view: &ReviewView,
    comments: &[&CommentEntry],
    pending: bool,
    cx: &mut Context<ReviewView>,
) -> Vec<AnyElement> {
    let mut rows = Vec::new();
    let mut path = None;
    for comment in comments {
        if path != Some(&comment.path) {
            path = Some(&comment.path);
            rows.push(
                data_text(comment.path.clone())
                    .pad_x(Space::S4)
                    .pt(Space::S2.px())
                    .into_any_element(),
            );
        }
        rows.push(row(view, comment, pending, cx));
    }
    rows
}

fn resolved_group(
    view: &ReviewView,
    comments: &[&CommentEntry],
    pending: bool,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let count = [("count", Arg::Count(comments.len() as i64))];
    let this = cx.weak_entity();
    let rows = grouped(view, comments, pending, cx);
    disclosure("review-comments-resolved")
        .section()
        .label(t(cx, common::REVIEW_THREAD_RESOLVED_GROUP_LABEL, &count))
        .open(view.resolved_open)
        .on_toggle(move |open, _, cx| {
            this.update(cx, |this, cx| {
                this.resolved_open = open;
                cx.notify();
            })
            .ok();
        })
        .children(rows)
        .into_any_element()
}

fn copy_all(view: &mut ReviewView, cx: &mut Context<ReviewView>) {
    let Some(export) = view.comments.update(cx, ReviewComments::export) else {
        return;
    };
    cx.spawn(async move |_, cx| {
        let Ok(copied) = export.await else { return };
        cx.update(|cx| {
            let said = t(cx, git::COPY_REVIEW_COMMENTS_ANNOUNCE, &[]);
            announce::copy(copied, said, cx);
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

fn row(
    view: &ReviewView,
    comment: &CommentEntry,
    pending: bool,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let start = Arg::Count(comment.range.start);
    let line = if comment.range.start == comment.range.end {
        t(cx, common::REVIEW_THREAD_LINE_EXAMPLE, &[("start", start)])
    } else {
        t(
            cx,
            common::REVIEW_THREAD_LINE_RANGE_EXAMPLE,
            &[("start", start), ("end", Arg::Count(comment.range.end))],
        )
    };
    let kind = if comment.kind == "question" {
        common::KIND_QUESTION_LABEL
    } else {
        git::REVIEW_COMMENTS_KIND_CHANGE_LABEL
    };
    let standing = CommentState::of(comment);
    let state = standing.label();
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
    let write = view.comments.read(cx).state_write(&comment.id);
    let writing = write.is_some_and(|write| write.pending());
    let failed = write.and_then(|write| write.error()).map(str::to_owned);
    let (icon, message) = match standing {
        CommentState::Resolved => ("issue-reopened", common::ACTION_REOPEN_LABEL),
        _ => ("check", common::REVIEW_THREAD_RESOLVE_LABEL),
    };
    let next = standing.toggled();
    let id = comment.id.clone();
    let settle = cx.listener(move |this, (): &(), _, cx| {
        let id = id.clone();
        this.comments
            .update(cx, |c, cx| c.set_comment_state(id, next, cx));
    });
    let opens = t(
        cx,
        git::REVIEW_COMMENTS_OPEN_ARIA,
        &[
            ("path", comment.path.as_str().into()),
            ("line", line.as_str().into()),
        ],
    );
    let head = kira_ui::row(Space::S2)
        .child(
            data_of(
                action_button(format!("review-comment-open-{}", comment.id))
                    .variant(ButtonVariant::LinkMuted)
                    .size(ButtonSize::Inline)
                    .label(line)
                    .name(opens)
                    .on_press(move |window, cx| open(&(), window, cx)),
            )
            .flex_none(),
        )
        .when(comment.origin == "working", |el| {
            el.child(mark(
                "review-comment-uncommitted",
                toned(Tone::Warn, t(cx, common::CHANGES_UNCOMMITTED_LABEL, &[])),
            ))
        })
        .children(anchor_hint(comment, cx).map(|hint| {
            tipped(
                SharedString::from(format!("review-comment-anchor-{}", comment.id)),
                "review-comment-anchor",
                hint,
                div().flex_none(),
                toned_icon(Tone::Warn, "warning", IconSize::Sm),
            )
        }))
        .child(mark("review-comment-chips", muted(chips).flex_1()))
        .child(
            action_button(format!("review-comment-state-{}", comment.id))
                .size(ButtonSize::KiraIcon)
                .icon(icon)
                .name(t(cx, message, &[]))
                .pending(writing)
                .on_press(move |window, cx| settle(&(), window, cx)),
        )
        .child(
            action_button(format!("review-comment-delete-{}", comment.id))
                .size(ButtonSize::KiraIcon)
                .icon("trash")
                .name(t(cx, git::REVIEW_COMMENTS_DELETE_TOOLTIP, &[]))
                .disabled(pending)
                .on_press(move |window, cx| remove(&(), window, cx)),
        );
    v_flex()
        .id(ElementId::Name(
            format!("review-comment-{}", comment.id).into(),
        ))
        .flex_none()
        .pad_x(Space::S4)
        .pad_y(Space::S1)
        .child(head)
        .child(mark(
            "review-comment-body",
            div().pl(Space::S4.px()).child(text(comment.body.clone())),
        ))
        .children(comment.replies.iter().map(|reply| {
            let author = muted_sm(t(cx, author_label(&reply.author), &[]));
            mark(
                "review-comment-reply",
                v_flex()
                    .pl(Space::S4.px())
                    .child(author)
                    .child(muted(reply.body.clone())),
            )
            .data("author", reply.author.clone())
        }))
        .children(error_alert("review-comment-error", failed))
        .into_any_element()
}
