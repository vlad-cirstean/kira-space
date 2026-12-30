//! One branch row of a task card: what it says and how it is drawn.

use kira_ui::controls::{filled_mark, inked_of};
use kira_ui::layout::backed;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::{
    CHIP_RULE_H, ELBOW_INSET, ELBOW_OUT, ELBOW_PANEL_W, ELBOW_W, GROUP_INDENT, HAIRLINE, Height,
    IconSize, LEAD_INDENT, Leading, PR_GLYPH, Space, TAG_CELL_W, Width,
};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    div, px,
};
use kira_ade_state::board::graph::{BranchGraph, is_draft, short_branch_name};
use kira_ade_state::board::rebase::{
    ActKind, Fix, RowAction, base_name, fix_items, rebase_acts, row_actions,
};
use kira_ade_state::board::review::{ReviewTip, review_choice};
use kira_ade_state::board::tags::{
    CheckDot, Chip, PrLook, Tag, TagInput, Tone, branch_tag, deployment_chips, integration_chips,
    pr_look,
};
use kira_core::clock::Clock;
use kira_core::external;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::tree_panel::row_height;
use kira_i18n::format::compact_duration;
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Arg, Translator};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, Hue, MenuAt, RowMenu as _, action_button, badge,
    bounds_probe, clipped, clipped_tip, inked, named_value_chip, press_face,
};
use kira_ui::controls::{DATA_FONT, Tone as DotTone, status_dot};
use kira_ui::list::{RowLook, list_row};
use kira_ui::overlay::{TooltipCard, focus_carded, tooltip, tooltip_card};
use kira_ui::style::{KiraStyle as _, TextSize, hover_actions};
use kira_ui::tokens::{Colour, colours};
use kira_ui::{icon, mark};
use kira_wire::adewire::{Branch, ChangeRequest};

use super::PlanView;
use super::acts;
use super::branches::branch_menu_button;
use super::fit::{FitRow, FitWidth, Item};
use super::pr_tip::{self, PrTip};
use super::tip::{self, BranchTip, TipInput};
use crate::text::count;

pub(super) struct Base {
    /// The base without its first path segment, empty inside the same task.
    name: String,
    /// Someone else's branch.
    foreign: bool,
    pending: bool,
}

pub(super) struct Pr {
    look: PrLook,
    pub(super) base_ref: String,
    pub(super) title: String,
    pub(super) url: String,
    /// The host's word for it, with its number.
    label: String,
    tip: Rc<PrTip>,
}

pub(crate) struct BranchLine {
    pub(crate) id: String,
    pub(super) code_repo_id: String,
    /// The branch this row names is gone from the repository.
    pub(super) missing: bool,
    pub(super) depth: usize,
    pub(crate) repo: String,
    repo_hue: String,
    pub(crate) name: String,
    /// Behind the fold.
    pub(super) folded: bool,
    pub(super) draft: bool,
    owner: Option<String>,
    agent: bool,
    pushed: bool,
    detached: bool,
    checked_out: Option<String>,
    base: Option<Base>,
    context: String,
    tag: Tag,
    pub(super) pr: Option<Pr>,
    merged: Vec<Chip>,
    deployed: Vec<Chip>,
    pub(super) branch_url: String,
    actions: Vec<RowAction>,
    start_tip: String,
    /// The menu's fixes; `None` for a branch that is not mine.
    pub(super) fixes: Option<Vec<Fix>>,
    /// Whether Review code can open, and why.
    pub(crate) review: Option<(bool, Vec<tip::Part>)>,
    reviewing: bool,
    tip: Rc<BranchTip>,
}

fn base_of(branch: &Branch, graph: &BranchGraph, main_name: &str) -> Option<Base> {
    let pending = !branch.base_pending_from.is_empty();
    let parent = graph.parent_of.get(branch.id.as_str());
    if let Some(parent) = parent.and_then(|p| graph.by_branch.get(p)) {
        let outside = parent.task_id != branch.task_id;
        return Some(Base {
            foreign: parent.kind == "review",
            name: if outside {
                short_branch_name(&parent.name).to_string()
            } else {
                String::new()
            },
            pending,
        });
    }
    if branch.base.is_empty() || branch.base == main_name {
        return pending.then(|| Base {
            foreign: false,
            name: if branch.base.is_empty() {
                main_name.to_string()
            } else {
                branch.base.clone()
            },
            pending,
        });
    }
    Some(Base {
        foreign: !branch.base_owner.is_empty(),
        name: short_branch_name(&branch.base).to_string(),
        pending,
    })
}

/// `Forks from <base>` of a branch not created yet, the request's title of a review.
fn context_of(
    branch: &Branch,
    graph: &BranchGraph,
    request: Option<&ChangeRequest>,
    cx: &App,
) -> String {
    if !is_draft(branch) {
        return match request {
            Some(request) if branch.kind == "review" => request.title.clone(),
            _ => String::new(),
        };
    }
    let parent = graph.parent_of.get(branch.id.as_str());
    let base = parent
        .and_then(|p| graph.by_branch.get(p))
        .map(|p| p.name.as_str())
        .filter(|name| !name.is_empty())
        .or_else(|| Some(branch.base.as_str()).filter(|base| !base.is_empty()))
        .unwrap_or("main");
    t(
        cx,
        space::ADE_BASE_MARKER_DRAFT_LABEL,
        &[("base", Arg::Text(base.to_string()))],
    )
}

