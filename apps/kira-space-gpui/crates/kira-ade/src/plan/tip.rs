//! The hover card of a branch row: its state and the facts behind it.

use kira_ui::controls::inked;
use kira_ui::controls::inked_medium;
use kira_ui::scale::{Space, Width};
use kira_ui::{Side, column, row, ruled};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyView, App, Div, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div,
};
use kira_ade_state::board::graph::{BranchGraph, short_branch_name};
use kira_ade_state::board::rebase::Act;
use kira_ade_state::board::tags::{Chip, ChipKind, Tone};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{BadgeVariant, ChipVariant, Hue, badge, branch_chip, named_colour_chip};
use kira_ui::overlay::{TooltipCard, tooltip_card, tooltip_of};
use kira_ui::tokens::colours;
use kira_ui::{KiraStyle as _, TextSize, mark, text};
use kira_wire::adewire::Branch;

use super::acts;
use crate::text::count;

/// Holds a `{base}` slot apart from the sentence around it.
const SLOT: char = '\u{1}';

#[derive(Default)]
struct Row {
    label: String,
    value: String,
    note: String,
    stale: bool,
    testid: Option<&'static str>,
}

/// The tip's own words, translated when the row is built: the card body has no `App`.
#[derive(Default)]
struct Words {
    status: String,
    owner: String,
    base: String,
    inferred: String,
    agent: String,
}

#[derive(Default)]
pub(super) struct BranchTip {
    words: Words,
    name: String,
    repo: String,
    repo_hue: String,
    /// `Forks from <base>` or a review's title, when no base row says it.
    context: String,
    status: String,
    tone: Option<Tone>,
    status_note: String,
    owner: Option<String>,
    /// The sentence around the base's name, the name, and whether it was inferred.
    base: Option<(String, String, String, bool)>,
    rows: Vec<Row>,
    agent: bool,
}

pub(super) struct TipInput<'a> {
    pub(super) branch: &'a Branch,
    pub(super) graph: &'a BranchGraph<'a>,
    pub(super) main_name: &'a str,
    pub(super) repo_hue: &'a str,
    pub(super) name: &'a str,
    pub(super) repo: &'a str,
    pub(super) context: &'a str,
    pub(super) status: String,
    pub(super) tone: Tone,
    pub(super) status_note: String,
    pub(super) merged: &'a [Chip],
    pub(super) deployed: &'a [Chip],
    pub(super) title_of: &'a dyn Fn(&str) -> String,
}

fn arg(value: &str) -> Arg {
    Arg::Text(value.to_string())
}

/// Where the branch starts, unless that is the main branch and nothing is pending.
fn base_row(input: &TipInput, cx: &App) -> Option<(String, String, String, bool)> {
    let branch = input.branch;
    let pending = !branch.base_pending_from.is_empty();
    let parent = input
        .graph
        .parent_of
        .get(branch.id.as_str())
        .and_then(|p| input.graph.by_branch.get(p));
    let slot = arg(&SLOT.to_string());
    let (name, sentence) = if let Some(parent) = parent {
        let sentence = if parent.kind == "review" {
            t(
                cx,
                space::ADE_BASE_MARKER_STARTS_FROM_OWNER_TOOLTIP,
                &[("base", slot), ("owner", arg(&parent.owner))],
            )
        } else {
            let message = if parent.task_id == branch.task_id {
                space::ADE_BASE_MARKER_STARTS_FROM_NOT_MAIN_TOOLTIP
            } else {
                space::ADE_BASE_MARKER_STARTS_FROM_OTHER_TASK_TOOLTIP
            };
            t(cx, message, &[("base", slot)])
        };
        (parent.name.clone(), sentence)
    } else if branch.base.is_empty() || branch.base == input.main_name {
        if !pending {
            return None;
        }
        let name = if branch.base.is_empty() {
            input.main_name
        } else {
            &branch.base
        };
        let message = space::ADE_BASE_MARKER_STARTS_FROM_TOOLTIP;
        (name.to_string(), t(cx, message, &[("base", slot)]))
    } else if branch.base_owner.is_empty() {
        let message = space::ADE_BASE_MARKER_STARTS_FROM_NOT_MAIN_TOOLTIP;
        (branch.base.clone(), t(cx, message, &[("base", slot)]))
    } else {
        let args = [("base", slot), ("owner", arg(&branch.base_owner))];
        let message = space::ADE_BASE_MARKER_STARTS_FROM_OWNER_TOOLTIP;
        (branch.base.clone(), t(cx, message, &args))
    };
    let (before, after) = slotted(&sentence);
    Some((before, name, after, branch.base_inferred))
}

