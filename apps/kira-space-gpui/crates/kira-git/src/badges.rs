//! The ref badges of a commit row and the text a row is announced as.

use crate::list::RowMetrics;
use gpui::{
    AnyElement, App, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Task,
    div, prelude::FluentBuilder as _, px,
};
use kira_ui::row;
use kira_ui::scale::Radius;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;

use kira_core::text::t;
use kira_git_state::change_requests::ChangeRequests;
use kira_git_state::host::Host;
use kira_git_state::store::DecorationRef;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::controls::BadgeVariant;
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::colours;
use kira_wire::gitrpc::ChangeRequestRecord;

/// What the host calls its change requests, or the plain name while it is unknown.
pub(crate) fn change_request_noun(requests: &ChangeRequests, cx: &App) -> String {
    match requests.host() {
        Some(host) => host.change_request_noun.clone(),
        None => t(cx, common::GIT_HOST_CHANGE_REQUEST_LABEL, &[]).to_lowercase(),
    }
}

/// Opens a change request on its host. Resolves to the text to announce when that fails.
pub(crate) fn open_change_request(
    host: &Host,
    requests: &Entity<ChangeRequests>,
    number: i64,
    cx: &mut App,
) -> Task<Option<String>> {
    let noun = change_request_noun(requests.read(cx), cx);
    let open = host.open_change_request(number, cx);
    cx.spawn(async move |cx| {
        let error = open.await.err()?;
        let params = [
            ("changeRequestNoun", Arg::from(noun.as_str())),
            ("error", Arg::from(error.as_str())),
        ];
        Some(cx.update(|cx| t(cx, git::ASYNC_OPEN_CHANGE_REQUEST_ERROR, &params)))
    })
}

/// Badges past this many fold into a `+N`.
const MAX_VISIBLE: usize = 3;
/// A badge's text truncates here; the full name is its tooltip.
const MAX_LABEL: f32 = 190.0;

struct Spec {
    icon: &'static str,
    variant: BadgeVariant,
    text: SharedString,
    current: bool,
    testid: &'static str,
    ref_kind: &'static str,
}

fn spec(decoration: &DecorationRef) -> Spec {
    let plain = |icon, variant, text: String, testid| Spec {
        icon,
        variant,
        text: text.into(),
        current: false,
        testid,
        ref_kind: "",
    };
    match decoration {
        DecorationRef::Branch { name, is_head } => Spec {
            current: *is_head,
            ref_kind: "branch",
            ..plain("git-branch", BadgeVariant::Ok, name.clone(), "badge")
        },
        DecorationRef::RemoteBranch { name } => Spec {
            ref_kind: "remoteBranch",
            ..plain("cloud", BadgeVariant::Info, name.clone(), "badge")
        },
        DecorationRef::Tag { name } => {
            plain("tag", BadgeVariant::Default, name.clone(), "badge-tag")
        }
        DecorationRef::Stash { index } => Spec {
            ref_kind: "stash",
            ..plain(
                "archive",
                BadgeVariant::Default,
                format!("stash@{{{index}}}"),
                "badge",
            )
        },
        DecorationRef::Head => Spec {
            current: true,
            ..plain("git-branch", BadgeVariant::Warn, "HEAD".to_owned(), "badge")
        },
    }
}

/// A studio badge tone at the graph's row height; only the current branch is outlined.
fn pill(variant: BadgeVariant, outlined: bool) -> gpui::Div {
    let (fill, colour) = variant.colours();
    row(Space::S2)
        .min_w_0()
        .px(px(3.0))
        .round(Radius::Sm)
        .border_1()
        .when(outlined, |el| el.border_color(colour))
        .when_some(fill, |el, fill| el.bg(fill))
        .text_color(colour)
}

fn badge(spec: Spec, cx: &App) -> AnyElement {
    let mut body = pill(spec.variant, spec.current)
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
        let check = div().text_color(colours::INFO.hsla()).child(icon("check"));
        body = body.child(mark("badge-current", check).data("name", label));
    }
    mark(spec.testid, body)
        .data("kira-tip", spec.text.clone())
        .data("ref-kind", spec.ref_kind)
        .data("ref-name", spec.text)
        .flag("current", spec.current)
        .into_any_element()
}

/// A change request's state as words, and the badge tone that goes with it.
pub(crate) fn change_request_state(state: &str, cx: &App) -> (String, BadgeVariant) {
    match state {
        "open" => (t(cx, common::ACTION_OPEN_LABEL, &[]), BadgeVariant::Info),
        "draft" => (t(cx, common::DRAFT_STATUS, &[]), BadgeVariant::Default),
        "merged" => (t(cx, common::MERGED_STATUS, &[]), BadgeVariant::Ok),
        "closed" => (t(cx, common::CLOSED_STATUS, &[]), BadgeVariant::Default),
        other => (other.to_owned(), BadgeVariant::Default),
    }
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
    let (state, variant) = change_request_state(&best.state, cx);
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
    let body = pill(variant, false).child(text(format!("#{}", best.number)));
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
    wrap: impl Fn(&DecorationRef, AnyElement) -> AnyElement,
    cx: &App,
) -> Option<AnyElement> {
    if decorations.is_empty() && requests.is_empty() {
        return None;
    }
    // The badges fill their line: a tall row is a plain row plus this box.
    let mut line = div()
        .flex()
        .h(px(metrics.line))
        .font_data()
        .text_size(px(metrics.font - 1.0))
        .line_height(px(metrics.font))
        .gap_by(Space::S2)
        .min_w_0();
    for decoration in decorations.iter().take(MAX_VISIBLE) {
        line = line.child(wrap(decoration, badge(spec(decoration), cx)));
    }
    if decorations.len() > MAX_VISIBLE {
        let names: Vec<String> = decorations
            .iter()
            .map(|d| spec(d).text.to_string())
            .collect();
        let more = format!("+{}", decorations.len() - MAX_VISIBLE);
        let overflow = pill(BadgeVariant::Default, false).child(text(more));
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