pub(super) struct LineInput<'a> {
    pub(super) tags: TagInput<'a>,
    pub(super) repo: String,
    /// The repo's stored palette name.
    pub(super) repo_hue: String,
    /// The hue of the task the row is listed under.
    pub(super) hue: Option<Hue>,
    pub(super) request: Option<&'a ChangeRequest>,
    pub(super) depth: usize,
    pub(super) folded: bool,
    pub(super) branch_url: String,
    pub(super) request_short: String,
    pub(super) title_of: &'a dyn Fn(&str) -> String,
    /// The repo's integration branches.
    pub(super) targets: &'a [String],
    pub(super) had_session: bool,
    pub(super) names: &'a [(&'static str, Arg)],
    /// The review window of this branch is being asked for.
    pub(super) reviewing: bool,
}

impl BranchLine {
    /// The change request's address and name.
    pub(super) fn request_link(&self) -> Option<(&str, &str)> {
        let pr = self.pr.as_ref()?;
        Some((&pr.url, &pr.label))
    }

    /// The buttons that do not fit the row.
    pub(super) fn overflow(&self) -> &[RowAction] {
        split(&self.actions).1
    }

    pub(super) fn new(input: LineInput, cx: &App) -> Self {
        let branch = input.tags.branch;
        let graph = input.tags.graph;
        let draft = is_draft(branch);
        let head = branch.detached.as_ref();
        let tags = &input.tags;
        let tag = branch_tag(tags);
        let acts = rebase_acts(branch, graph, tags.after, tags.main_name);
        let mut line = Self {
            id: branch.id.clone(),
            code_repo_id: branch.code_repo_id.clone(),
            missing: branch.branch_missing,
            depth: input.depth,
            repo: input.repo,
            repo_hue: input.repo_hue,
            name: if draft {
                t(cx, common::NEW_BRANCH_LABEL, &[])
            } else {
                branch.name.clone()
            },
            folded: input.folded,
            draft,
            owner: (branch.kind == "review").then(|| branch.owner.clone()),
            agent: branch.origin == "agent",
            pushed: !branch.remote_tip.is_empty() && branch.remote_tip == branch.tip,
            detached: head.is_some(),
            checked_out: head.filter(|d| d.head != branch.name).map(|d| {
                if d.head.is_empty() {
                    "HEAD".to_string()
                } else {
                    d.head.clone()
                }
            }),
            base: base_of(branch, graph, input.tags.main_name),
            context: context_of(branch, graph, input.request, cx),
            start_tip: t(cx, space::ADE_BOARD_BRANCH_TAG_START_TOOLTIP, input.names),
            actions: row_actions(&tag, branch, &acts, input.had_session),
            fixes: fix_items(
                branch,
                graph,
                input.targets,
                tags.after,
                tags.unpushed,
                tags.main_name,
            ),
            reviewing: input.reviewing,
            review: review_choice(branch).map(|(disabled, tip)| {
                let base = base_name(branch, graph, tags.main_name);
                (disabled, review_tip(tip, &branch.name, &base, cx))
            }),
            tag,
            branch_url: input.branch_url,
            pr: input.request.map(|request| {
                let look = pr_look(request);
                let tip = PrTip::new(request, &look, tone_colour(look.tone), cx);
                Pr {
                    base_ref: request.base_ref.clone(),
                    look,
                    title: request.title.clone(),
                    url: request.url.clone(),
                    label: input.request_short.clone(),
                    tip,
                }
            }),
            merged: integration_chips(branch),
            deployed: deployment_chips(branch),
            tip: Rc::default(),
        };
        let says_base = line.tag.kind() == "waiting" && line.base.is_some();
        let status_note = if says_base || line.tag.kind() == "remoteAhead" {
            Vec::new()
        } else {
            tag_note(&line.tag, cx)
        };
        line.tip = BranchTip::new(
            TipInput {
                branch,
                graph,
                main_name: input.tags.main_name,
                name: &line.name,
                repo: &line.repo,
                repo_hue: &line.repo_hue,
                context: &line.context,
                status: tag_label(&line.tag, cx),
                tone: line.tag.tone(),
                status_note,
                hue: input.hue,
                merged: &line.merged,
                deployed: &line.deployed,
                title_of: input.title_of,
            },
            cx,
        );
        line
    }
}

pub(super) fn tone_colour(tone: Tone) -> Colour {
    match tone {
        Tone::Red => colours::STATUS_RED,
        Tone::Amber => colours::STATUS_AMBER,
        Tone::Blue => colours::STATUS_BLUE,
        Tone::Grey => colours::STATUS_GREY,
        Tone::Green => colours::STATUS_GREEN,
        Tone::Purple => colours::STATUS_VIOLET,
    }
}

fn tag_glyph(tag: &Tag) -> &'static str {
    match tag.kind() {
        "worktreeBusy" | "preparing" => "settings-gear",
        "worktreeFailed" | "setupFailed" => "error",
        "notCreated" => "circle-large-outline",
        "merged" => "git-merge",
        "parked" => "circle-slash",
        "review" => "eye",
        "reviewConflict" | "conflict" | "rebaseConflicts" => "flame",
        "rebasePending" => "history",
        "rebaseInProgress" => "debug-pause",
        "baseMissing" => "debug-disconnect",
        "notPushed" => "cloud-upload",
        "remoteAhead" => "cloud-download",
        "behind" => "arrow-down",
        "sharesFiles" => "files",
        "waiting" => "watch",
        "baseAttention" => "warning",
        "checking" => "loading",
        "checkFailed" => "question",
        _ => "check",
    }
}

fn is_urgent(tag: &Tag) -> bool {
    matches!(
        tag.kind(),
        "worktreeFailed"
            | "setupFailed"
            | "reviewConflict"
            | "conflict"
            | "rebaseConflicts"
            | "rebasePending"
            | "rebaseInProgress"
            | "baseMissing"
    )
}

/// The `--color-tone-*-solid` fill of a tone.
fn solid_colour(tone: Tone) -> Colour {
    match tone {
        Tone::Red => colours::ERROR,
        Tone::Amber => colours::WARN,
        Tone::Blue => colours::INFO,
        Tone::Grey => colours::FG_SUBTLE,
        Tone::Green => colours::OK,
        Tone::Purple => colours::STATUS_PURPLE,
    }
}