/// The tooltip of an act's button: its sentence with the base as a branch chip.
pub(super) fn tip_card(act: &Act, cx: &App) -> TooltipCard {
    let (before, after) = slotted(&acts::sentence(act, &SLOT.to_string(), cx));
    let base = act.base.clone();
    tooltip_card(String::new()).body(move || {
        let chip = badge("branch-chip")
            .variant(BadgeVariant::Info)
            .icon("git-branch")
            .attr("var", "base")
            .label(base.clone());
        chipped(before.clone(), chip, after.clone()).into_any_element()
    })
}

pub(super) const BRANCH_SLOT: &str = "\u{1}";
pub(super) const BASE_SLOT: &str = "\u{2}";

/// A run of a sentence: the variable it filled, if one, and its words.
pub(super) type Part = (Option<&'static str>, String);

/// A sentence rendered with the branch and base slots, split at them.
pub(super) fn parts(sentence: &str, branch: &str, base: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = sentence;
    while let Some(at) = rest.find(['\u{1}', '\u{2}']) {
        parts.push((None, rest[..at].to_string()));
        let (var, value) = if rest[at..].starts_with(BRANCH_SLOT) {
            ("branch", branch)
        } else {
            ("base", base)
        };
        parts.push((Some(var), value.to_string()));
        rest = &rest[at + 1..];
    }
    parts.push((None, rest.to_string()));
    parts.retain(|(_, words)| !words.is_empty());
    parts
}

/// The review button's tooltip: its label, then what it compares.
pub(crate) fn review_card(title: String, parts: Vec<Part>) -> TooltipCard {
    tooltip_card(title).body(move || {
        let words = parts.iter().map(|(var, words)| match var {
            Some(var) => mark("ade-review-var", inked_medium(colours::FG, words.clone()))
                .data("var", *var)
                .into_any_element(),
            None => text(words.clone()).into_any_element(),
        });
        let line = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .max_wide(Width::W70)
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .children(words);
        mark("tooltip-details-hint", line).into_any_element()
    })
}

/// The words around [`SLOT`] in a rendered sentence.
fn slotted(sentence: &str) -> (String, String) {
    let (before, after) = sentence.split_once(SLOT).unwrap_or((sentence, ""));
    (before.to_string(), after.to_string())
}

/// A sentence with an element where its variable stood.
fn chipped(before: String, chip: impl IntoElement, after: String) -> Div {
    kira_ui::row(Space::S0)
        .flex_wrap()
        .child(text(before))
        .child(chip)
        .child(text(after))
}

/// Set when the branch's worktree is elsewhere, or another live row shares the branch.
fn attach_row(input: &TipInput, cx: &App) -> Option<Row> {
    let branch = input.branch;
    let (title, note) = if let Some(detached) = &branch.detached {
        if !detached.head.is_empty() {
            let args = [("branch", arg(&branch.name)), ("head", arg(&detached.head))];
            (
                space::ADE_PLAN_BRANCH_ROW_SWITCHED_LABEL,
                t(
                    cx,
                    space::ADE_PLAN_BRANCH_ROW_DETACHED_SWITCHED_TOOLTIP,
                    &args,
                ),
            )
        } else {
            let holder = &detached.holder;
            let message = match holder.kind.as_str() {
                "task" => space::ADE_PLAN_BRANCH_ROW_DETACHED_TASK_TOOLTIP,
                "main" => space::ADE_PLAN_BRANCH_ROW_DETACHED_MAIN_TOOLTIP,
                "other" => space::ADE_PLAN_BRANCH_ROW_DETACHED_OTHER_TOOLTIP,
                _ => space::ADE_PLAN_BRANCH_ROW_DETACHED_NONE_TOOLTIP,
            };
            let mut args = vec![
                ("branch", arg(&branch.name)),
                ("worktree", arg(&holder.worktree)),
            ];
            if holder.kind == "task" {
                args.push(("task", Arg::Text((input.title_of)(&holder.task_id))));
            }
            (
                space::ADE_PLAN_BRANCH_ROW_CHECKED_OUT_ELSEWHERE_LABEL,
                t(cx, message, &args),
            )
        }
    } else if !branch.shared.is_empty() && !branch.worktree.is_empty() {
        let tasks: Vec<_> = branch
            .shared
            .iter()
            .map(|peer| (input.title_of)(&peer.task_id))
            .collect();
        let args = [("tasks", Arg::Text(tasks.join(", ")))];
        (
            space::ADE_PLAN_BRANCH_ROW_SHARED_TASKS_LABEL,
            t(cx, space::ADE_PLAN_BRANCH_ROW_SHARED_TOOLTIP, &args),
        )
    } else {
        return None;
    };
    Some(Row {
        label: t(cx, common::WORKTREE_LABEL, &[]),
        value: t(cx, title, &[]),
        note,
        ..Row::default()
    })
}

fn chip_note(chip: &Chip, cx: &App) -> String {
    let subject = arg(&chip.subject);
    let detail = arg(&chip.detail);
    let noted = !chip.detail.is_empty();
    match chip.kind {
        ChipKind::Merged => t(
            cx,
            space::ADE_BOARD_CHIP_MERGED_UP_TO_DATE_TOOLTIP,
            &[("target", subject)],
        ),
        ChipKind::MergeStale if noted => t(
            cx,
            space::ADE_BOARD_CHIP_STALE_HINT,
            &[("target", subject), ("note", detail)],
        ),
        ChipKind::MergeStale => t(
            cx,
            space::ADE_BOARD_CHIP_STALE_DEFAULT_HINT,
            &[("target", subject)],
        ),
        ChipKind::Deployed => t(
            cx,
            space::ADE_BOARD_CHIP_DEPLOYED_TOOLTIP,
            &[("env", subject), ("sha", detail)],
        ),
        ChipKind::DeployUnknown if noted => chip.detail.clone(),
        ChipKind::DeployUnknown => t(
            cx,
            space::ADE_BOARD_CHIP_DEPLOY_UNKNOWN_TOOLTIP,
            &[("env", subject)],
        ),
        ChipKind::DeployStale if noted => t(
            cx,
            space::ADE_BOARD_CHIP_DEPLOY_STALE_TOOLTIP,
            &[("env", subject), ("note", detail)],
        ),
        ChipKind::DeployStale => t(
            cx,
            space::ADE_BOARD_CHIP_DEPLOY_STALE_DEFAULT_TOOLTIP,
            &[("env", subject), ("sha", arg(&chip.sha))],
        ),
    }
}

impl BranchTip {
    pub(super) fn new(input: TipInput, cx: &App) -> Rc<Self> {
        let branch = input.branch;
        let mut rows = Vec::new();
        let fact = |label, value: String, testid| Row {
            label: t(cx, label, &[]),
            value,
            testid: Some(testid),
            ..Row::default()
        };
        if !branch.name.is_empty() && (branch.ahead > 0 || branch.behind > 0) {
            let value = t(
                cx,
                space::ADE_BRANCH_AHEAD_BEHIND_LABEL,
                &[
                    ("ahead", Arg::Text(branch.ahead.to_string())),
                    ("behind", Arg::Text(branch.behind.to_string())),
                ],
            );
            let label = common::MODULE_COMMITS_LABEL;
            rows.push(fact(label, value, "ade-branch-tip-commits"));
        }
        if branch.upstream_behind > 0 {
            let upstream = branch.upstream.trim_start_matches("refs/remotes/");
            let waiting = usize::try_from(branch.upstream_behind).unwrap_or_default();
            let value = t(
                cx,
                space::ADE_BRANCH_REMOTE_AHEAD_LABEL,
                &[("count", count(waiting)), ("upstream", arg(upstream))],
            );
            let label = space::ADE_BRANCH_REMOTE_LABEL;
            rows.push(fact(label, value, "ade-branch-tip-remote"));
        }
        if let Some(stat) = branch.diff_stat.as_ref().filter(|s| s.files > 0) {
            let files = usize::try_from(stat.files).unwrap_or_default();
            let value = t(
                cx,
                space::ADE_BRANCH_CHANGES_LABEL,
                &[
                    ("count", count(files)),
                    ("added", Arg::Text(stat.added.to_string())),
                    ("deleted", Arg::Text(stat.deleted.to_string())),
                ],
            );
            rows.push(fact(common::CHANGES_LABEL, value, "ade-branch-tip-changes"));
        }
        rows.extend(attach_row(&input, cx));
        for (heading, chips) in [
            (space::ADE_BRANCH_MERGED_INTO_LABEL, input.merged),
            (space::ADE_BRANCH_DEPLOYED_TO_LABEL, input.deployed),
        ] {
            rows.extend(chips.iter().enumerate().map(|(i, chip)| Row {
                label: if i == 0 {
                    t(cx, heading, &[])
                } else {
                    String::new()
                },
                value: chip.label.clone(),
                // A merge up to date is said by its check mark.
                note: if chip.kind == ChipKind::Merged {
                    String::new()
                } else {
                    chip_note(chip, cx)
                },
                stale: chip.stale,
                testid: None,
            }));
        }
        let base = base_row(&input, cx);
        Rc::new(Self {
            words: Words {
                status: t(cx, common::FIELD_STATUS_LABEL, &[]),
                owner: t(cx, space::ADE_ROW_TIP_OWNER_LABEL, &[]),
                base: t(cx, space::COMMON_BASE_LABEL, &[]),
                inferred: t(cx, space::ADE_BRANCH_BASE_INFERRED_LABEL, &[]),
                agent: t(cx, space::ADE_AGENT_ORIGIN_TOOLTIP, &[]),
            },
            name: input.name.to_string(),
            repo: input.repo.to_string(),
            repo_hue: input.repo_hue.to_string(),
            context: if base.is_some() {
                String::new()
            } else {
                input.context.to_string()
            },
            status: input.status,
            tone: Some(input.tone),
            status_note: input.status_note,
            owner: (branch.kind == "review").then(|| short_branch_name(&branch.owner).to_string()),
            base,
            rows,
            agent: branch.origin == "agent",
        })
    }

    fn draw(&self) -> AnyElement {
        let line = |label: String, value: AnyElement| {
            row(Space::S3)
                .items_start()
                .child(kira_ui::controls::muted(label).flex_none().wide(Width::W24))
                .child(div().min_w_0().flex_1().child(value))
        };
        let status = kira_ui::column(Space::S0)
            .items_start()
            .child(
                badge("ade-chip")
                    .variant(self.tone.map_or(BadgeVariant::Chip, tag_variant))
                    .label(self.status.clone()),
            )
            .when(!self.status_note.is_empty(), |el| {
                el.child(mark(
                    "ade-branch-tip-status-note",
                    kira_ui::controls::muted(self.status_note.clone()),
                ))
            });
        let mut list =
            column(Space::S1).child(line(self.words.status.clone(), status.into_any_element()));
        if let Some(owner) = &self.owner {
            let owner = text(owner.clone()).into_any_element();
            list = list.child(line(self.words.owner.clone(), owner));
        }
        if let Some((before, name, after, inferred)) = &self.base {
            let chip = mark(
                "ade-branch-tip-base",
                div().child(branch_chip(name.clone(), ChipVariant::Default)),
            )
            .data("var", "base");
            let sentence = chipped(before.clone(), chip, after.clone());
            let note = inferred.then(|| {
                mark(
                    "ade-branch-tip-base-inferred",
                    kira_ui::controls::muted(self.words.inferred.clone()),
                )
            });
            let value = kira_ui::column(Space::S0).child(sentence).children(note);
            list = list.child(line(self.words.base.clone(), value.into_any_element()));
        }
        for row in &self.rows {
            let value = if row.stale {
                inked(colours::STATUS_AMBER, row.value.clone())
            } else {
                div().child(text(row.value.clone()))
            };
            let value = value.when(row.testid == Some("ade-branch-tip-changes"), |el| {
                el.font_data()
            });
            let value = match row.testid {
                Some(testid) => mark(testid, value).into_any_element(),
                None => value.into_any_element(),
            };
            let column = kira_ui::column(Space::S0)
                .child(value)
                .when(!row.note.is_empty(), |el| {
                    el.child(kira_ui::controls::muted(row.note.clone()))
                });
            list = list.child(line(row.label.clone(), column.into_any_element()));
        }
        let hint = self.agent.then(|| {
            let hint = kira_ui::controls::muted(self.words.agent.clone());
            mark("ade-branch-tip-agent", hint)
        });
        let hue = Hue::from_name(&self.repo_hue);
        let name = named_colour_chip("ade-branch-tip-name", hue, self.name.clone());
        let repo = named_colour_chip("ade-repo-tag", hue, self.repo.clone()).data_font(false);
        let card = column(Space::S2)
            .text_scale(TextSize::Sm)
            .max_wide(Width::W90)
            .child(
                row(Space::S3)
                    .flex_wrap()
                    .child(name)
                    .child(div().flex_none().child(repo)),
            )
            .when(!self.context.is_empty(), |el| {
                el.child(kira_ui::controls::muted(self.context.clone()))
            })
            .child(ruled(Side::Top, Space::S0, None))
            .child(
                mark("key-value-list", list)
                    .data("slot", "key-value-list")
                    .data("density", "compact"),
            )
            .children(hint);
        mark("ade-branch-tip", card).into_any_element()
    }
}

/// The pill that says a board tone; a merged one is `Ok`, as its ink elsewhere.
fn tag_variant(tone: Tone) -> BadgeVariant {
    match tone {
        Tone::Red => BadgeVariant::Error,
        Tone::Amber => BadgeVariant::Warn,
        Tone::Blue => BadgeVariant::Info,
        Tone::Green | Tone::Purple => BadgeVariant::Ok,
        Tone::Grey => BadgeVariant::Default,
    }
}

/// The builder for `tooltip(..)` of an element that shows `tip`.
pub(super) fn builder(tip: &Rc<BranchTip>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let tip = tip.clone();
    tooltip_of(tooltip_card(String::new()).body(move || tip.draw()))
}

/// The testid-free id of a row part that carries the tip.
pub(super) fn part_id(part: &str, row_id: &str) -> SharedString {
    SharedString::from(format!("ade-branch-{part}-{row_id}"))
}
