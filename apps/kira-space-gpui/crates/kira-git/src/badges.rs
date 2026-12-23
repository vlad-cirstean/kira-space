//! The ref badges of a commit row and the text a row is announced as.

use crate::list::RowMetrics;
use gpui::{
    AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};
use kira_core::text::t;
use kira_git_state::store::DecorationRef;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::Colour;
use kira_ui::tokens::{colours, lengths};
use kira_wire::gitrpc::ChangeRequestRecord;

/// Badges past this many fold into a `+N`.
const MAX_VISIBLE: usize = 3;
/// A badge's text truncates here; the full name is its tooltip.
const MAX_LABEL: f32 = 190.0;

struct Spec {
    icon: &'static str,
    tone: &'static str,
    text: SharedString,
    current: bool,
    testid: &'static str,
    ref_kind: &'static str,
}

fn spec(decoration: &DecorationRef) -> Spec {
    let plain = |icon, tone, text: String, testid| Spec {
        icon,
        tone,
        text: text.into(),
        current: false,
        testid,
        ref_kind: "",
    };
    match decoration {
        DecorationRef::Branch { name, is_head } => Spec {
            current: *is_head,
            ref_kind: "branch",
            ..plain("git-branch", "ok", name.clone(), "badge")
        },
        DecorationRef::RemoteBranch { name } => Spec {
            ref_kind: "remoteBranch",
            ..plain("cloud", "info", name.clone(), "badge")
        },
        DecorationRef::Tag { name } => plain("tag", "default", name.clone(), "badge-tag"),
        DecorationRef::Stash { index } => Spec {
            ref_kind: "stash",
            ..plain("archive", "default", format!("stash@{{{index}}}"), "badge")
        },
        DecorationRef::Head => Spec {
            current: true,
            ..plain("git-branch", "warn", "HEAD".to_owned(), "badge")
        },
    }
}

fn tone_colour(tone: &str) -> Colour {
    match tone {
        "ok" => colours::OK,
        "info" => colours::INFO,
        "warn" => colours::WARN_TEXT,
        _ => colours::FG_MUTED,
    }
}

fn pill(colour: gpui::Hsla) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .min_w_0()
        .px(px(lengths::S_2))
        .rounded(px(lengths::RADIUS_SM))
        .border_1()
        .border_color(colour)
        .text_color(colour)
}

fn badge(spec: Spec, cx: &App) -> AnyElement {
    let colour = tone_colour(spec.tone).hsla();
    let mut body = pill(colour)
        .child(mark("badge-icon", div().child(icon(spec.icon))).data("icon", spec.icon))
        .child(
            div()
                .min_w_0()
                .max_w(px(MAX_LABEL))
                .truncate()
                .child(text(spec.text.clone())),
        );
    if spec.current {
        let label = t(cx, git::COMMON_CURRENT_BRANCH_TOOLTIP, &[]);
        body = body.child(mark("badge-current", div().child(icon("check"))).data("name", label));
    }
    mark(spec.testid, body)
        .data("kira-tip", spec.text.clone())
        .data("ref-kind", spec.ref_kind)
        .data("ref-name", spec.text)
        .flag("current", spec.current)
        .into_any_element()
}

/// One badge per commit: open, then draft, merged, closed, newest first within one.
fn change_request_badge(requests: &[ChangeRequestRecord], cx: &App) -> Option<AnyElement> {
    let precedence = |state: &str| match state {
        "open" => 0,
        "draft" => 1,
        "merged" => 2,
        _ => 3,
    };
    let best = requests
        .iter()
        .min_by_key(|r| (precedence(&r.state), -r.updated_at, r.number))?;
    let (state, tone) = match best.state.as_str() {
        "open" => (t(cx, common::ACTION_OPEN_LABEL, &[]), "info"),
        "draft" => (t(cx, common::DRAFT_STATUS, &[]), "default"),
        "merged" => (t(cx, common::MERGED_STATUS, &[]), "ok"),
        "closed" => (t(cx, common::CLOSED_STATUS, &[]), "default"),
        other => (other.to_owned(), "default"),
    };
    let mut tip = format!("{}\n{state}", best.title);
    if requests.len() > 1 {
        let count = Arg::Count((requests.len() - 1) as i64);
        let more = t(
            cx,
            git::REF_BADGE_CHANGE_REQUEST_MORE_TOOLTIP,
            &[("count", count)],
        );
        tip = format!("{tip}\n{more}");
    }
    let body = pill(tone_colour(tone).hsla()).child(text(format!("#{}", best.number)));
    Some(
        mark("badge-change-request", body)
            .data("kira-tip", tip)
            .data("change-request-number", best.number.to_string())
            .into_any_element(),
    )
}

/// The badge line of a row; `None` for a row with neither a ref nor a change request.
pub(crate) fn ref_badges(
    decorations: &[DecorationRef],
    requests: &[ChangeRequestRecord],
    metrics: RowMetrics,
    cx: &App,
) -> Option<AnyElement> {
    if decorations.is_empty() && requests.is_empty() {
        return None;
    }
    // The badges fill their line: a tall row is a plain row plus this box.
    let mut line = div()
        .flex()
        .h(px(metrics.line))
        .text_size(px(metrics.font - 2.0))
        .line_height(px(metrics.font))
        .gap(px(lengths::S_2))
        .min_w_0();
    for decoration in decorations.iter().take(MAX_VISIBLE) {
        line = line.child(badge(spec(decoration), cx));
    }
    if decorations.len() > MAX_VISIBLE {
        let names: Vec<String> = decorations
            .iter()
            .map(|d| spec(d).text.to_string())
            .collect();
        let more = format!("+{}", decorations.len() - MAX_VISIBLE);
        let overflow = pill(colours::FG_MUTED.hsla()).child(text(more));
        line = line.child(mark("badge", overflow).data("kira-tip", names.join(", ")));
    }
    line = line.children(change_request_badge(requests, cx));
    Some(line.into_any_element())
}

/// "subject, author, date, decorations": what a screen reader hears for a row.
pub(crate) fn row_label(
    subject: &str,
    author: &str,
    date: &str,
    decorations: &[DecorationRef],
    cx: &App,
) -> String {
    let mut parts = vec![subject.to_owned(), author.to_owned(), date.to_owned()];
    if !decorations.is_empty() {
        let named: Vec<String> = decorations
            .iter()
            .map(|d| {
                let name = Arg::from(spec(d).text.as_ref());
                match d {
                    DecorationRef::Branch { is_head: true, .. } => t(
                        cx,
                        git::GRID_DECORATION_CURRENT_BRANCH_ARIA,
                        &[("name", name)],
                    ),
                    DecorationRef::Branch { .. } => {
                        t(cx, git::GRID_DECORATION_BRANCH_ARIA, &[("name", name)])
                    }
                    DecorationRef::RemoteBranch { .. } => t(
                        cx,
                        git::GRID_DECORATION_REMOTE_BRANCH_ARIA,
                        &[("name", name)],
                    ),
                    DecorationRef::Tag { .. } => {
                        t(cx, git::GRID_DECORATION_TAG_ARIA, &[("name", name)])
                    }
                    DecorationRef::Stash { .. } => t(cx, git::TOOLBAR_STASH_LABEL, &[]),
                    DecorationRef::Head => t(cx, git::GRID_DECORATION_HEAD_ARIA, &[]),
                }
            })
            .collect();
        parts.push(named.join(", "));
    }
    parts.join(", ")
}