/// A fixed column of the row, held even when empty so rows line up.
fn slot(testid: &'static str, child: Option<AnyElement>) -> impl IntoElement {
    let body = kira_ui::row(Space::S0)
        .flex_none()
        .w(Height::Control.px())
        .justify_center()
        .children(child);
    mark(testid, body)
}

fn text_of(value: &str) -> Arg {
    Arg::Text(value.to_string())
}

fn ahead(commits: i64, upstream: &str) -> [(&'static str, Arg); 2] {
    [
        ("count", count(usize::try_from(commits).unwrap_or_default())),
        ("upstream", text_of(upstream)),
    ]
}

/// The words of a tag.
fn tag_label(tag: &Tag, cx: &App) -> String {
    use kira_i18n::messages::catalog::space as s;
    match tag {
        Tag::WorktreeCreating => t(cx, s::ADE_BOARD_BRANCH_TAG_WORKTREE_CREATING_LABEL, &[]),
        Tag::WorktreeRemoving => t(cx, s::ADE_BOARD_BRANCH_TAG_WORKTREE_REMOVING_LABEL, &[]),
        Tag::WorktreeFailed { .. } => t(cx, s::ADE_BOARD_BRANCH_TAG_WORKTREE_FAILED_LABEL, &[]),
        Tag::NotCreated => t(cx, s::ADE_BOARD_BRANCH_TAG_NOT_CREATED_LABEL, &[]),
        Tag::Preparing { since_ms } => {
            let elapsed = Clock::now(cx).as_millisecond().saturating_sub(*since_ms);
            let duration = compact_duration(
                &Translator::new(Clock::locale(cx).clone()),
                elapsed as f64,
                false,
            );
            t(
                cx,
                s::ADE_BOARD_BRANCH_TAG_PREPARING_LABEL,
                &[("duration", Arg::Text(duration))],
            )
        }
        Tag::SetupFailed => t(cx, s::ADE_NEEDS_KIND_SETUP_FAILED_LABEL, &[]),
        Tag::Merged => t(cx, common::MERGED_STATUS, &[]),
        Tag::Parked => t(cx, s::ADE_BOARD_NO_TRACKING_LABEL, &[]),
        Tag::Review => t(cx, common::REVIEW_LABEL, &[]),
        Tag::ReviewConflict { .. } | Tag::Conflict { .. } | Tag::RebaseConflicts { .. } => {
            t(cx, s::ADE_BOARD_BRANCH_TAG_CONFLICT_LABEL, &[])
        }
        Tag::RebasePending { .. } => t(cx, s::ADE_BOARD_BRANCH_TAG_REBASE_PENDING_LABEL, &[]),
        Tag::RebaseInProgress => t(cx, s::ADE_BOARD_BRANCH_TAG_REBASE_IN_PROGRESS_LABEL, &[]),
        Tag::BaseMissing { .. } => t(cx, s::ADE_BOARD_BRANCH_TAG_BASE_MISSING_LABEL, &[]),
        Tag::PairCheckFailed | Tag::CheckFailed { .. } => {
            t(cx, s::ADE_BOARD_BRANCH_TAG_CHECK_FAILED_LABEL, &[])
        }
        Tag::NotPushed => t(cx, s::ADE_BOARD_BRANCH_TAG_NOT_PUSHED_LABEL, &[]),
        Tag::RemoteAhead { count: n, upstream } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_REMOTE_AHEAD_LABEL,
            &ahead(*n, upstream),
        ),
        Tag::Behind { behind, base } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_BEHIND_LABEL,
            &[
                ("behind", Arg::Text(behind.to_string())),
                ("base", text_of(base)),
            ],
        ),
        Tag::SharesFiles { branch, .. } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_SHARES_FILES_LABEL,
            &[("branch", text_of(short_branch_name(branch)))],
        ),
        Tag::Waiting { owner, .. } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_WAITING_LABEL,
            &[("owner", text_of(owner))],
        ),
        Tag::BaseConflict => t(cx, s::ADE_BOARD_BRANCH_TAG_BASE_CONFLICT_LABEL, &[]),
        Tag::BaseBehind => t(cx, s::ADE_BOARD_BRANCH_TAG_BASE_BEHIND_LABEL, &[]),
        Tag::Checking => t(cx, s::ADE_BOARD_BRANCH_TAG_CHECKING_LOADING, &[]),
        Tag::Clean => t(cx, s::ADE_BOARD_BRANCH_TAG_CLEAN_LABEL, &[]),
    }
}

/// The tag's sentence split at the branches it names, which the card shows as chips.
fn tag_note(tag: &Tag, cx: &App) -> Vec<tip::Part> {
    use kira_i18n::messages::catalog::space as s;
    let branch = Arg::Text(tip::BRANCH_SLOT.to_string());
    let base = Arg::Text(tip::BASE_SLOT.to_string());
    match tag {
        Tag::RebasePending { from, to } => {
            let args = [("from", branch), ("to", base)];
            let message = s::ADE_BOARD_BRANCH_TAG_REBASE_PENDING_NOTE_HINT;
            tip::parts(&t(cx, message, &args), from, to)
        }
        Tag::BaseMissing { base: name } => {
            let message = s::ADE_BOARD_BRANCH_TAG_BASE_MISSING_TOOLTIP;
            tip::parts(&t(cx, message, &[("base", base)]), "", name)
        }
        _ => vec![(None, tag_tip(tag, cx))],
    }
}

/// The sentence behind a tag, shown on hover.
fn tag_tip(tag: &Tag, cx: &App) -> String {
    use kira_i18n::messages::catalog::space as s;
    match tag {
        Tag::WorktreeCreating => t(cx, s::ADE_BOARD_BRANCH_TAG_WORKTREE_CREATING_TOOLTIP, &[]),
        Tag::WorktreeRemoving => t(cx, s::ADE_BOARD_BRANCH_TAG_WORKTREE_REMOVING_TOOLTIP, &[]),
        Tag::WorktreeFailed { error } => error.clone(),
        Tag::Preparing { .. } => t(cx, s::ADE_BOARD_BRANCH_TAG_PREPARING_TOOLTIP, &[]),
        Tag::SetupFailed => t(cx, s::ADE_BOARD_BRANCH_TAG_SETUP_FAILED_TOOLTIP, &[]),
        Tag::Merged => t(cx, s::ADE_BOARD_BRANCH_TAG_MERGED_TOOLTIP, &[]),
        Tag::Parked => t(cx, s::ADE_BOARD_BRANCH_TAG_PARKED_TOOLTIP, &[]),
        Tag::Review => t(cx, s::ADE_BOARD_BRANCH_TAG_REVIEW_TOOLTIP, &[]),
        Tag::ReviewConflict { with, files } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_REVIEW_OVERLAP_TOOLTIP,
            &[
                ("branch", text_of(with)),
                ("files", Arg::Text(files.join(", "))),
            ],
        ),
        Tag::Conflict { with, files } => t(
            cx,
            s::ADE_REBASE_CONFLICT_WITH_TOOLTIP,
            &[
                ("base", text_of(with)),
                ("files", Arg::Text(files.join(", "))),
            ],
        ),
        Tag::RebaseConflicts { base, files } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_REBASE_CONFLICTS_TOOLTIP,
            &[
                ("base", text_of(base)),
                ("files", Arg::Text(files.join(", "))),
            ],
        ),
        Tag::RebasePending { from, to } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_REBASE_PENDING_NOTE_HINT,
            &[("from", text_of(from)), ("to", text_of(to))],
        ),
        Tag::RebaseInProgress => t(cx, s::ADE_BOARD_BRANCH_TAG_REBASE_IN_PROGRESS_TOOLTIP, &[]),
        Tag::BaseMissing { base } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_BASE_MISSING_TOOLTIP,
            &[("base", text_of(base))],
        ),
        Tag::PairCheckFailed => t(cx, s::ADE_BOARD_BRANCH_TAG_PAIR_CHECK_FAILED_TOOLTIP, &[]),
        Tag::NotPushed => t(cx, s::ADE_BOARD_BRANCH_TAG_NOT_PUSHED_TOOLTIP, &[]),
        Tag::RemoteAhead { count: n, upstream } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_REMOTE_AHEAD_TOOLTIP,
            &ahead(*n, upstream),
        ),
        Tag::Behind { behind, base } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_BEHIND_TOOLTIP,
            &[
                ("count", count(usize::try_from(*behind).unwrap_or_default())),
                ("base", text_of(base)),
            ],
        ),
        Tag::SharesFiles { branch, file } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_SHARES_FILES_TOOLTIP,
            &[("branch", text_of(branch)), ("file", text_of(file))],
        ),
        Tag::Waiting { branch, .. } => t(
            cx,
            s::ADE_BOARD_BRANCH_TAG_WAITING_TOOLTIP,
            &[("branch", text_of(branch))],
        ),
        Tag::BaseConflict | Tag::BaseBehind => {
            t(cx, s::ADE_BOARD_BRANCH_TAG_BASE_ATTENTION_TOOLTIP, &[])
        }
        Tag::Checking => t(cx, s::ADE_BOARD_BRANCH_TAG_CHECKING_TOOLTIP, &[]),
        Tag::CheckFailed { reason } if !reason.is_empty() => reason.clone(),
        Tag::CheckFailed { .. } => t(cx, s::ADE_BOARD_BRANCH_TAG_CHECK_FAILED_LABEL, &[]),
        Tag::Clean => t(cx, s::ADE_BOARD_BRANCH_TAG_CLEAN_TOOLTIP, &[]),
        Tag::NotCreated => t(cx, s::ADE_BOARD_BRANCH_TAG_NOT_CREATED_TOOLTIP, &[]),
    }
}

pub(super) fn pr_glyph(
    testid: &'static str,
    row_id: &str,
    pr: &Pr,
    focus: &FocusHandle,
) -> impl IntoElement + use<> {
    let look = &pr.look;
    let url = pr.url.clone();
    let checks_dot = look.checks.as_ref().map(|(_, dot)| {
        let tone = match dot {
            CheckDot::Ok => DotTone::Ok,
            CheckDot::Error => DotTone::Error,
            CheckDot::Warn => DotTone::Warn,
        };
        let dot = status_dot(tone, matches!(dot, CheckDot::Warn), None);
        div().absolute().right_0().bottom_0().child(dot)
    });
    let id = SharedString::from(format!("{testid}-{row_id}"));
    let body = press_face(id, focus, pr.title.clone(), move |_, cx| {
        external::open_url(&url, cx);
    })
    .flex()
    .items_center()
    .flex_none()
    .relative()
    .justify_center()
    .size(px(PR_GLYPH))
    .child(inked_of(
        tone_colour(look.tone),
        icon(look.icon).sized(IconSize::Sm),
    ))
    .children(checks_dot);
    let mut data: Vec<(&'static str, String)> = vec![
        ("pr-state", look.state.clone()),
        ("tone", look.tone.name().to_string()),
    ];
    if let Some((checks, _)) = &look.checks {
        data.push(("checks", checks.clone()));
    }
    if let Some(review) = look.review {
        data.push(("review", review.to_string()));
    }
    if let Some(mergeable) = look.mergeable {
        data.push(("mergeable", mergeable.to_string()));
    }
    if look.auto_merge {
        data.push(("auto-merge", "true".to_string()));
    }
    for (name, total) in [("comments", look.comments), ("reviews", look.reviews)] {
        if let Some(total) = total {
            data.push((name, total.to_string()));
        }
    }
    let marked = focus.clone();
    focus_carded(body, pr_tip::card(&pr.tip), focus, move |body| {
        let mut glyph = mark(testid, body).focus(&marked);
        for (name, value) in data {
            glyph = glyph.data(name, value);
        }
        glyph.into_any_element()
    })
}

fn chip_line(testid: &'static str, chip: &Chip) -> impl IntoElement + use<> {
    mark(
        testid,
        inked(
            if chip.stale {
                colours::STATUS_AMBER
            } else {
                colours::FG_MUTED
            },
            chip.label.clone(),
        )
        .flex_none()
        .text_scale(TextSize::Sm),
    )
}

const ROW_GROUP: &str = "ade-branch-row";

fn review_tip(tip: ReviewTip, branch: &str, base: &str, cx: &App) -> Vec<tip::Part> {
    let (message, changes) = match tip {
        ReviewTip::CreateFirst => (space::ADE_BOARD_REVIEW_CHOICE_CREATE_FIRST_TOOLTIP, 0),
        ReviewTip::BaseMissing => (space::ADE_REBASE_BASE_MISSING_TOOLTIP, 0),
        ReviewTip::Nothing => (space::ADE_BOARD_REVIEW_CHOICE_NOTHING_TOOLTIP, 0),
        ReviewTip::Uncommitted { count } => (
            space::ADE_BOARD_REVIEW_CHOICE_REVIEW_UNCOMMITTED_TOOLTIP,
            count,
        ),
        ReviewTip::Mixed { count } => (space::ADE_BOARD_REVIEW_CHOICE_REVIEW_MIXED_TOOLTIP, count),
        ReviewTip::Review => (space::ADE_BOARD_REVIEW_CHOICE_REVIEW_TOOLTIP, 0),
    };
    let args = [
        ("branch", text_of(tip::BRANCH_SLOT)),
        ("base", text_of(tip::BASE_SLOT)),
        ("count", count(changes)),
    ];
    tip::parts(&t(cx, message, &args), branch, base)
}

/// How a row's button looks and says.
struct Face {
    testid: &'static str,
    icon: &'static str,
    label: String,
    tip: TooltipCard,
    disabled: bool,
}

fn face(action: &RowAction, start_tip: &str, cx: &App) -> Face {
    match action {
        RowAction::ForcePush => Face {
            testid: "ade-force-push",
            icon: "repo-force-push",
            label: t(cx, common::FORCE_PUSH_LABEL, &[]),
            tip: tooltip_card("git push --force-with-lease".to_string()),
            disabled: false,
        },
        RowAction::Start => Face {
            testid: "ade-start",
            icon: "debug-start",
            label: t(cx, common::ACTION_START_LABEL, &[]),
            tip: tooltip_card(start_tip.to_string()),
            disabled: false,
        },
        RowAction::Act(act) => {
            let (testid, icon) = match act.kind {
                ActKind::ChangeBase { .. } => ("ade-change-base", "git-branch"),
                _ if act.id == "queue" => ("ade-queue-after", "list-ordered"),
                _ => ("ade-rebase", "repo-sync"),
            };
            Face {
                testid,
                icon,
                label: acts::short_label(act, cx),
                tip: tip::tip_card(act, cx),
                disabled: act.disabled,
            }
        }
    }
}

/// Every button but the first moves to the menu when there are more than two.
fn split(actions: &[RowAction]) -> (&[RowAction], &[RowAction]) {
    if actions.len() <= 2 {
        (actions, &[])
    } else {
        actions.split_at(1)
    }
}

fn action_of(
    row_id: &str,
    start_tip: &str,
    action: &RowAction,
    view: &Entity<PlanView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let face = face(action, start_tip, cx);
    let key = match action {
        RowAction::Act(act) => act.id,
        _ => face.testid,
    };
    let (view, branch, action) = (view.clone(), row_id.to_string(), action.clone());
    let queue = face.testid == "ade-queue-after";
    let button = action_button(face.testid)
        .focus_key(format!("{key}-{row_id}"))
        .icon(face.icon)
        .name(face.label)
        .size(ButtonSize::KiraIcon)
        .disabled(face.disabled)
        .tooltip(face.tip)
        .on_press(move |window, cx| {
            view.update(cx, |this, cx| {
                this.row_action(&branch, &action, window, cx);
            });
        });
    if queue {
        button.variant(ButtonVariant::DialogDanger)
    } else {
        button
    }
}

fn review_button(row: &BranchLine, view: &Entity<PlanView>, cx: &App) -> Option<AnyElement> {
    let (disabled, tip) = row.review.as_ref()?;
    let (view, branch) = (view.clone(), row.id.clone());
    let label = t(cx, space::ADE_BOARD_TASK_MENU_REVIEW_CODE_LABEL, &[]);
    let button = action_button("ade-branch-review")
        .focus_key(format!("ade-branch-review-{}", row.id))
        .icon("git-compare")
        .name(label.clone())
        .size(ButtonSize::KiraIcon)
        .disabled(*disabled)
        .pending(row.reviewing)
        .tooltip(
            tip::review_card(label, tip.clone()).shortcut(chord(ShortcutId::AdeReviewCode, cx)),
        )
        .on_press(move |window, cx| {
            view.update(cx, |this, cx| this.open_review(&branch, window, cx));
        });
    Some(button.into_any_element())
}

struct Actions {
    pinned: Option<gpui::Div>,
    hovered: gpui::Div,
}

/// The actions of the row's state. Queue after is a warning, so it stays without a hover; the
/// rest lie over the name while the row is hovered.
fn actions(row: &BranchLine, focus: &FocusHandle, view: &Entity<PlanView>, cx: &App) -> Actions {
    let (shown, _) = split(&row.actions);
    let (pinned, hovered): (Vec<&RowAction>, Vec<&RowAction>) = shown
        .iter()
        .partition(|a| matches!(a, RowAction::Act(act) if act.id == "queue"));
    let review = review_button(row, view, cx);
    let buttons = kira_ui::row(Space::S0)
        .h_full()
        .pl(Space::S6.px())
        .child(branch_menu_button(row, view, cx))
        .children(
            hovered
                .iter()
                .map(|a| action_of(&row.id, &row.start_tip, a, view, cx)),
        )
        .children(review);
    let cluster = backed(colours::BG_CHROME, buttons);
    let pinned = (!pinned.is_empty()).then(|| {
        kira_ui::row(Space::S2).flex_none().children(
            pinned
                .iter()
                .map(|a| action_of(&row.id, &row.start_tip, a, view, cx)),
        )
    });
    Actions {
        pinned,
        hovered: div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .flex()
            .child(hover_actions(
                "ade-branch-actions",
                cluster,
                ROW_GROUP,
                focus,
                false,
            )),
    }
}

fn tag_redundant(row: &BranchLine) -> bool {
    let merged_pr = row.pr.as_ref().is_some_and(|pr| pr.look.state == "merged");
    merged_pr && row.tag == Tag::Merged
}

/// Where the branch's work has arrived: what it merged into, then where it is deployed, as many
/// as fit, a warning kept over a pass.
fn landed_row(row: &BranchLine, ruled: bool, align_end: bool) -> FitRow {
    let count = row.merged.len() + row.deployed.len();
    let merged = row.merged.iter().map(|c| ("ade-branch-merged", c));
    let deployed = row.deployed.iter().map(|c| ("ade-branch-deployed", c));
    let items = merged
        .chain(deployed)
        .enumerate()
        .map(|(at, (testid, chip))| {
            let line = chip_line(testid, chip);
            // A rule splits where the work merged from where it runs.
            let element = if ruled && !row.merged.is_empty() && at == row.merged.len() {
                let rule = kira_ui::column(Space::S0)
                    .w(px(HAIRLINE))
                    .h(px(CHIP_RULE_H));
                let rule = kira_ui::layout::backed(colours::BORDER, rule)
                    .flex_none()
                    .self_center();
                kira_ui::row(Space::S2)
                    .flex_none()
                    .child(rule)
                    .child(line)
                    .into_any_element()
            } else {
                line.into_any_element()
            };
            let urgency = if chip.stale { count } else { 0 };
            Item {
                rank: urgency + count - at,
                element,
            }
        })
        .collect();
    FitRow {
        width: FitWidth::Fill,
        height: Leading::L18.px(),
        gap: Space::S2.px(),
        step: None,
        items,
        left_out: 0,
        more: Box::new(|hidden| {
            badge("ade-landed-more")
                .label(format!("+{hidden}"))
                .into_any_element()
        }),
        tail: None,
        align_end,
    }
}

/// The board's base marker: plain text under no chip.
fn base_text(row: &BranchLine) -> Option<AnyElement> {
    let base = row
        .base
        .as_ref()
        .filter(|b| !b.name.is_empty() || b.pending)?;
    let colour = if base.pending {
        colours::STATUS_AMBER
    } else if base.foreign {
        colours::STATUS_BLUE
    } else {
        colours::FG_SUBTLE
    };
    let body = kira_ui::row(Space::S1)
        .min_w_0()
        .max_wide(Width::W20)
        .text_scale(TextSize::Sm)
        .text_color(colour.hsla())
        .child(icon("git-branch").sized(IconSize::Xs))
        .children((!base.name.is_empty()).then(|| clipped(base.name.clone())));
    let mut marked = mark("ade-base-marker", body.font_family(DATA_FONT)).font_data();
    if base.pending {
        marked = marked.data("pending", "true");
    }
    Some(marked.into_any_element())
}

/// A base inside the same task has no name; the board hides its marker, the panel keeps it.
fn base_marker(row: &BranchLine, unnamed: bool) -> Option<gpui::AnyElement> {
    let base = row
        .base
        .as_ref()
        .filter(|b| unnamed || !b.name.is_empty() || b.pending)?;
    let variant = if base.pending {
        BadgeVariant::Warn
    } else if base.foreign {
        BadgeVariant::Info
    } else {
        BadgeVariant::Default
    };
    let mut chip = named_value_chip(
        "ade-base-marker",
        "branch",
        "git-branch",
        base.name.clone(),
        variant,
    );
    if base.pending {
        chip = chip.attr("pending", "true");
    }
    // Web `max-w-28`.
    Some(
        div()
            .flex()
            .min_w_0()
            .max_wide(Width::W28)
            .child(chip)
            .into_any_element(),
    )
}

fn repo_chip(row: &BranchLine) -> impl IntoElement + use<> {
    let hue = Hue::from_name(&row.repo_hue);
    badge("ade-branch-repo")
        .variant(BadgeVariant::Chip)
        .hue(hue)
        .truncate(true)
        .label(row.repo.clone())
}

/// Owner, sparkle, pushed and checked-out marks; a long one is cut.
fn marks(row: &BranchLine, cx: &App) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if let Some(owner) = row.owner.clone() {
        let pill = badge("ade-owner-pill").truncate(true).label(owner);
        // A short name stays whole; the branch name is cut first.
        let pill = div().flex().flex_none().max_w(Width::W24.px()).child(pill);
        out.push(pill.into_any_element());
    }
    if row.agent {
        out.push(
            mark(
                "ade-branch-agent",
                div().child(icon("sparkle").sized(IconSize::Sm)),
            )
            .into_any_element(),
        );
    }
    if row.pushed {
        let label = t(cx, space::ADE_ARTIFACTS_STATUS_PUSHED_STATUS, &[]);
        out.push(badge("ade-branch-pushed").label(label).into_any_element());
    }
    if let Some(branch) = row.checked_out.clone() {
        let label = t(
            cx,
            space::ADE_PLAN_BRANCH_ROW_CHECKED_OUT_LABEL,
            &[("branch", Arg::Text(branch))],
        );
        let pill = badge("ade-branch-checked-out")
            .variant(BadgeVariant::Warn)
            .truncate(true)
            .label(label);
        out.push(pill.into_any_element());
    }
    out
}

/// `tipped` gives a cut name its own card, where no row card says it.
fn name_line(row: &BranchLine, colour: Colour, tipped: bool) -> impl IntoElement + use<> {
    mark(
        "ade-branch-name",
        div()
            .min_w_0()
            .font_data()
            .line_height(Leading::L18.px())
            .text_color(if row.draft || row.detached {
                colours::FG_SUBTLE.hsla()
            } else {
                colour.hsla()
            })
            .map(|el| {
                if tipped {
                    let id = format!("ade-branch-name-{}", row.id);
                    el.child(clipped_tip(id, row.name.clone()))
                } else {
                    el.child(clipped(row.name.clone()))
                }
            }),
    )
    .font_data()
}

fn context_line(row: &BranchLine) -> Option<AnyElement> {
    (!row.context.is_empty()).then(|| {
        mark(
            "ade-branch-context",
            div()
                .flex_1()
                .min_w_0()
                .relative()
                .tall(Height::ControlSm)
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .line_height(Leading::L18.px())
                // Laid out of flow, so the text is shaped at its final width alone.
                .child(clipped(row.context.clone()).absolute().inset_0()),
        )
        .into_any_element()
    })
}

fn tag_mark(row: &BranchLine, cx: &App) -> gpui::AnyElement {
    let tip = tag_tip(&row.tag, cx);
    let (glyph, urgent) = (tag_glyph(&row.tag), is_urgent(&row.tag));
    let mark_glyph = icon(glyph).sized(IconSize::Sm);
    // An urgent state fills its circle; the rest only colour the glyph.
    let ink = if urgent {
        colours::BG_CHROME
    } else {
        tone_colour(row.tag.tone())
    };
    let body = if urgent {
        filled_mark(px(TAG_CELL_W), solid_colour(row.tag.tone())).child(mark_glyph)
    } else {
        div().flex_none().child(mark_glyph)
    };
    let body = body
        .id(SharedString::from(format!("ade-tag-{}", row.id)))
        .role(Role::Image)
        .aria_label(SharedString::from(tag_label(&row.tag, cx)))
        .delayed_tooltip(tooltip(tip, None));
    let mut tag = mark("ade-tag", body)
        .kind(row.tag.kind())
        .tone(row.tag.tone().name())
        .data("icon", glyph);
    if urgent {
        tag = tag.data("urgent", "true");
    }
    // The mark reads its ink from outside itself.
    inked_of(ink, tag).into_any_element()
}

pub(super) fn draw(
    row: &BranchLine,
    focus: FocusHandle,
    pr_focus: &FocusHandle,
    view: &Entity<PlanView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let muted = colours::FG_MUTED;
    let base = base_text(row);
    let tag = tag_mark(row, cx);
    // A merged request's glyph already says so.
    let redundant = tag_redundant(row);
    let cluster = actions(row, &focus, view, cx);
    // Fixed columns, so heads, branches and spans line up: repo, name, request, tag. A pinned
    // warning takes the end of the name.
    let repo = div()
        .flex()
        .flex_none()
        .wide(Width::W16)
        .overflow_hidden()
        .child(repo_chip(row));
    // The row's card opens from the name and its marks only, clear of the actions at the end.
    let facts_at = Rc::default();
    let tipped = kira_ui::row(Space::S3)
        .id(tip::part_id("facts", &row.id))
        .delayed_tooltip(tip::builder(&row.tip, Rc::clone(&facts_at)))
        .relative()
        .child(bounds_probe(facts_at))
        .min_w_0()
        .children(marks(row, cx))
        .child(name_line(row, muted, false))
        .children(base);
    let facts = kira_ui::row(Space::S3)
        .flex_1()
        .min_w_0()
        .h_full()
        .child(tipped)
        .child(context_line(row).unwrap_or_else(|| div().flex_1().into_any_element()));
    // The actions lie beside the facts, not in them: hovering one opens its own card only.
    let named = div()
        .relative()
        .flex()
        .flex_1()
        .min_w_0()
        .tall(Height::Control)
        .child(facts)
        .child(cluster.hovered);
    let main = kira_ui::row(Space::S3)
        .child(repo)
        .child(mark("ade-branch-cell", named))
        .children(
            cluster
                .pinned
                .map(|pinned| mark("ade-branch-danger", pinned)),
        )
        .child(slot(
            "ade-branch-pr-slot",
            row.pr
                .as_ref()
                .map(|pr| pr_glyph("ade-branch-pr", &row.id, pr, pr_focus).into_any_element()),
        ))
        .child(slot("ade-branch-tag-slot", (!redundant).then_some(tag)));
    let chips = !row.merged.is_empty() || !row.deployed.is_empty();
    let second = chips.then(|| {
        let at = Rc::default();
        mark(
            "ade-branch-line2",
            div()
                .id(tip::part_id("line2", &row.id))
                .delayed_tooltip(tip::builder(&row.tip, Rc::clone(&at)))
                .relative()
                .child(bounds_probe(at))
                .flex()
                .ml(px(LEAD_INDENT))
                .h(Leading::L18.px())
                .child(landed_row(row, true, true)),
        )
    });
    let (pick_view, pick_branch) = (view.clone(), row.id.clone());
    let menu = row_menu(&row.id, view);
    list_row("ade-branch-row", row.id.clone())
        .focus_key(format!("ade-branch-row-{}", row.id))
        .focus_handle(&focus)
        .look(RowLook {
            ground: Some(colours::BG_CHROME.hsla()),
            ..RowLook::default()
        })
        .height_px(if chips {
            Height::BoardRow.px()
        } else {
            row_height(cx)
        })
        .group(ROW_GROUP)
        .row_menu(move |at, window, cx| menu(at, window, cx))
        .on_press(move |_, cx| {
            pick_view.update(cx, |this, cx| this.show_branch(&pick_branch, cx));
        })
        .leading(mark(
            "ade-branch-indent",
            div()
                .relative()
                .flex_none()
                .h_full()
                .w(Space::S6.px() * row.depth as f32)
                .children((row.depth > 0).then(|| kira_ui::elbow(ELBOW_W).right(px(ELBOW_INSET)))),
        ))
        .body(mark(
            "ade-branch-grid",
            kira_ui::column(Space::S1)
                .flex_1()
                .min_w_0()
                .child(main)
                .children(second),
        ))
        .data("branch-id", row.id.clone())
        .data("depth", row.depth.to_string())
}

fn row_menu(row_id: &str, view: &Entity<PlanView>) -> MenuAt {
    let (view, branch) = (view.clone(), row_id.to_string());
    Rc::new(move |at, window, cx| {
        view.update(cx, |this, cx| this.open_row_menu(&branch, at, window, cx));
    })
}

/// The left padding of a task panel row at `depth`: the web's `rowIndent`.
pub(super) fn panel_indent(depth: usize) -> Pixels {
    Space::S3.px() + px(GROUP_INDENT) * depth as f32
}

/// The first cell of a task panel row; the text of every row starts after it.
pub(super) fn panel_lead(cell: Div) -> impl IntoElement {
    let cell = cell.relative().flex_none().w(px(TAG_CELL_W));
    mark("ade-row-lead", cell).data("slot", "ade-row-lead")
}

/// The row as the task panel lists it: no click, the actions always shown, `menu` last.
pub(super) fn draw_panel(
    row: &BranchLine,
    menu: AnyElement,
    focus: FocusHandle,
    view: &Entity<PlanView>,
    cx: &App,
) -> impl IntoElement + use<> {
    let (shown, overflow) = split(&row.actions);
    let more = (!overflow.is_empty()).then(|| {
        let (view, branch) = (view.clone(), row.id.clone());
        let button = action_button("ade-branch-more")
            .focus_key(format!("ade-branch-more-{}", row.id))
            .icon("kebab-vertical")
            .name(t(cx, common::MORE_ACTIONS_TOOLTIP, &[]))
            .size(ButtonSize::KiraIcon)
            .on_press_at(move |bounds, window, cx| {
                let at = bounds.bottom_left();
                view.update(cx, |this, cx| {
                    this.open_row_menu(&branch, at, window, cx);
                });
            });
        button.into_any_element()
    });
    let actions = kira_ui::row(Space::S2)
        .flex_none()
        .children(
            shown
                .iter()
                .map(|a| action_of(&row.id, &row.start_tip, a, view, cx)),
        )
        .children(more)
        .children(review_button(row, view, cx))
        .child(menu);
    // The side is narrow: a line each for the facts with the actions, the name and the landed
    // marks, and nothing wraps.
    let facts_at = Rc::default();
    let facts = kira_ui::row(Space::S3)
        .id(tip::part_id("panel-facts", &row.id))
        .delayed_tooltip(tip::builder(&row.tip, Rc::clone(&facts_at)))
        .relative()
        .child(bounds_probe(facts_at))
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(div().flex().min_w_0().child(repo_chip(row)))
        .children(base_marker(row, true))
        .children(marks(row, cx))
        .children(context_line(row));
    let first = kira_ui::row(Space::S3).child(facts).child(actions);
    let landed = (!row.merged.is_empty() || !row.deployed.is_empty()).then(|| {
        let at = Rc::default();
        div()
            .id(tip::part_id("panel-landed", &row.id))
            .delayed_tooltip(tip::builder(&row.tip, Rc::clone(&at)))
            .relative()
            .child(bounds_probe(at))
            .flex()
            .child(landed_row(row, false, false))
    });
    let name_at = Rc::default();
    let name = div()
        .id(tip::part_id("panel-name", &row.id))
        .delayed_tooltip(tip::builder(&row.tip, Rc::clone(&name_at)))
        .relative()
        .child(bounds_probe(name_at))
        .child(name_line(row, colours::FG, true));
    let content = kira_ui::column(Space::S1)
        .flex_1()
        .min_w_0()
        .child(first)
        .child(name)
        .children(landed);
    let lead = div().flex().items_center().tall(Height::ControlSm);
    let body = kira_ui::row(Space::S2)
        .id(SharedString::from(format!("ade-task-branch-{}", row.id)))
        .items_start()
        .pad_y(Space::S1)
        .pr(Space::S2.px())
        .pl(panel_indent(row.depth))
        .child(panel_lead(
            lead.children(
                (row.depth > 0).then(|| kira_ui::elbow(ELBOW_PANEL_W).left(px(-ELBOW_OUT))),
            )
            .child(tag_mark(row, cx)),
        ))
        .child(content);
    let body = body
        .track_focus(&focus)
        .row_menu(&focus, row_menu(&row.id, view));
    mark("ade-task-branch", body)
        .data("slot", "ade-row")
        .data("branch-id", row.id.clone())
        .data("depth", row.depth.to_string())
}
