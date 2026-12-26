//! The approval kinds of the database tools: how a `db.query` and an `exec.run` card read.

use crate::field_error;
use kira_core::view::approval::data_pair;
use kira_ui::ScrollThumbs as _;
use kira_ui::ThumbsOf as _;
use kira_ui::column;
use kira_ui::controls::clipped;
use kira_ui::controls::data_of;
use kira_ui::controls::data_text;
use kira_ui::controls::muted;
use kira_ui::controls::subtle;
use kira_ui::controls::tint;
use kira_ui::controls::{Press, pressable};
use kira_ui::grow;
use kira_ui::icon::engine_icon;
use kira_ui::list::row_action;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::panel::{GripKey, resize_grip};
use kira_ui::row;
use kira_ui::scale;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, ClipboardItem, Context, DragMoveEvent,
    Entity, FocusHandle, Font, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div, font, px,
};
use kira_core::announce::announce;
use kira_core::approvals::{ApprovalKind, ApprovalsView, Fact, Risk, Tone, Verdict, WherePart};
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::Question;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::view::approval::{boxed, detail_row};
use kira_core::view::confirm::ask_view;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::windows::Windows;
use kira_editor::{EditorLanguage, FittedCode, Tints};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_i18n::{Translator, format};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::api::reference::spans;
use kira_studio::beautify;
use kira_studio::connections::mcp::Enforcement;
use kira_studio::sql::{SqlDialect, format_sql};
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::forms::{Tint, field_legend, section_heading};
use kira_ui::forms::{ToggleSize, ToggleSpec, ToggleVariant, form_checkbox, toggle_button};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::point_popover;
use kira_ui::overlay::tooltip::{tooltip, tooltip_card, tooltip_of};
use kira_ui::style::{FocusRing as _, faded};
use kira_ui::tokens::colours;
use kira_wire::approvals::Item;
use kira_wire::bridge::{
    DB_MCP_SERVICE_PENDING_RESPONSE, DbMcpApprovalArgs, DbMcpPendingKeep, DbMcpPendingResponse,
    KEPT_VARS_SERVICE_CLEAR, KEPT_VARS_SERVICE_DROP_STAGED, KEPT_VARS_SERVICE_REVEAL,
    KEPT_VARS_SERVICE_REVEAL_STAGED, KEPT_VARS_SERVICE_VALUE, KeptClearArgs, KeptDropStagedArgs,
    KeptEntryView, KeptRevealArgs, KeptRevealStagedArgs, KeptValueArgs, MASK_RULES_SERVICE_LIST,
    MaskRulesListArgs,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::exec;
use super::exec_card::ExecCard;
use super::panels::InputsPanel;
use super::request_line::request_line;
use crate::settings::settings_dialog;

/// The kinds a connection's engine icon names; another one is named in words.
const ENGINES: [&str; 10] = [
    "postgres",
    "mariadb",
    "mysql",
    "sqlite",
    "clickhouse",
    "mongodb",
    "redis",
    "kafka",
    "sqs",
    "s3",
];
const MAX_PLAN_ISSUES: usize = 2;
/// A revealed secret hides itself again.
const REVEAL_GRACE: Duration = Duration::from_secs(60);
/// The temporary variables pane of the settings dialog.
const KEPT_SECTION: &str = "Studio MCP variables";

/// [`ApprovalKind::target_icon`] of a request on a database connection.
macro_rules! database_target {
    () => {
        fn target_icon(&self, item: &Item) -> Option<AnyElement> {
            engine_icon(&item.target.kind)
                .map(|brand| mark("kind-icon", div().flex_none().child(brand)).into_any_element())
        }
    };
}

/// The operation and footer labels of a held result that waits to be sent.
macro_rules! held_result {
    () => {
        fn operation(&self, _item: &Item, cx: &App) -> SharedString {
            t(cx, common::FIELD_RESULT_LABEL, &[]).into()
        }

        fn labels(&self, _item: &Item, cx: &App) -> Option<(SharedString, SharedString)> {
            Some(send_labels(cx))
        }
    };
}
pub(super) use held_result;

pub(crate) fn kinds() -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
    vec![
        ("db.query", Rc::new(DbQuery)),
        ("db.exemption", Rc::new(DbExemption)),
        ("db.response", Rc::new(DbResponse)),
        ("exec.run", Rc::new(ExecRun)),
        ("exec.response", Rc::new(super::response::ExecResponse)),
        ("script.run", Rc::new(super::script::ScriptRun)),
    ]
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct KeptUse {
    id: String,
    name: String,
    r#type: String,
    items: i64,
    secret: bool,
    preview: String,
    preview_truncated: bool,
    created_at: String,
    expires_at: String,
    pending: bool,
    source: KeptSource,
    sites: Vec<KeptSite>,
    /// The allowed hosts, which only the settings list shows.
    #[serde(skip)]
    origin: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct KeptSource {
    kind: String,
    request: String,
    client: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct KeptSite {
    field: String,
    index: usize,
    /// UTF-16 offsets in the field as sent.
    from: usize,
    to: usize,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PlanIssue {
    severity: String,
    message: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Plan {
    estimated_rows_read: Option<f64>,
    threshold_rows: i64,
    issues: Vec<PlanIssue>,
    issues_omitted: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Query {
    statement: String,
    mode: String,
    detected: String,
    enforcement: String,
    #[serde(default)]
    explain: bool,
    #[serde(default)]
    plan: Option<Plan>,
    #[serde(default)]
    host: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    params: Option<Vec<String>>,
    #[serde(default)]
    placeholders: Option<Vec<String>>,
    #[serde(default)]
    kept: Option<Vec<KeptUse>>,
    /// What db.exemption adds.
    #[serde(default)]
    reason: String,
    #[serde(default)]
    limits: Option<Vec<LimitHit>>,
    #[serde(flatten)]
    filter: exec::Filter,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LimitHit {
    limit: String,
    measured: f64,
    max: f64,
    unit: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Pair {
    name: String,
    value: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Body {
    content_type: String,
    text: String,
    truncated: bool,
    /// curl's form fields; `text` is then empty.
    form: Option<Vec<Pair>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Input {
    pub(super) name: String,
    pub(super) state: String,
    #[serde(rename = "keepMinutes")]
    pub(super) keep_minutes: Option<i64>,
}

#[derive(Deserialize)]
pub(super) struct Request {
    method: String,
    url: String,
    host: String,
    #[serde(default)]
    headers: Vec<Pair>,
    #[serde(default)]
    body: Option<Body>,
    #[serde(default)]
    variables: Vec<Pair>,
    #[serde(default)]
    kept: Option<Vec<KeptUse>>,
    #[serde(default)]
    inputs: Vec<Input>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Stage {
    binary: String,
    raw: String,
    view: Option<exec::View>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Note {
    text: String,
}

#[derive(Deserialize)]
struct Exec {
    effect: String,
    declared: String,
    outside: bool,
    #[serde(default)]
    raw: String,
    #[serde(default)]
    facts: Vec<Note>,
    #[serde(default)]
    server: String,
    #[serde(default)]
    stage: Option<Stage>,
    #[serde(default)]
    request: Option<Request>,
    #[serde(default)]
    view: Option<exec::View>,
    #[serde(default)]
    notes: Option<Vec<exec::Note>>,
    #[serde(flatten)]
    filter: exec::Filter,
}

impl Exec {
    /// The kept variables a request reads; a pending one has no stored row.
    fn kept(&self) -> Vec<KeptUse> {
        let kept = self.request.as_ref().and_then(|r| r.kept.as_deref());
        let held = kept.unwrap_or_default().iter().filter(|u| !u.pending);
        held.cloned().collect()
    }
}

fn parse<T: DeserializeOwned>(item: &Item) -> Option<T> {
    T::deserialize(&item.payload).ok()
}

fn fact(text: impl Into<SharedString>, tone: Tone, icon: &'static str) -> Fact {
    Fact {
        text: text.into(),
        tone,
        icon,
        ..Fact::default()
    }
}

fn risk(text: impl Into<SharedString>, tone: Tone, testid: &'static str) -> Risk {
    Risk {
        text: text.into(),
        tone,
        testid: Some(testid.into()),
        tooltip: None,
        limit: None,
    }
}

fn verdict(
    label: String,
    tone: Tone,
    hue: Option<&'static str>,
    icon: &'static str,
    facts: Vec<Fact>,
) -> Verdict {
    Verdict {
        label: label.into(),
        tone,
        hue,
        icon,
        facts,
        ..Verdict::default()
    }
}

/// Chips for the kept variables a request uses and the names its keep stores.
fn kept_facts(kept: &[KeptUse], keeps: &[String], prefix: &str, cx: &App) -> Vec<Fact> {
    let mut out = Vec::new();
    if !kept.is_empty() {
        let names: Vec<&str> = kept.iter().map(|u| u.name.as_str()).collect();
        let words = t(
            cx,
            studio::KEPT_CHIP_USES_STATUS,
            &[("names", names.join(", ").into())],
        );
        let sources: Vec<String> = kept
            .iter()
            .map(|u| {
                t(
                    cx,
                    studio::KEPT_RISK_SOURCE_LABEL,
                    &[
                        ("name", u.name.clone().into()),
                        ("request", u.source.request.clone().into()),
                    ],
                )
            })
            .collect();
        let mut chip = fact(words, Tone::Neutral, "symbol-variable");
        chip.testid = Some(format!("{prefix}-kept").into());
        chip.tooltip = Some(sources.join("\n").into());
        out.push(chip);
    }
    if !keeps.is_empty() {
        let names = [("names", keeps.join(", ").into())];
        let words = t(cx, studio::KEPT_CHIP_KEEPS_STATUS, &names);
        let mut chip = fact(words, Tone::Neutral, "symbol-variable");
        chip.testid = Some(format!("{prefix}-kept-writes").into());
        out.push(chip);
    }
    out
}

/// The tag for a kept variable that expires before the card does.
fn kept_risk(kept: &[KeptUse], item: &Item, testid: &'static str, cx: &App) -> Option<Risk> {
    let early = |u: &KeptUse| instant(&u.expires_at, cx).is_some_and(|at| at < item.expires_at);
    (item.expires_at > 0 && kept.iter().any(early)).then(|| {
        let words = t(cx, studio::KEPT_RISK_EXPIRING_STATUS, &[]);
        risk(words, Tone::Warn, testid)
    })
}

struct DbQuery;

impl DbQuery {
    fn class_words(class: &str) -> Option<Message> {
        Some(match class {
            "read" => studio::PROJECT_CONNECTION_DIALOG_MCP_READ_LABEL,
            "write" => studio::PROJECT_CONNECTION_DIALOG_MCP_WRITE_LABEL,
            "ddl" => studio::PROJECT_CONNECTION_DIALOG_MCP_DDL_LABEL,
            "unknown" => studio::DB_MCP_APPROVAL_TARGET_UNCLASSIFIED_LABEL,
            _ => return None,
        })
    }

    /// Kira's own check is not the database's, so it earns a badge and the kind badge no lock.
    fn read_verdict(item: &Item, p: &Query, mut facts: Vec<Fact>, cx: &App) -> Verdict {
        let hint = match p.enforcement.as_str() {
            "session" => studio::DB_MCP_APPROVAL_READ_ONLY_SESSION_HINT,
            "app" => studio::DB_MCP_APPROVAL_READ_ONLY_APP_HINT,
            _ => studio::DB_MCP_APPROVAL_READ_ONLY_NONE_HINT,
        };
        let mut wording = t(cx, hint, &[]);
        if item.target.read_only {
            let also = t(cx, studio::DB_MCP_APPROVAL_READ_ONLY_CONNECTION_HINT, &[]);
            wording = kira_i18n::format::join_sentences(&[&wording, &also]);
        }
        let by_app = p.enforcement == "app";
        if by_app {
            let words = t(cx, studio::DB_MCP_APPROVAL_FACT_CHECKED_BY_KIRA_STATUS, &[]);
            let mut chip = fact(words, Tone::Caution, "shield");
            chip.tooltip = Some(wording.clone().into());
            facts.insert(0, chip);
        }
        let (message, hue, icon) = if p.explain {
            (studio::CONSOLE_EXPLAIN_LABEL, "explain", "graph")
        } else if p.mode == "masked" {
            (studio::DB_MCP_APPROVAL_OP_MASKED_READ_LABEL, "read", "eye")
        } else {
            (
                studio::PROJECT_CONNECTION_DIALOG_MCP_READ_LABEL,
                "read",
                "eye",
            )
        };
        let mut out = verdict(t(cx, message, &[]), Tone::Ok, Some(hue), icon, facts);
        if !by_app {
            out.lock = true;
            out.tooltip = Some(wording.into());
        }
        out
    }

    /// `with_rows` is off where an exceeded row limit already says the estimate.
    fn plan_risks(plan: &Plan, with_rows: bool, cx: &App) -> Vec<Risk> {
        let mut out = Vec::new();
        if let Some(rows) = plan.estimated_rows_read.filter(|_| with_rows) {
            let over = rows > plan.threshold_rows as f64;
            if over || plan.issues.iter().any(|i| i.severity == "warn") {
                let args = [
                    ("rows", Arg::Count(rows as i64)),
                    ("limit", Arg::Count(plan.threshold_rows)),
                ];
                let (message, tone) = if over {
                    (studio::DB_MCP_APPROVAL_PLAN_ROWS_OVER_STATUS, Tone::Warn)
                } else {
                    (
                        studio::DB_MCP_APPROVAL_PLAN_ROWS_UNDER_STATUS,
                        Tone::Neutral,
                    )
                };
                out.push(risk(
                    t(cx, message, &args),
                    tone,
                    "db-mcp-approval-plan-rows",
                ));
            }
        }
        for issue in plan.issues.iter().take(MAX_PLAN_ISSUES) {
            let tone = if issue.severity == "warn" {
                Tone::Warn
            } else {
                Tone::Neutral
            };
            let mut line = risk(issue.message.clone(), tone, "db-mcp-approval-plan-issue");
            line.tooltip = Some(issue.message.clone().into());
            out.push(line);
        }
        let rest = plan.issues.len().saturating_sub(MAX_PLAN_ISSUES) as i64 + plan.issues_omitted;
        if rest > 0 {
            let words = t(cx, common::MORE_LABEL, &[("count", Arg::Count(rest))]);
            out.push(risk(words, Tone::Warn, "approval-risk"));
        }
        out
    }
}

/// What db.query, db.exemption and exec.run say about reviewing the result.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Review {
    review_offered: bool,
    review_result: bool,
    mode: String,
}

/// "Review result": already on by settings it is checked and fixed, else a tick rides the approval.
fn review_option(
    item: &Item,
    view: &Entity<ApprovalsView>,
    exec: bool,
    cx: &mut App,
) -> Option<AnyElement> {
    let review = parse::<Review>(item).filter(|r| r.review_offered)?;
    let ticked = view
        .read(cx)
        .option(&item.id)
        .and_then(|o| o.get("reviewResult")?.as_bool())
        .unwrap_or(false);
    let testid = if exec {
        "exec-approval-review-result"
    } else {
        "db-mcp-approval-review-result"
    };
    let label = t(cx, studio::DB_MCP_APPROVAL_REVIEW_RESULT_SHORT_LABEL, &[]);
    let (view, id) = (view.clone(), item.id.clone());
    let checkbox = form_checkbox(testid, label)
        .plain()
        .checked(review.review_result || ticked)
        .disabled(review.review_result)
        .on_change(move |on, _, cx| {
            view.update(cx, |view, cx| {
                view.set_option(&id, serde_json::json!({ "reviewResult": on }));
                cx.notify();
            });
        });
    let mut holder = div().id("approval-review").flex_none().child(checkbox);
    if review.review_result {
        let why = if exec {
            t(cx, studio::DB_MCP_APPROVAL_EXEC_REVIEW_RESULT_ON_BODY, &[])
        } else {
            t(
                cx,
                studio::DB_MCP_APPROVAL_REVIEW_RESULT_ON_BODY,
                &[("mode", review.mode.into())],
            )
        };
        holder = holder.delayed_tooltip(tooltip(why, None));
    }
    Some(holder.into_any_element())
}

impl ApprovalKind for DbQuery {
    database_target!();

    fn footer_option(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        cx: &mut App,
    ) -> Option<AnyElement> {
        review_option(item, view, false, cx)
    }

    fn operation(&self, item: &Item, cx: &App) -> SharedString {
        let p = parse::<Query>(item);
        let message = match &p {
            Some(p) if p.explain => Some(studio::CONSOLE_EXPLAIN_LABEL),
            Some(p) if p.mode == "masked" => Some(studio::DB_MCP_APPROVAL_OP_MASKED_READ_LABEL),
            _ => Self::class_words(&item.operation.class),
        };
        message.map_or_else(
            || item.operation.class.clone().into(),
            |m| t(cx, m, &[]).into(),
        )
    }

    fn verdict(&self, item: &Item, cx: &App) -> Option<Verdict> {
        let p = parse::<Query>(item)?;
        let facts = kept_facts(
            p.kept.as_deref().unwrap_or_default(),
            p.filter.keeps.as_deref().unwrap_or_default(),
            "db-approval",
            cx,
        );
        Some(match item.operation.class.as_str() {
            "read" => Self::read_verdict(item, &p, facts, cx),
            "write" => verdict(
                t(cx, studio::PROJECT_CONNECTION_DIALOG_MCP_WRITE_LABEL, &[]),
                Tone::Warn,
                Some("write"),
                "edit",
                facts,
            ),
            "ddl" => verdict(
                t(cx, studio::DB_MCP_APPROVAL_VERDICT_SCHEMA_CHANGE_LABEL, &[]),
                Tone::Error,
                Some("schema"),
                "symbol-structure",
                facts,
            ),
            _ => verdict(
                t(cx, studio::DB_MCP_APPROVAL_TARGET_UNCLASSIFIED_LABEL, &[]),
                Tone::Warn,
                None,
                "question",
                facts,
            ),
        })
    }

    fn where_parts(&self, item: &Item, _cx: &App) -> Vec<WherePart> {
        parse::<Query>(item).map_or_else(Vec::new, |p| connection_where(item, p.host, p.path))
    }

    fn risks(&self, item: &Item, cx: &App) -> Vec<Risk> {
        let Some(p) = parse::<Query>(item) else {
            return Vec::new();
        };
        let mut out = p
            .plan
            .as_ref()
            .map_or_else(Vec::new, |plan| Self::plan_risks(plan, true, cx));
        let kept = p.kept.as_deref().unwrap_or_default();
        out.extend(kept_risk(kept, item, "db-approval-kept-expiring", cx));
        // The statement looks less powerful than the mode the agent declared.
        let rank = |class: &str| ["read", "write", "ddl"].iter().position(|c| *c == class);
        if let (Some(detected), Some(mode)) = (rank(&p.detected), rank(&p.mode))
            && detected < mode
        {
            let class = [("class", p.detected.clone().into())];
            let words = t(cx, studio::DB_MCP_APPROVAL_DETECTED_LABEL, &class);
            out.push(risk(words, Tone::Warn, "db-mcp-approval-declared-higher"));
        }
        out
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        match parse::<Query>(item) {
            Some(p) => query_body(item, p, "db-mcp-approval-body", window, cx),
            None => unreadable(item, view, cx),
        }
    }

    fn details(&self, item: &Item, _window: &mut Window, cx: &mut App) -> Option<AnyView> {
        let p = parse::<Query>(item)?;
        let read_only = item.target.read_only;
        Some(cx.new(|_| QueryDetails { p, read_only }).into())
    }

    fn sections(&self) -> bool {
        true
    }
}

/// A read over a connection limit: the query card, plus why it asks and what it passes.
struct DbExemption;

impl DbExemption {
    fn limit_risk(limit: &LimitHit, cx: &App) -> Risk {
        let translator = Translator::new(Clock::locale(cx).clone());
        let shown = |value: f64| {
            if limit.unit == "ms" {
                format::duration(&translator, value)
            } else {
                format::count(Clock::locale(cx), value as i64)
            }
        };
        let args = [
            ("measured", shown(limit.measured).into()),
            ("max", shown(limit.max).into()),
        ];
        let message = if limit.limit == "statement_timeout" {
            studio::DB_MCP_APPROVAL_RISK_TIMEOUT_STATUS
        } else {
            studio::DB_MCP_APPROVAL_EXEMPTION_LIMIT_HIT_STATUS
        };
        Risk {
            limit: Some(limit.limit.clone().into()),
            ..risk(t(cx, message, &args), Tone::Warn, "db-mcp-exemption-limit")
        }
    }

    /// Why it asks, each limit it passes, then what the plan and the kept values add.
    fn lifted(p: &Query, item: &Item, cx: &App) -> Vec<Risk> {
        let reason = [("reason", p.reason.clone().into())];
        let mut out = vec![risk(
            t(cx, studio::DB_MCP_APPROVAL_EXEMPTION_REASON_STATUS, &reason),
            Tone::Neutral,
            "db-mcp-exemption-reason",
        )];
        let limits = p.limits.as_deref().unwrap_or_default();
        out.extend(limits.iter().map(|limit| Self::limit_risk(limit, cx)));
        if let Some(plan) = &p.plan {
            let rows = !limits.iter().any(|l| l.limit == "expensive_query");
            out.extend(DbQuery::plan_risks(plan, rows, cx));
        }
        let kept = p.kept.as_deref().unwrap_or_default();
        out.extend(kept_risk(kept, item, "db-approval-kept-expiring", cx));
        out
    }
}

impl ApprovalKind for DbExemption {
    database_target!();

    fn footer_option(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        cx: &mut App,
    ) -> Option<AnyElement> {
        DbQuery.footer_option(item, view, cx)
    }

    fn operation(&self, _item: &Item, cx: &App) -> SharedString {
        t(cx, studio::DB_MCP_APPROVAL_OP_LIFT_LIMIT_LABEL, &[]).into()
    }

    fn verdict(&self, item: &Item, cx: &App) -> Option<Verdict> {
        let mut out = DbQuery.verdict(item, cx)?;
        // A read that cannot write says so as a fact, since the label is the lifted limit.
        if out.lock
            && let Some(tooltip) = out.tooltip.take()
        {
            let mut chip = fact(t(cx, common::STATE_READ_ONLY_STATUS, &[]), Tone::Ok, "lock");
            chip.tooltip = Some(tooltip);
            out.facts.insert(0, chip);
        }
        out.label = t(cx, studio::DB_MCP_APPROVAL_OP_LIFT_LIMIT_LABEL, &[]).into();
        out.tone = Tone::Warn;
        out.hue = Some("write");
        out.icon = "unlock";
        out.lock = false;
        out.tooltip = None;
        Some(out)
    }

    fn where_parts(&self, item: &Item, cx: &App) -> Vec<WherePart> {
        DbQuery.where_parts(item, cx)
    }

    fn risks(&self, item: &Item, cx: &App) -> Vec<Risk> {
        parse::<Query>(item).map_or_else(Vec::new, |p| Self::lifted(&p, item, cx))
    }

    fn labels(&self, _item: &Item, cx: &App) -> Option<(SharedString, SharedString)> {
        Some((
            t(cx, studio::DB_MCP_APPROVAL_EXEMPTION_APPROVE_LABEL, &[]).into(),
            t(cx, studio::DB_MCP_APPROVAL_EXEMPTION_DENY_LABEL, &[]).into(),
        ))
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        match parse::<Query>(item) {
            // Without its limits the card would ask to lift something it does not name.
            Some(p) if p.limits.is_some() => {
                query_body(item, p, "db-mcp-exemption-body", window, cx)
            }
            _ => unreadable(item, view, cx),
        }
    }

    fn details(&self, item: &Item, _window: &mut Window, cx: &mut App) -> Option<AnyView> {
        parse::<Query>(item).map(|p| cx.new(|_| ExemptionDetails { reason: p.reason }).into())
    }

    fn sections(&self) -> bool {
        true
    }
}

struct ExemptionDetails {
    reason: String,
}

impl Render for ExemptionDetails {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reason = div().child(text(self.reason.clone()));
        mark(
            "db-mcp-exemption-reason",
            detail_row(t(cx, common::FIELD_REASON_LABEL, &[]), reason),
        )
    }
}

/// Where a database call lands: an engine the icon does not name, the host, the database.
fn connection_where(item: &Item, host: String, path: String) -> Vec<WherePart> {
    let mut out = Vec::new();
    let kind = item.target.kind.as_str();
    if !kind.is_empty() && !ENGINES.contains(&kind) {
        out.push(WherePart {
            text: kind.to_owned().into(),
            label: Some("kind"),
            ..WherePart::default()
        });
    }
    if !host.is_empty() {
        out.push(where_data(host, "host"));
    }
    if !path.is_empty() {
        let mut part = where_data(path, "database");
        part.chip = true;
        out.push(part);
    }
    out
}

/// The client and server a call came through, for those it named.
pub(super) fn client_where(tool: String, server: String) -> impl Iterator<Item = WherePart> {
    [(tool, "tool"), (server, "server")]
        .into_iter()
        .filter(|(value, _)| !value.is_empty())
        .map(|(value, label)| where_data(value, label))
}

/// The answers of an approval that holds back a result.
pub(super) fn send_labels(cx: &App) -> (SharedString, SharedString) {
    (
        t(cx, studio::DB_MCP_PREVIEW_SEND_LABEL, &[]).into(),
        t(cx, studio::DB_MCP_PREVIEW_WITHHOLD_LABEL, &[]).into(),
    )
}

/// A press that opens or shuts the flag `open` points at.
pub(super) fn toggling<V: 'static>(
    open: fn(&mut V) -> &mut bool,
    cx: &mut Context<V>,
) -> impl Fn(&mut Window, &mut App) + 'static + use<V> {
    let view = cx.weak_entity();
    move |_, cx| {
        view.update(cx, |this, cx| {
            let flag = open(this);
            *flag = !*flag;
            cx.notify();
        })
        .ok();
    }
}

pub(super) fn where_data(text: String, label: &'static str) -> WherePart {
    WherePart {
        text: text.into(),
        label: Some(label),
        data: true,
        ..WherePart::default()
    }
}

/// A payload the kind cannot read: the card says so and offers Deny only.
pub(super) fn unreadable(item: &Item, view: &Entity<ApprovalsView>, cx: &mut App) -> AnyView {
    let id = item.id.clone();
    view.update(cx, |view, cx| {
        view.mark_broken(&id);
        cx.notify();
    });
    cx.new(|_| Nothing).into()
}

struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn pairs(testid: &'static str, rows: &[Pair], kept: &[String]) -> AnyElement {
    let lines = rows
        .iter()
        .map(|pair| data_pair(muted(pair.name.clone()), held_text(&pair.value, kept)));
    mark(testid, column(Space::S3).children(lines)).into_any_element()
}

fn query_body(
    item: &Item,
    p: Query,
    testid: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let kept = p.kept.unwrap_or_default();
    let source = Source {
        statement: p.statement,
        params: p.params.unwrap_or_default(),
        placeholders: p.placeholders.unwrap_or_default(),
        kept: kept.clone(),
    };
    let statement = Statement::new(&item.target.kind, source, window, cx);
    let statement = cx.new(|_| statement);
    let kept = kept_panel(&kept, "db-approval", cx);
    cx.new(|_| QueryBody {
        testid,
        statement,
        kept,
        filter: p.filter,
    })
    .into()
}

struct QueryBody {
    testid: &'static str,
    statement: Entity<Statement>,
    kept: Option<Entity<KeptPanel>>,
    filter: exec::Filter,
}

impl Render for QueryBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div().child(mark(self.testid, div().child(self.statement.clone())));
        column(Space::S2)
            .children(kept_box("db-approval-box-kept", &self.kept))
            .child(boxed("db-approval-box-statement", body))
            .children(exec::filter("db", &self.filter, cx))
    }
}

/// A statement with the variables its placeholders bind.
struct Source {
    statement: String,
    params: Vec<String>,
    placeholders: Vec<String>,
    kept: Vec<KeptUse>,
}

/// The one mark colour of every saved variable; the name inside the token says which.
fn kept_tint(range: std::ops::Range<usize>) -> Tint {
    Tint {
        range,
        colour: tint(colours::INFO, scale::KEPT_ALPHA),
        part: "editor-kept",
    }
}

/// Each `{{plain.name}}` and `{{secret.name}}` of `text` with its name.
fn kept_refs(text: &str) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    spans(text).into_iter().filter_map(|span| {
        let token = &text[span.range.clone()];
        let inner = token.trim_start_matches('{').trim_end_matches('}').trim();
        let name = inner
            .strip_prefix("plain.")
            .or_else(|| inner.strip_prefix("secret."))?;
        let name = name.split('|').next().map_or("", str::trim);
        Some((span.range, name))
    })
}

/// Where `text` refers to one of the kept `names`.
fn held_ranges(text: &str, names: &[String]) -> Vec<std::ops::Range<usize>> {
    kept_refs(text)
        .filter(|(_, name)| names.iter().any(|held| held == name))
        .map(|(range, _)| range)
        .collect()
}

/// `value`, its kept references marked.
fn held_text(value: &str, names: &[String]) -> kira_ui::mark::Text {
    let style = gpui::HighlightStyle {
        background_color: Some(tint(colours::INFO, scale::KEPT_ALPHA)),
        ..gpui::HighlightStyle::default()
    };
    let ranges = held_ranges(value, names);
    let shown = text(value.to_owned());
    if ranges.is_empty() {
        return shown;
    }
    shown
        .highlights(ranges.iter().map(|r| (r.clone(), style)))
        .mark_ranges("match", ranges)
}

/// Marks the kept references to `names`.
fn name_marks(names: &[String]) -> Tints {
    let names = names.to_vec();
    Rc::new(move |text| {
        held_ranges(text, &names)
            .into_iter()
            .map(kept_tint)
            .collect()
    })
}

/// A body indented as JSON with its references kept as sent, though a bare one is no JSON value:
/// each is indented as a number no body holds, then put back.
fn pretty_kept_json(body: &str) -> Option<String> {
    const SENTINEL_BASE: u64 = 7_000_000_000_000_000;
    let refs: Vec<_> = kept_refs(body).map(|(range, _)| range).collect();
    if refs.is_empty() || body.contains("7000000000000") {
        return beautify::indent_json(body);
    }
    let mut swapped = String::new();
    let mut at = 0;
    for (sentinel, range) in (SENTINEL_BASE..).zip(&refs) {
        swapped.push_str(&body[at..range.start]);
        swapped.push_str(&sentinel.to_string());
        at = range.end;
    }
    swapped.push_str(&body[at..]);
    let mut pretty = beautify::indent_json(&swapped)?;
    for (sentinel, range) in (SENTINEL_BASE..).zip(refs) {
        pretty = pretty.replace(&sentinel.to_string(), &body[range]);
    }
    Some(pretty)
}

/// Marks the placeholders of `statement` that bind kept variables; other text gets none.
fn statement_marks(kept: &[KeptUse], statement: String) -> Tints {
    let byte = |units: usize| {
        let mut seen = 0;
        statement
            .char_indices()
            .find(|(_, c)| {
                let here = seen >= units;
                seen += c.len_utf16();
                here
            })
            .map_or(statement.len(), |(at, _)| at)
    };
    let ranges: Vec<_> = kept
        .iter()
        .flat_map(|u| &u.sites)
        .filter(|s| s.field == "statement" && s.from < s.to)
        .map(|s| byte(s.from)..byte(s.to))
        .collect();
    Rc::new(move |text| {
        if text != statement {
            return Vec::new();
        }
        ranges.iter().cloned().map(kept_tint).collect()
    })
}

/// The statement as the agent sent it, or formatted, with the kept variables its placeholders bind.
struct Statement {
    as_sent: FittedCode,
    formatted: Option<FittedCode>,
    show_formatted: bool,
    params: Vec<(String, String, KeptUse)>,
}

impl Statement {
    fn new(kind: &str, source: Source, window: &mut Window, cx: &mut App) -> Self {
        let Source {
            statement,
            params,
            placeholders,
            kept,
        } = source;
        let dialect = SqlDialect::of_kind(kind);
        let language = EditorLanguage::of_connection(kind, dialect.is_some());
        // A failed format shows the statement as sent.
        let formatted = dialect
            .map(|dialect| format_sql(&statement, dialect))
            .filter(|done| done.ok && done.text != statement)
            .map(|done| done.text);
        let label: SharedString = t(cx, common::FIELD_COMMAND_LABEL, &[]).into();
        let mut code = |value: String| {
            FittedCode::new(
                "db-mcp-approval-statement",
                language,
                value,
                label.clone(),
                window,
                cx,
            )
        };
        let formatted = formatted.map(&mut code);
        let as_sent = code(statement.clone());
        as_sent.set_tints(statement_marks(&kept, statement), cx);
        let params = params
            .into_iter()
            .enumerate()
            .map(|(at, name)| {
                let held = kept.iter().find(|u| u.name == name).cloned();
                let placeholder = placeholders.get(at).cloned().unwrap_or_default();
                (placeholder, name, held.unwrap_or_default())
            })
            .collect();
        Self {
            as_sent,
            // A statement that binds kept variables opens as sent.
            show_formatted: formatted.is_some() && kept.is_empty(),
            formatted,
            params,
        }
    }
}

/// Content with its word tabs in their own right column, so code never runs under them.
fn with_tabs(content: impl IntoElement, tabs: Option<AnyElement>) -> gpui::Div {
    row(Space::S5)
        .items_start()
        .child(grow().child(content))
        .children(tabs)
}

/// The word tabs that switch between two views: each side puts its value through `set`.
fn view_switch<V: 'static>(
    sides: [(&'static str, Message, bool); 2],
    current: bool,
    set: fn(&mut V, bool),
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let mut row = row(Space::S5).flex_none().h(px(scale::TAB_LINE));
    for (testid, message, value) in sides {
        let me = cx.weak_entity();
        row = row.child(toggle_button(
            ToggleSpec {
                testid: testid.into(),
                label: t(cx, message, &[]).into(),
                glyph: None,
                pressed: current == value,
                variant: ToggleVariant::Text,
                size: ToggleSize::Sm,
                on_press: Some(Rc::new(move |_, cx| {
                    me.update(cx, |this, cx| {
                        set(this, value);
                        cx.notify();
                    })
                    .ok();
                })),
            },
            window,
            cx,
        ));
    }
    row.into_any_element()
}

impl Render for Statement {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut column = column(Space::S1);
        let mut tabbed = None;
        let code = match &self.formatted {
            Some(formatted) => {
                let tabs = view_switch(
                    [
                        (
                            "db-mcp-approval-view-formatted",
                            studio::DB_MCP_APPROVAL_FORMATTED_OPTION,
                            true,
                        ),
                        ("db-mcp-approval-view-as-sent", common::RAW_LABEL, false),
                    ],
                    self.show_formatted,
                    |this: &mut Self, v| this.show_formatted = v,
                    window,
                    cx,
                );
                tabbed = Some(tabs);
                if self.show_formatted {
                    formatted
                } else {
                    &self.as_sent
                }
            }
            None => &self.as_sent,
        };
        column = column.child(with_tabs(code.element(cx), tabbed));
        if !self.params.is_empty() {
            let rows = self
                .params
                .iter()
                .enumerate()
                .map(|(at, (placeholder, name, held))| {
                    let bound = format!("{{{{plain.{name}}}}}");
                    let mark_end = bound.len();
                    let value = format!("{bound} · {}", type_label(held, cx));
                    let marked = gpui::HighlightStyle {
                        background_color: Some(colours::SELECT.hsla()),
                        ..Default::default()
                    };
                    let placeholder = mark(
                        format!("db-approval-param-{at}-placeholder"),
                        muted(placeholder.clone()).min_w(scale::Width::W12.px()),
                    );
                    let value = mark(
                        format!("db-approval-param-{at}-value"),
                        div().min_w_0().child(
                            text(value)
                                .highlights([(0..mark_end, marked)])
                                .mark_highlights("text-mark"),
                        ),
                    );
                    data_pair(placeholder, value).gap_by(Space::S3)
                });
            column = column.child(mark(
                "db-approval-params",
                kira_ui::column(Space::S0).children(rows),
            ));
        }
        column
    }
}

struct QueryDetails {
    p: Query,
    read_only: bool,
}

impl Render for QueryDetails {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = |m: Message| t(cx, m, &[]);
        let mut column = column(Space::S1).child(mark(
            "db-approval-detail-mode",
            detail_row(
                words(studio::DB_MCP_APPROVAL_DETAIL_DECLARED_LABEL),
                text(self.p.mode.clone()),
            ),
        ));
        if !self.p.detected.is_empty() && self.p.detected != self.p.mode {
            column = column.child(detail_row(
                words(studio::DB_MCP_APPROVAL_DETAIL_LOOKS_LIKE_LABEL),
                text(self.p.detected.clone()),
            ));
        }
        let enforcement = match self.p.enforcement.as_str() {
            "session" => Some(Enforcement::Session),
            "app" => Some(Enforcement::App),
            "none" => Some(Enforcement::None),
            _ => None,
        }
        .map(Enforcement::message);
        if let Some(enforcement) = enforcement {
            column = column.child(mark(
                "db-approval-detail-enforcement",
                detail_row(
                    words(common::STATE_READ_ONLY_STATUS),
                    text(words(enforcement)),
                ),
            ));
        }
        if self.read_only {
            column = column.child(detail_row(
                words(common::FIELD_CONNECTION_LABEL),
                text(words(
                    studio::DB_MCP_APPROVAL_DETAIL_CONNECTION_READ_ONLY_BODY,
                )),
            ));
        }
        let bound = self.p.params.as_ref().map_or(0, Vec::len);
        if bound > 0 {
            let count = [("count", Arg::Count(bound as i64))];
            let status = t(
                cx,
                studio::DB_MCP_APPROVAL_DETAIL_PARAMS_BOUND_STATUS,
                &count,
            );
            column = column.child(detail_row(
                t(cx, common::FIELD_PARAMETERS_LABEL, &[]),
                text(status),
            ));
        }
        column
    }
}

struct ExecRun;

impl ApprovalKind for ExecRun {
    fn target_data(&self) -> bool {
        true
    }

    fn footer_option(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        cx: &mut App,
    ) -> Option<AnyElement> {
        review_option(item, view, true, cx)
    }

    fn operation(&self, _: &Item, cx: &App) -> SharedString {
        t(cx, common::FIELD_COMMAND_LABEL, &[]).into()
    }

    /// Read is green, write amber, destructive red; a command outside the supported subset is
    /// amber, as Kira cannot classify it.
    fn verdict(&self, item: &Item, cx: &App) -> Option<Verdict> {
        let p = parse::<Exec>(item)?;
        let mut facts = kept_facts(&p.kept(), &[], "exec-approval", cx);
        if p.outside {
            let words = t(cx, studio::DB_MCP_APPROVAL_EXEC_OUTSIDE_LABEL, &[]);
            let mut outside = fact(words, Tone::Warn, "warning");
            outside.testid = Some("exec-approval-outside".into());
            outside.tooltip = Some(t(cx, studio::DB_MCP_APPROVAL_EXEC_OUTSIDE_HINT, &[]).into());
            facts.push(outside);
            let effect = [("effect", p.declared.clone().into())];
            let words = t(cx, studio::DB_MCP_APPROVAL_EXEC_DECLARED_STATUS, &effect);
            let mut declared = fact(words, Tone::Neutral, "info");
            declared.testid = Some("exec-approval-declared".into());
            facts.push(declared);
        }
        for note in &p.facts {
            let mut chip = fact(note.text.clone(), Tone::Neutral, "info");
            chip.testid = Some("exec-approval-fact".into());
            facts.push(chip);
        }
        let (message, tone, hue, icon) = match p.effect.as_str() {
            "read" if !p.outside => (
                studio::PROJECT_CONNECTION_DIALOG_MCP_READ_LABEL,
                Tone::Ok,
                "read",
                "eye",
            ),
            "destructive" => (
                studio::DB_MCP_APPROVAL_EXEC_DESTRUCTIVE_LABEL,
                Tone::Error,
                "delete",
                "trash",
            ),
            _ => (
                studio::PROJECT_CONNECTION_DIALOG_MCP_WRITE_LABEL,
                Tone::Warn,
                "write",
                "edit",
            ),
        };
        Some(verdict(t(cx, message, &[]), tone, Some(hue), icon, facts))
    }

    /// The CLI and its endpoint, or curl's host; a part equal to the target name is dropped.
    fn where_parts(&self, item: &Item, _cx: &App) -> Vec<WherePart> {
        let Some(p) = parse::<Exec>(item) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(request) = p.request {
            out.push(where_data(request.host, "host"));
        } else {
            let binary = p.stage.map(|s| s.binary).unwrap_or_default();
            out.extend(client_where(binary, p.server));
        }
        out.retain(|part| part.text.as_ref() != item.target.name);
        out
    }

    fn risks(&self, item: &Item, cx: &App) -> Vec<Risk> {
        parse::<Exec>(item)
            .and_then(|p| kept_risk(&p.kept(), item, "exec-approval-kept-expiring", cx))
            .into_iter()
            .collect()
    }

    fn required_inputs(&self, item: &Item, _cx: &App) -> Vec<(SharedString, SharedString)> {
        let request = parse::<Exec>(item).and_then(|p| p.request);
        let inputs = request.map(|r| r.inputs).unwrap_or_default();
        inputs
            .into_iter()
            .filter(|i| i.state == "needed")
            .map(|i| (i.name.clone().into(), i.name.into()))
            .collect()
    }

    fn content(
        &self,
        item: &Item,
        view_state: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let Some(p) = parse::<Exec>(item) else {
            return unreadable(item, view_state, cx);
        };
        let effect = p.effect.clone();
        let Some(request) = p.request else {
            let stage = p.stage.unwrap_or_default();
            let view = stage.view.or(p.view).unwrap_or_default();
            let fallback = if p.outside { p.raw } else { stage.raw };
            let raw = Some(view.raw.clone()).filter(|raw| !raw.is_empty());
            let raw = raw.unwrap_or(fallback);
            let notes = p.notes.unwrap_or_default();
            let card = ExecCard::new(p.outside, effect, view, raw, notes);
            let body = CommandBody {
                outside: p.outside,
                card: cx.new(|_| card),
                filter: p.filter,
            };
            return cx.new(|_| body).into();
        };
        let stage = p.stage.unwrap_or_default();
        let view = stage.view.unwrap_or_default();
        let raw = if view.raw.is_empty() {
            stage.raw
        } else {
            view.raw.clone()
        };
        let card = ExecCard::new(false, effect, view, raw, Vec::new());
        let inputs = InputsPanel::new(&item.id, &request.inputs, view_state, window, cx);
        let held = request.kept.iter().flatten().filter(|u| !u.pending);
        let held: Vec<KeptUse> = held.cloned().collect();
        let kept = kept_panel(&held, "exec-approval", cx);
        let body = RequestBody {
            request: RequestView::new(request, window, cx),
            card: cx.new(|_| card),
            inputs,
            kept,
            filter: p.filter,
        };
        cx.new(|_| body).into()
    }

    fn sections(&self) -> bool {
        true
    }
}

struct CommandBody {
    outside: bool,
    card: Entity<ExecCard>,
    filter: exec::Filter,
}

impl Render for CommandBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        mark(
            "exec-approval-body",
            column(Space::S4)
                .child(boxed(
                    if self.outside {
                        "exec-approval-box-raw"
                    } else {
                        "exec-approval-box-command"
                    },
                    div().child(self.card.clone()),
                ))
                .children(exec::filter("exec", &self.filter, cx)),
        )
    }
}

struct RequestBody {
    request: RequestView,
    card: Entity<ExecCard>,
    inputs: Option<Entity<InputsPanel>>,
    kept: Option<Entity<KeptPanel>>,
    filter: exec::Filter,
}

impl Render for RequestBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inner = div()
            .child(self.request.element(cx))
            .child(self.card.clone());
        let kept = kept_box("exec-approval-box-kept", &self.kept);
        let inputs = self
            .inputs
            .clone()
            .map(|inputs| boxed("exec-approval-box-inputs", div().child(inputs)));
        mark(
            "exec-approval-body",
            column(Space::S4)
                .children(kept)
                .child(boxed("exec-approval-box-request", inner))
                .children(inputs)
                .children(exec::filter("exec", &self.filter, cx)),
        )
    }
}

/// A request as the agent sends it: line, body, headers and variables.
pub(super) struct RequestView {
    method: String,
    url: String,
    /// A JSON body as an editor, else its text.
    body: Option<Result<FittedCode, String>>,
    /// Sent instead of a body text.
    form: Option<Vec<Pair>>,
    headers: Vec<Pair>,
    variables: Vec<Pair>,
    /// The names of the saved variables the request reads.
    kept: Vec<String>,
}

impl RequestView {
    pub(super) fn new(request: Request, window: &mut Window, cx: &mut App) -> Self {
        let form = request.body.as_ref().and_then(|body| body.form.clone());
        let mut content_type = String::new();
        let names: Vec<String> = request
            .kept
            .iter()
            .flatten()
            .map(|u| u.name.clone())
            .collect();
        let body = request.body.map(|body| {
            content_type.clone_from(&body.content_type);
            if body.form.is_some() {
                return Err(String::new());
            }
            let json = (body.content_type.to_ascii_lowercase().contains("json") && !body.truncated)
                .then(|| pretty_kept_json(&body.text))
                .flatten();
            match json {
                Some(pretty) => {
                    let code = FittedCode::new(
                        "api-approval-body-text",
                        EditorLanguage::Json,
                        pretty,
                        t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[]),
                        window,
                        cx,
                    );
                    code.set_tints(name_marks(&names), cx);
                    Ok(code)
                }
                None => Err(body.text),
            }
        });
        let mut headers = request.headers;
        let named = headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type"));
        // The body's type is sent either way, so it shows as a header.
        if !named && !content_type.is_empty() {
            headers.push(Pair {
                name: "Content-Type".to_owned(),
                value: content_type,
            });
        }
        Self {
            method: request.method,
            url: request.url,
            body,
            form,
            headers,
            variables: request.variables,
            kept: names,
        }
    }

    pub(super) fn element(&self, cx: &App) -> gpui::Div {
        let kept = held_ranges(&self.url, &self.kept);
        let line = request_line(&self.method, &self.url, &kept);
        let mut inner = column(Space::S1).child(mark("api-approval-url", line));
        match &self.body {
            _ if self.form.is_some() => {
                let form = self.form.as_deref().unwrap_or_default();
                inner = inner.child(pairs("api-approval-form", form, &self.kept));
            }
            Some(Ok(code)) => inner = inner.child(code.element(cx)),
            Some(Err(raw)) => {
                let raw = data_of(held_text(raw, &self.kept));
                inner = inner.child(mark("api-approval-body-text", raw));
            }
            None => {}
        }
        let mut details = column(Space::S3).pad_y(Space::S2);
        if !self.headers.is_empty() {
            details = details.child(detail_row(
                t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[]),
                pairs("api-approval-headers", &self.headers, &self.kept),
            ));
        }
        if !self.variables.is_empty() {
            details = details.child(detail_row(
                t(cx, common::MODULE_VARIABLES_LABEL, &[]),
                pairs("api-approval-variables", &self.variables, &[]),
            ));
        }
        if !self.headers.is_empty() || !self.variables.is_empty() {
            inner = inner.child(details);
        }
        inner
    }
}

fn type_label(u: &KeptUse, cx: &App) -> String {
    let count = [("count", Arg::Count(u.items))];
    match u.r#type.as_str() {
        "array" => t(cx, studio::KEPT_TYPE_ARRAY_STATUS, &count),
        "object" => t(cx, studio::KEPT_TYPE_OBJECT_STATUS, &count),
        "string" => t(cx, common::FIELD_TEXT_LABEL, &[]),
        "number" => t(cx, common::FIELD_NUMBER_LABEL, &[]),
        "boolean" => t(cx, studio::KEPT_TYPE_BOOLEAN_STATUS, &[]),
        _ => t(cx, studio::COMMON_NULL_VALUE_LABEL, &[]),
    }
}

/// Where a request reads a variable, each place once.
fn used_in(u: &KeptUse, cx: &App) -> String {
    let mut places: Vec<String> = Vec::new();
    for site in &u.sites {
        let name = |message| t(cx, message, &[("name", "".into())]);
        let place = match site.field.as_str() {
            "url" => t(cx, studio::HTTP_URL_LABEL, &[]),
            "body" => t(cx, common::BODY_LABEL, &[]),
            "contentType" => t(cx, studio::KEPT_SITE_CONTENT_TYPE_LABEL, &[]),
            "header" => name(studio::KEPT_SITE_HEADER_LABEL),
            "query" => name(studio::KEPT_SITE_QUERY_LABEL),
            "form" => name(studio::KEPT_SITE_FORM_LABEL),
            "statement" => t(cx, studio::DB_MCP_APPROVAL_DETAIL_STATEMENT_LABEL, &[]),
            "param" => {
                let number = [("name", (site.index + 1).to_string().into())];
                t(cx, common::FIELD_PARAMETER_NAMED_LABEL, &number)
            }
            _ => continue,
        };
        let place = place.trim().to_owned();
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places.join(", ")
}

fn instant(text: &str, cx: &App) -> Option<i64> {
    // The clock's type parses the time; the crate that names it is not a dependency here.
    let now = Clock::now(cx);
    let mut at = now;
    text.parse().map(|parsed| at = parsed).ok()?;
    Some(at.as_millisecond())
}

/// The tooltip lines of a variable's name, empty ones skipped.
fn kept_details(u: &KeptUse, cx: &App) -> Vec<String> {
    let set_by = if u.source.kind == "user" {
        t(cx, studio::KEPT_SUPPLIED_STATUS, &[])
    } else {
        let request = [("request", u.source.request.clone().into())];
        t(cx, studio::KEPT_SET_BY_LABEL, &request)
    };
    let now = Clock::now(cx).as_millisecond();
    let translator = Translator::new(Clock::locale(cx).clone());
    let last_set = instant(&u.created_at, cx).map(|at| {
        let time = [("time", format::relative(&translator, at, now).into())];
        t(cx, studio::KEPT_LAST_SET_LABEL, &time)
    });
    let expires = instant(&u.expires_at, cx)
        .and_then(|at| format::clock_time(at, &Clock::zone(cx)))
        .map(|time| t(cx, studio::KEPT_EXPIRES_AT_STATUS, &[("time", time.into())]));
    let places = used_in(u, cx);
    let used = (!places.is_empty())
        .then(|| t(cx, studio::KEPT_USED_IN_LABEL, &[("sites", places.into())]));
    let origin = (!u.origin.is_empty()).then(|| {
        let origin = [("origin", u.origin.clone().into())];
        t(cx, studio::KEPT_ORIGIN_LABEL, &origin)
    });
    [
        Some(set_by),
        Some(u.source.client.clone()),
        origin,
        last_set,
        expires,
        used,
        Some(type_label(u, cx)),
    ]
    .into_iter()
    .flatten()
    .filter(|line| !line.is_empty())
    .collect()
}

/// A string's first line, another JSON value compacted; a cut preview is shown as sent.
fn preview_line(preview: &str, truncated: bool) -> String {
    let parsed = (!truncated)
        .then(|| serde_json::from_str::<serde_json::Value>(preview).ok())
        .flatten();
    let (whole, cut) = match &parsed {
        Some(serde_json::Value::String(value)) => (value.clone(), false),
        // Compacted from the source text: printing the value again would round a big integer.
        Some(_) => (
            beautify::json(preview, beautify::Mode::Compact).unwrap_or_else(|_| preview.to_owned()),
            false,
        ),
        None => (preview.to_owned(), truncated),
    };
    let mut lines = whole.split('\n');
    let first = lines.next().unwrap_or_default().to_owned();
    if cut || lines.next().is_some() {
        format!("{first}…")
    } else {
        first
    }
}

/// The text of a whole value as copied: a string raw, other JSON pretty-printed.
fn plain_text(json: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(serde_json::Value::String(value)) => value,
        Ok(_) => beautify::indent_json(json).unwrap_or_else(|| json.to_owned()),
        Err(_) => json.to_owned(),
    }
}

/// What a row's cross removes.
#[derive(Clone)]
enum Remove {
    Clear(String),
    Staged { request_id: String },
    None,
}

/// One temporary variable: name, kind, value, time left and its cross. A secret shows dots; Reveal
/// asks the OS gate, and its value lives only in this row until it hides.
pub(crate) struct KeptRow {
    u: KeptUse,
    testid: String,
    remove: Remove,
    removing: bool,
    revealed: Option<String>,
    refusal: Option<String>,
    revealing: bool,
    /// Drops the answer of a reveal asked before the last hide.
    asked: u64,
    grace: Debounce<KeptRow>,
    open: bool,
    full: Option<Result<String, CallError>>,
    full_code: Option<FittedCode>,
}

impl KeptRow {
    /// A row of the settings list, whose cross clears the variable.
    pub(crate) fn listed(e: KeptEntryView) -> Self {
        let remove = Remove::Clear(e.id.clone());
        let u = KeptUse {
            id: e.id,
            name: e.name,
            r#type: e.r#type,
            items: e.items,
            secret: e.secret,
            preview: e.preview,
            preview_truncated: e.preview_truncated,
            created_at: e.created_at,
            expires_at: e.expires_at,
            source: KeptSource {
                kind: e.source.kind,
                request: e.source.request,
                client: e.source.client,
            },
            origin: e.origin,
            ..KeptUse::default()
        };
        Self::new(u, "kept-entry".into(), remove)
    }

    fn new(u: KeptUse, testid: String, remove: Remove) -> Self {
        Self {
            u,
            testid,
            remove,
            removing: false,
            revealed: None,
            refusal: None,
            revealing: false,
            asked: 0,
            grace: Debounce::new(REVEAL_GRACE),
            open: false,
            full: None,
            full_code: None,
        }
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        self.asked += 1;
        self.revealed = None;
        self.revealing = false;
        self.grace.cancel();
        cx.notify();
    }

    fn reveal(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.asked += 1;
        self.refusal = None;
        self.revealing = true;
        let asked = self.asked;
        let call = match &self.remove {
            Remove::Staged { request_id } => client::call(
                KEPT_VARS_SERVICE_REVEAL_STAGED,
                (KeptRevealStagedArgs {
                    request_id: request_id.clone(),
                    name: self.u.name.clone(),
                    confirmed,
                },),
                cx,
            ),
            _ => client::call(
                KEPT_VARS_SERVICE_REVEAL,
                (KeptRevealArgs {
                    id: self.u.id.clone(),
                    confirmed,
                },),
                cx,
            ),
        };
        cx.spawn_in(window, async move |this, cx| {
            let answer = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                if this.asked != asked {
                    return;
                }
                this.revealing = false;
                match answer {
                    Err(error) => this.refusal = Some(error_text(&error)),
                    Ok(answer) => match answer.outcome.as_str() {
                        "revealed" => {
                            if let Some(value) = answer.value {
                                this.show(value, cx);
                            }
                        }
                        "cancelled" => {}
                        "confirmation-required" if !confirmed => this.confirm(window, cx),
                        _ => {
                            let failed = workbench::ENVIRONMENTS_REVEAL_FAILED_ERROR;
                            this.refusal = Some(answer.error.unwrap_or_else(|| t(cx, failed, &[])));
                        }
                    },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, value: String, cx: &mut Context<Self>) {
        self.revealed = Some(value);
        self.grace.call(cx, |this, cx| this.hide(cx));
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question::plain(
            t(cx, workbench::ENVIRONMENTS_REVEAL_REVEAL_CONFIRM_TITLE, &[]),
            t(cx, studio::KEPT_REVEAL_BODY, &[]),
            t(cx, common::ACTION_SHOW_LABEL, &[]),
        );
        ask_view(question, window, cx, |this, window, cx| {
            this.reveal(true, window, cx);
        });
    }

    /// The stored value of a row whose preview is cut.
    fn whole_value(
        &self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<String, CallError>, &mut Context<Self>) + 'static,
    ) {
        let args = KeptValueArgs {
            id: self.u.id.clone(),
        };
        let call = client::call(KEPT_VARS_SERVICE_VALUE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            let reply = reply.map(|value| value.json);
            this.update(cx, |this, cx| then(this, reply, cx)).ok();
        })
        .detach();
    }

    fn load_full(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        if self.open && self.full.is_none() {
            self.fetch_full(cx);
        }
        cx.notify();
    }

    fn fetch_full(&mut self, cx: &mut Context<Self>) {
        self.full = None;
        self.whole_value(cx, |this, reply, cx| {
            this.full = Some(reply.map(|json| beautify::indent_json(&json).unwrap_or(json)));
            cx.notify();
        });
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let done = t(cx, common::COPY_COPIED_VALUE_ANNOUNCE, &[]);
        let copy = move |value: String, cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(value));
            announce(done, cx);
        };
        if self.u.secret {
            if let Some(value) = self.revealed.clone() {
                copy(value, cx);
            }
        } else if !self.u.preview_truncated {
            copy(plain_text(&self.u.preview), cx);
        } else {
            self.whole_value(cx, move |this, reply, cx| match reply {
                Ok(json) => copy(plain_text(&json), cx),
                Err(error) => {
                    this.refusal = Some(error_text(&error));
                    cx.notify();
                }
            });
        }
    }

    /// The store push refreshes a held result; a card's own list changes with its item.
    fn remove(&mut self, cx: &mut Context<Self>) {
        self.removing = true;
        let call = match &self.remove {
            Remove::Clear(id) => {
                let ids = vec![id.clone()];
                let call = client::call(KEPT_VARS_SERVICE_CLEAR, (KeptClearArgs { ids },), cx);
                cx.spawn(async move |_, _| call.wait().await.map(|_| ()))
            }
            Remove::Staged { request_id } => {
                let args = KeptDropStagedArgs {
                    request_id: request_id.clone(),
                    name: self.u.name.clone(),
                };
                let call = client::call(KEPT_VARS_SERVICE_DROP_STAGED, (args,), cx);
                cx.spawn(async move |_, _| call.wait().await)
            }
            Remove::None => return,
        };
        cx.spawn(async move |this, cx| {
            let reply = call.await;
            this.update(cx, |this, cx| {
                this.removing = false;
                match reply {
                    Ok(()) => cx.emit(Removed),
                    Err(error) => this.refusal = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn button(
        &self,
        testid: String,
        icon: &'static str,
        label: Message,
        cx: &mut Context<Self>,
        press: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> kira_ui::controls::ActionButton {
        let me = cx.weak_entity();
        let label = t(cx, label, &[]);
        action_button(testid)
            .icon(icon)
            .name(label.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(tooltip_card(label))
            .on_press(move |window, cx| {
                me.update(cx, |this, cx| press(this, window, cx)).ok();
            })
    }

    fn value(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let mut row = row(Space::S1).min_w_0();
        let data = |testid: &'static str, value: String| {
            mark(testid, data_text(value).flex_1().min_w_0().truncate())
        };
        let copy = |this: &Self, cx: &mut Context<Self>| {
            this.button(
                "kept-value-copy".into(),
                "copy",
                common::ACTION_COPY_VALUE_LABEL,
                cx,
                |this, _, cx| this.copy(cx),
            )
        };
        if self.u.secret {
            row = row.child(match &self.revealed {
                Some(value) => data("kept-value-revealed", value.clone()),
                None => mark(
                    "kept-value-secret",
                    data_of(subtle("••••••••")).flex_1().truncate(),
                ),
            });
            if self.revealed.is_some() {
                row = row.child(copy(self, cx));
            }
            let shown = self.revealed.is_some();
            let (icon, label) = if shown {
                ("eye-closed", common::HIDE_VALUE_LABEL)
            } else {
                ("eye", common::SECRET_SHOW_LABEL)
            };
            let eye = self
                .button(
                    "kept-value-reveal".into(),
                    icon,
                    label,
                    cx,
                    |this, window, cx| {
                        if this.revealed.is_some() {
                            this.hide(cx);
                        } else {
                            this.reveal(false, window, cx);
                        }
                    },
                )
                .disabled(self.revealing)
                .pressed(shown);
            return row.child(eye);
        }
        let line = preview_line(&self.u.preview, self.u.preview_truncated);
        row = row.child(data("kept-value-preview", line));
        let staged = matches!(self.remove, Remove::Staged { .. });
        if !staged || !self.u.preview_truncated {
            row = row.child(copy(self, cx));
        }
        if self.u.preview_truncated && !staged {
            let all = self
                .button(
                    "kept-value-showall".into(),
                    "screen-full",
                    common::ACTION_SHOW_ALL_LABEL,
                    cx,
                    |this, _, cx| this.load_full(cx),
                )
                .pressed(self.open);
            row = row.child(all);
        }
        row
    }
}

/// A row's variable is gone.
pub(super) struct Removed;

impl gpui::EventEmitter<Removed> for KeptRow {}

impl Render for KeptRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let details = kept_details(&self.u, cx);
        let name = self.u.name.clone();
        let mut card = tooltip_card(name.clone()).testid("kept-details");
        card = card.body(move || {
            column(Space::S0)
                .children(details.iter().map(|line| text(line.clone())))
                .into_any_element()
        });
        let name = div()
            .id("kept-name")
            .flex_none()
            .rounded(Space::S1.px())
            .bg(tint(colours::INFO, scale::KEPT_ALPHA))
            .font_data()
            .delayed_tooltip(tooltip_of(card))
            .child(text(name));
        let (kind, variant, label) = if self.u.secret {
            ("kept-kind-secret", BadgeVariant::Warn, common::SECRET_LABEL)
        } else {
            (
                "kept-kind-plain",
                BadgeVariant::Info,
                studio::KEPT_KIND_PLAIN_LABEL,
            )
        };
        let mut line = row(Space::S3)
            .min_w_0()
            .child(mark("kept-name", name))
            .child(badge(kind).variant(variant).label(t(cx, label, &[])))
            .child(mark("kept-value", self.value(cx).flex_1()));
        if let Some(expires) = instant(&self.u.expires_at, cx) {
            let left = expires - Clock::now(cx).as_millisecond();
            let words = if left <= 0 {
                t(cx, common::EXPIRED_STATUS, &[])
            } else {
                let translator = Translator::new(Clock::locale(cx).clone());
                let time = format::compact_duration(&translator, left as f64, true);
                t(cx, common::LEFT_STATUS, &[("time", time.into())])
            };
            line = line.child(mark("kept-expiry", muted(words).flex_none()));
        }
        let remove = match self.remove {
            Remove::Clear(_) => Some(("clear", common::ACTION_DELETE_LABEL)),
            Remove::Staged { .. } => Some(("drop", common::ACTION_REMOVE_LABEL)),
            Remove::None => None,
        };
        if let Some((suffix, label)) = remove {
            let cross = self
                .button(
                    format!("{}-{suffix}", self.testid),
                    "close",
                    label,
                    cx,
                    |this, _, cx| this.remove(cx),
                )
                .disabled(self.removing);
            line = line.child(cross);
        }
        let mut row = column(Space::S0).min_w_0().child(line);
        if self.open {
            match &self.full {
                Some(Ok(json)) => {
                    let code = self.full_code.get_or_insert_with(|| {
                        FittedCode::new(
                            "kept-value-full",
                            EditorLanguage::Json,
                            json.clone(),
                            self.u.name.clone(),
                            window,
                            cx,
                        )
                    });
                    row = row.child(code.element(cx));
                }
                Some(Err(error)) => {
                    let view = cx.weak_entity();
                    let failed = query_failed(error, move |_, cx| {
                        view.update(cx, Self::fetch_full).ok();
                    });
                    let failed = query_state(QueryVariant::Inline, failed, cx);
                    row = row.child(failed.error_testid("kept-value-error").element());
                }
                None => {
                    let loading = query_state(QueryVariant::Inline, QueryState::Loading, cx);
                    row = row.child(loading.element());
                }
            }
        }
        if let Some(refusal) = &self.refusal {
            row = row.child(failure("kept-value-reveal-error", refusal.clone()));
        }
        mark(self.testid.clone(), row)
    }
}

/// The variables a review will set if sent.
pub(super) fn staged_list(testid: &'static str, rows: &[Entity<KeptRow>], cx: &App) -> gpui::Div {
    let list = column(Space::S1)
        .child(heading(t(cx, studio::KEPT_WILL_KEEP_LABEL, &[])))
        .children(rows.to_vec());
    div().child(mark(testid, list))
}

/// A review's Request section, closed until asked for: `content` is there while it is open.
pub(super) fn request_box(
    testid: &'static str,
    content: Option<AnyElement>,
    toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let open = content.is_some();
    let heading = section_heading(t(cx, common::FIELD_REQUEST_LABEL, &[]))
        .flush()
        .collapsible(format!("{testid}-toggle"), open, toggle);
    let mut column = column(Space::S2).child(heading);
    if let Some(content) = content {
        column = column.child(mark(format!("{testid}-content"), div().child(content)));
    }
    boxed(testid, column).into_any_element()
}

fn failure(testid: &'static str, message: String) -> impl IntoElement {
    field_error(testid, message)
}

fn heading(label: String) -> gpui::Div {
    field_legend(label).pt_0()
}

/// A card's variables in their box, above what reads them, so they are seen before the answer.
fn kept_box(testid: &'static str, kept: &Option<Entity<KeptPanel>>) -> Option<AnyElement> {
    kept.clone().map(|kept| boxed(testid, div().child(kept)))
}

struct KeptPanel {
    prefix: &'static str,
    rows: Vec<Entity<KeptRow>>,
}

fn kept_panel(kept: &[KeptUse], prefix: &'static str, cx: &mut App) -> Option<Entity<KeptPanel>> {
    if kept.is_empty() {
        return None;
    }
    let rows = kept
        .iter()
        .map(|u| {
            let remove = if u.id.is_empty() {
                Remove::None
            } else {
                Remove::Clear(u.id.clone())
            };
            let testid = format!("{prefix}-kept-{}", u.name);
            cx.new(|_| KeptRow::new(u.clone(), testid, remove))
        })
        .collect();
    Some(cx.new(|_| KeptPanel { prefix, rows }))
}

/// Opens the temporary variables settings of the window that shows the card.
pub(super) fn manage_kept(window: &mut Window, cx: &mut App) {
    let key = Windows::key_of(window.window_handle().window_id(), cx);
    if let Some(key) = key {
        settings_dialog(&key, cx).update(cx, |model, cx| model.open_at(KEPT_SECTION, cx));
    }
}

impl Render for KeptPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let manage = action_button(format!("{}-kept-manage", self.prefix))
            .label(t(cx, studio::KEPT_MANAGE_LABEL, &[]))
            .variant(ButtonVariant::Link)
            .size(ButtonSize::Inline)
            .small_text()
            .on_press(manage_kept);
        let head = div()
            .flex()
            .justify_between()
            .child(heading(t(cx, common::TEMPORARY_VARIABLES_LABEL, &[])))
            .child(manage);
        mark(
            format!("{}-kept-panel", self.prefix),
            column(Space::S1).child(head).children(self.rows.clone()),
        )
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Response {
    connection_id: Option<String>,
    statement: Option<String>,
    bytes: f64,
    already_ran: bool,
    mode: String,
    filtered: bool,
    raw_bytes: f64,
    params: Vec<String>,
    placeholders: Vec<String>,
    kept: Vec<KeptUse>,
    host: String,
    path: String,
    #[serde(flatten)]
    filter: exec::Filter,
}

fn response(item: &Item) -> Option<Response> {
    parse::<Response>(item).filter(|p| p.connection_id.is_some() && p.statement.is_some())
}

/// The verdict of a held result: what reading it back means.
pub(super) fn result_verdict(read: bool, ran: Message, cx: &App) -> Verdict {
    if read {
        let words = t(cx, studio::DB_MCP_APPROVAL_VERDICT_READ_RESULT_LABEL, &[]);
        return verdict(words, Tone::Ok, Some("read"), "eye", Vec::new());
    }
    let words = t(cx, studio::DB_MCP_APPROVAL_VERDICT_WRITE_RESULT_LABEL, &[]);
    let mut found = verdict(words, Tone::Warn, Some("write"), "edit", Vec::new());
    found.tooltip = Some(t(cx, ran, &[]).into());
    found
}

/// The rows of the values a held result would set; each can be dropped before it is sent.
pub(super) fn staged_rows(
    keep: &[DbMcpPendingKeep],
    request_id: &str,
    prefix: &str,
    cx: &mut App,
) -> Vec<Entity<KeptRow>> {
    keep.iter()
        .map(|k| {
            let testid = format!("{prefix}-keep-{}", k.name);
            let request_id = request_id.to_owned();
            cx.new(|_| KeptRow::new(staged_use(k), testid, Remove::Staged { request_id }))
        })
        .collect()
}

/// A held query result: what the agent gets if it is sent.
struct DbResponse;

impl ApprovalKind for DbResponse {
    database_target!();

    held_result!();

    fn verdict(&self, item: &Item, cx: &App) -> Option<Verdict> {
        let p = response(item)?;
        let read = !p.already_ran && matches!(p.mode.as_str(), "" | "read" | "masked");
        let ran = studio::DB_MCP_APPROVAL_VERDICT_DB_WRITE_RESULT_HINT;
        Some(result_verdict(read, ran, cx))
    }

    fn where_parts(&self, item: &Item, _cx: &App) -> Vec<WherePart> {
        response(item).map_or_else(Vec::new, |p| connection_where(item, p.host, p.path))
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let Some(p) = response(item) else {
            return unreadable(item, view, cx);
        };
        let request_id = item.id.trim_start_matches("db.response:").to_owned();
        let kind = item.target.kind.clone();
        cx.new(|cx| ResponseBody::new(request_id, &kind, p, window, cx))
            .into()
    }

    fn details(&self, item: &Item, window: &mut Window, cx: &mut App) -> Option<AnyView> {
        let p = response(item)?;
        let statement = p.statement?;
        let sql = SqlDialect::of_kind(&item.target.kind).is_some();
        let language = EditorLanguage::of_connection(&item.target.kind, sql);
        let _ = window;
        let colours = language.highlights(&statement, cx);
        let sizes = p.filtered.then_some((p.bytes, p.raw_bytes));
        Some(
            cx.new(|_| ResponseDetails {
                statement,
                colours,
                sizes,
            })
            .into(),
        )
    }

    fn sections(&self) -> bool {
        true
    }
}

struct ResponseDetails {
    statement: String,
    colours: Vec<(std::ops::Range<usize>, gpui::HighlightStyle)>,
    /// What is sent and what was read, when a script ran on the held result.
    sizes: Option<(f64, f64)>,
}

impl Render for ResponseDetails {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let code = data_of(
            text(self.statement.clone())
                .highlights(self.colours.clone())
                .mark_highlights("colorized-token"),
        );
        let mut column = column(Space::S0).child(mark(
            "db-mcp-preview-statement",
            detail_row(
                t(cx, studio::DB_MCP_APPROVAL_DETAIL_STATEMENT_LABEL, &[]),
                mark("db-mcp-preview-statement-code", code).data("colorized", "true"),
            ),
        ));
        if let Some((sent, read)) = self.sizes {
            for (testid, label, bytes) in [
                ("db-review-bytes", studio::HTTP_DIFF_AFTER_LABEL, sent),
                ("db-review-raw-bytes", studio::HTTP_DIFF_BEFORE_LABEL, read),
            ] {
                let value = div().child(text(format::bytes(bytes)));
                column = column.child(mark(testid, detail_row(t(cx, label, &[]), value)));
            }
        }
        column
    }
}

struct Held {
    reply: DbMcpPendingResponse,
    sent: Option<Entity<Preview>>,
    raw: Option<Entity<Preview>>,
    result: Option<FittedCode>,
    keep: Vec<Entity<KeptRow>>,
}

struct ResponseBody {
    request_id: String,
    connection_id: String,
    filtered: bool,
    filter: exec::Filter,
    statement: Entity<Statement>,
    kept: Option<Entity<KeptPanel>>,
    held: Option<Result<Held, CallError>>,
    show_raw: bool,
    request_open: bool,
    _subscriptions: Vec<gpui::Subscription>,
}

impl ResponseBody {
    fn new(
        request_id: String,
        kind: &str,
        p: Response,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let held: Vec<KeptUse> = p.kept.iter().filter(|u| !u.pending).cloned().collect();
        let kept = kept_panel(&held, "db-approval", cx);
        let source = Source {
            statement: p.statement.unwrap_or_default(),
            params: p.params,
            placeholders: p.placeholders,
            kept: p.kept,
        };
        let statement = Statement::new(kind, source, window, cx);
        let statement = cx.new(|_| statement);
        let mut this = Self {
            request_id,
            connection_id: p.connection_id.unwrap_or_default(),
            filtered: p.filtered,
            filter: p.filter,
            statement,
            kept,
            held: None,
            show_raw: false,
            request_open: false,
            _subscriptions: Vec::new(),
        };
        this.load(window, cx);
        this
    }

    /// The held result and the columns the connection masks, so the table says which are.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let args = DbMcpApprovalArgs {
            request_id: self.request_id.clone(),
        };
        let pending = client::call(DB_MCP_SERVICE_PENDING_RESPONSE, (args,), cx);
        let rules = MaskRulesListArgs {
            connection_id: self.connection_id.clone(),
        };
        let rules = client::call(MASK_RULES_SERVICE_LIST, (rules,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let reply = pending.wait().await;
            let rules = rules.wait().await;
            this.update_in(cx, |this, window, cx| {
                // Without the rules a masked column reads as a plain one, so nothing shows.
                match (reply, rules) {
                    (Ok(reply), Ok(rules)) => {
                        let masked = rules
                            .into_iter()
                            .map(|r| r.column_name.to_lowercase())
                            .collect();
                        this.hold(reply, &masked, window, cx);
                    }
                    (Err(error), _) | (_, Err(error)) => {
                        this.held = Some(Err(error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn hold(
        &mut self,
        reply: DbMcpPendingResponse,
        masked: &HashSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (mut sent, mut raw, mut result) = (None, None, None);
        if self.filtered {
            raw = Some(preview(&reply.raw, false, masked, window, cx));
        } else {
            sent = Some(preview(&reply.text, reply.is_error, masked, window, cx));
        }
        if self.filtered && !reply.is_error {
            let shown = beautify::indent_json(&reply.text).unwrap_or_else(|| reply.text.clone());
            let label = t(cx, studio::HTTP_DIFF_AFTER_LABEL, &[]);
            result = Some(FittedCode::new(
                "db-review-result",
                EditorLanguage::Json,
                shown,
                label,
                window,
                cx,
            ));
        }
        self._subscriptions.clear();
        let keep = staged_rows(&reply.keep, &self.request_id, "db-review", cx);
        for row in &keep {
            self._subscriptions.push(cx.subscribe_in(
                row,
                window,
                |this: &mut Self, _, _: &Removed, window, cx| this.load(window, cx),
            ));
        }
        self.held = Some(Ok(Held {
            reply,
            sent,
            raw,
            result,
            keep,
        }));
    }

    fn request(&self, cx: &mut Context<Self>) -> AnyElement {
        let toggle = toggling(|this: &mut Self| &mut this.request_open, cx);
        let content = self.request_open.then(|| {
            let body = mark("db-mcp-approval-body", div().child(self.statement.clone()));
            div().child(body).into_any_element()
        });
        request_box("db-review-box-request", content, toggle, cx)
    }

    fn result_tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        view_switch(
            [
                (
                    "db-review-view-result",
                    studio::HTTP_DIFF_AFTER_LABEL,
                    false,
                ),
                ("db-review-view-raw", studio::HTTP_DIFF_BEFORE_LABEL, true),
            ],
            self.show_raw,
            |this: &mut Self, v| this.show_raw = v,
            window,
            cx,
        )
    }
}

/// A kept value the result would set, as the row draws it: not stored yet, so it has no id.
fn staged_use(k: &DbMcpPendingKeep) -> KeptUse {
    KeptUse {
        name: k.name.clone(),
        r#type: k.r#type.clone(),
        items: k.items,
        secret: k.secret,
        preview: k.preview.clone(),
        preview_truncated: k.preview_truncated,
        ..KeptUse::default()
    }
}

impl Render for ResponseBody {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut column = column(Space::S4).children(kept_box("db-approval-box-kept", &self.kept));
        let tabs = (self.filtered && matches!(&self.held, Some(Ok(held)) if held.raw.is_some()))
            .then(|| self.result_tabs(window, cx));
        if !self.filtered {
            column = column.child(self.request(cx));
        }
        match &mut self.held {
            None => {
                let loading = query_state(QueryVariant::Inline, QueryState::Loading, cx);
                let loading = kira_ui::column(Space::S0).child(loading.element());
                column = column.child(boxed("db-review-box-state", loading));
            }
            Some(Err(error)) => {
                let view = cx.weak_entity();
                let failed = query_failed(error, move |window, cx| {
                    view.update(cx, |this, cx| {
                        this.held = None;
                        this.load(window, cx);
                        cx.notify();
                    })
                    .ok();
                });
                let failed = query_state(QueryVariant::Inline, failed, cx)
                    .error_testid("db-review-box-error");
                let failed = kira_ui::column(Space::S0).child(failed.element());
                column = column.child(boxed("db-review-box-state", failed));
            }
            Some(Ok(held)) if !self.filtered => {
                let sent = div().children(held.sent.clone());
                column = column.child(boxed("db-review-box-result", sent));
            }
            Some(Ok(held)) => {
                let mut view = kira_ui::column(Space::S1);
                if self.show_raw {
                    view = view.children(held.raw.clone());
                } else if held.reply.is_error {
                    let error = failure("db-review-result", held.reply.text.clone());
                    view = view.child(error);
                } else if let Some(code) = &held.result {
                    view = view.child(code.element(cx));
                }
                column = column
                    .child(boxed("db-review-box-result", with_tabs(view, tabs)))
                    .children(exec::filter("db-review", &self.filter, cx));
                if !held.keep.is_empty() {
                    let list = staged_list("db-review-keep", &held.keep, cx);
                    column = column.child(boxed("db-review-box-keep", div().child(list)));
                }
            }
        }
        if self.filtered {
            column = column.child(self.request(cx));
        }
        mark("db-mcp-preview-body", column)
    }
}

fn preview(
    source: &str,
    is_error: bool,
    masked: &HashSet<String>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Preview> {
    let view = Preview::new(source, is_error, masked, window, cx);
    cx.new(|_| view)
}

struct Column {
    label: String,
    data_type: String,
    masked: bool,
}

struct Grid {
    columns: Vec<Column>,
    rows: Vec<Vec<Option<String>>>,
}

fn cell_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// A run_query result as columns and rows with its footnote; none when it is not one.
fn read_result(
    source: &str,
    masked: &HashSet<String>,
    cx: &App,
) -> Option<(Option<Grid>, Vec<String>)> {
    let value: serde_json::Value = serde_json::from_str(source).ok()?;
    let object = value.as_object()?;
    let kind = object.get("kind")?.as_str()?;
    let list = |name: &str| object.get(name).and_then(|v| v.as_array());
    let plain = |message: Message| Column {
        label: t(cx, message, &[]),
        data_type: String::new(),
        masked: false,
    };
    let records = |name: &str, keys: &[&str]| -> Option<Vec<Vec<Option<String>>>> {
        list(name)?
            .iter()
            .map(|record| {
                let cells = keys.iter().map(|key| record.get(key).and_then(cell_text));
                record.is_object().then(|| cells.collect())
            })
            .collect()
    };
    let text_of = |name: &str| {
        object
            .get(name)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
    };
    let grid = match kind {
        "empty" => None,
        "tabular" => {
            let columns = list("columns")?
                .iter()
                .map(|column| {
                    let name = column.get("name")?.as_str()?.to_owned();
                    Some(Column {
                        masked: masked.contains(&name.to_lowercase()),
                        data_type: column
                            .get("dataType")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_owned(),
                        label: name,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let rows = list("rows")?
                .iter()
                .map(|row| {
                    let row = row.as_array()?;
                    // A row of another width would put a value under the wrong column.
                    (row.len() == columns.len()).then(|| row.iter().map(cell_text).collect())
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Grid { columns, rows })
        }
        "document" => Some(Grid {
            columns: vec![plain(common::FIELD_ID_LABEL), plain(common::BODY_LABEL)],
            rows: records("documents", &["id", "body"])?,
        }),
        "keyvalue" => Some(Grid {
            columns: vec![
                plain(studio::KEY_VALUE_COLUMN_FIELD_LABEL),
                plain(common::FIELD_VALUE_LABEL),
            ],
            rows: records("entries", &["field", "value"])?,
        }),
        "stream" => Some(Grid {
            columns: vec![
                plain(common::FIELD_KEY_LABEL),
                plain(studio::STREAM_COLUMN_TIMESTAMP_LABEL),
                plain(studio::HTTP_PANE_HEADERS_LABEL),
                plain(studio::STREAM_COLUMN_ATTRIBUTES_LABEL),
                plain(common::BODY_LABEL),
            ],
            rows: records(
                "messages",
                &["key", "timestamp", "headers", "attrs", "body"],
            )?,
        }),
        _ => return None,
    };
    let mut notes = Vec::new();
    let flag = |name: &str| object.get(name).and_then(serde_json::Value::as_bool);
    if kind == "empty" {
        notes.push(t(cx, studio::COMMON_NO_ROWS_EMPTY, &[]));
    } else {
        if flag("truncated") == Some(true) {
            notes.push(t(cx, studio::DB_MCP_PREVIEW_TRUNCATED_STATUS, &[]));
        }
        let cells = object.get("truncatedCells").and_then(|v| v.as_i64());
        if let Some(count) = cells.filter(|count| *count > 0 && kind == "tabular") {
            let args = [("count", Arg::Count(count))];
            notes.push(t(cx, studio::DB_MCP_PREVIEW_TRUNCATED_CELLS_STATUS, &args));
        }
        if kind == "keyvalue" {
            let args = [("type", text_of("redisType").to_owned().into())];
            notes.push(t(cx, studio::DB_MCP_PREVIEW_REDIS_TYPE_STATUS, &args));
            if let Some(ms) = object.get("ttlMs").and_then(|v| v.as_i64()) {
                let args = [("ms", ms.to_string().into())];
                notes.push(t(cx, studio::DB_MCP_PREVIEW_TTL_STATUS, &args));
            }
        }
    }
    notes.push(text_of("note").to_owned());
    notes.retain(|note| !note.is_empty());
    Some((grid, notes))
}

#[derive(Clone, Copy)]
struct RowDrag {
    row: usize,
}

#[derive(Clone, Copy)]
struct ColumnDrag {
    column: usize,
}

struct RowState {
    focus: FocusHandle,
    toggle: FocusHandle,
    handle: FocusHandle,
    expand: FocusHandle,
    /// The column the expand button stands in while the keyboard holds the row.
    cursor: usize,
    open: bool,
    height: Option<f32>,
}

/// The size a resize grip's key gives: its two arrows step, Home and End take the bounds.
fn size_after_key(
    key: &str,
    (back, on): (&str, &str),
    (size, step): (f32, f32),
    (min, max): (f32, f32),
) -> Option<f32> {
    let next = match key {
        "home" => min,
        "end" => max,
        _ if key == back => size - step,
        _ if key == on => size + step,
        _ => return None,
    };
    Some(next.clamp(min, max))
}

/// Where each cell was last drawn, by row and column.
type CellBounds = Rc<RefCell<BTreeMap<(usize, usize), Bounds<Pixels>>>>;

/// The exact text a call would return: as a table where it parses, and as sent.
struct Preview {
    error: Option<String>,
    raw: Option<FittedCode>,
    grid: Option<Grid>,
    footnote: Vec<String>,
    unreadable: bool,
    show_raw: bool,
    rows: Vec<RowState>,
    widths: Vec<f32>,
    measured: Vec<f32>,
    /// The keyboard's hold on each column's resize grip.
    grips: Vec<FocusHandle>,
    hover: Option<(usize, usize)>,
    /// The row under the pointer.
    over: Option<usize>,
    /// The cell whose full value is open.
    shown: Option<(usize, usize)>,
    /// For the popover to anchor on.
    bounds: CellBounds,
    drag_from: Option<(gpui::Point<Pixels>, f32)>,
    scroll: ScrollHandle,
}

impl Preview {
    fn new(
        source: &str,
        is_error: bool,
        masked: &HashSet<String>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let parsed = (!is_error)
            .then(|| read_result(source, masked, cx))
            .flatten();
        let unreadable = !is_error && parsed.is_none();
        let (grid, footnote) = parsed.unwrap_or_default();
        let raw = (!is_error).then(|| {
            let label = t(cx, common::RAW_LABEL, &[]);
            FittedCode::new(
                "db-mcp-preview-raw",
                EditorLanguage::Json,
                source.to_owned(),
                label,
                window,
                cx,
            )
        });
        let rows = grid.as_ref().map_or_else(Vec::new, |grid| {
            grid.rows
                .iter()
                .map(|cells| RowState {
                    focus: cx.focus_handle().tab_stop(true),
                    toggle: cx.focus_handle().tab_stop(true),
                    handle: cx.focus_handle().tab_stop(true),
                    expand: cx.focus_handle().tab_stop(true),
                    cursor: cells.iter().position(Option::is_some).unwrap_or_default(),
                    open: false,
                    height: None,
                })
                .collect()
        });
        // Content widths from the header and the first rows.
        let widths: Vec<f32> = grid.as_ref().map_or_else(Vec::new, |grid| {
            (0..grid.columns.len())
                .map(|at| {
                    let cells = grid.rows.iter().take(200);
                    let longest = cells
                        .filter_map(|row| row[at].as_ref())
                        .map(|cell| cell.chars().take(60).count())
                        .max()
                        .unwrap_or_default()
                        .max(grid.columns[at].label.chars().count() + 3);
                    (longest as f32 * scale::RESULT_ADVANCE
                        + 2.0 * scale::ARGV_CELL_PAD
                        + scale::RESULT_PAD)
                        .clamp(scale::RESULT_COLUMN_W.0, scale::RESULT_COLUMN_W.1)
                })
                .collect()
        });
        Self {
            error: is_error.then(|| source.to_owned()),
            raw,
            grid,
            footnote,
            unreadable,
            scroll: ScrollHandle::new(),
            show_raw: false,
            rows,
            measured: widths.clone(),
            grips: (0..widths.len())
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            widths,
            hover: None,
            over: None,
            shown: None,
            bounds: Rc::default(),
            drag_from: None,
        }
    }

    fn toggle_row(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get_mut(at) {
            let open = row.open || row.height.is_some();
            row.open = !open;
            row.height = None;
            cx.notify();
        }
    }

    /// The next cell with a value beside the expand button's.
    fn rove(&mut self, row: usize, from: usize, forward: bool, cx: &mut Context<Self>) {
        let Some(cells) = self.grid.as_ref().and_then(|grid| grid.rows.get(row)) else {
            return;
        };
        let filled = |at: &usize| cells[*at].is_some();
        let next = if forward {
            (from + 1..cells.len()).find(filled)
        } else {
            (0..from).rev().find(filled)
        };
        if let Some(next) = next {
            self.hover = None;
            self.rows[row].cursor = next;
            cx.notify();
        }
    }

    fn close_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((row, _)) = self.shown.take() {
            window.focus(&self.rows[row].expand, cx);
            cx.notify();
        }
    }

    fn view_tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        view_switch(
            [
                (
                    "db-mcp-preview-view-table",
                    studio::DEFINITION_TABLE_LABEL,
                    false,
                ),
                ("db-mcp-preview-view-as-sent", common::RAW_LABEL, true),
            ],
            self.show_raw,
            |this: &mut Self, v| this.show_raw = v,
            window,
            cx,
        )
    }

    fn header(&self, grid: &Grid, cx: &mut Context<Self>) -> AnyElement {
        let type_label = t(cx, common::FIELD_TYPE_LABEL, &[]);
        let mask_hint = t(cx, studio::DB_MCP_PREVIEW_MASKED_HINT, &[]);
        let cells = grid.columns.iter().enumerate().map(|(at, column)| {
            let label = column.label.clone();
            let mut tip = Vec::new();
            if !column.data_type.is_empty() {
                tip.push(format!("{type_label}: {}", column.data_type));
            }
            if column.masked {
                tip.push(mask_hint.clone());
            }
            let mut name = row(Space::S1)
                .id(("db-mcp-preview-head", at))
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .child(mark("db-mcp-preview-column", text(label.clone()))),
                )
                .children(column.masked.then(|| icon("lock")));
            if !tip.is_empty() {
                let title = label.clone();
                let mut card = tooltip_card(title);
                card = card.details(tip.join(" · "));
                name = name.delayed_tooltip(tooltip_of(card));
            }
            let aria = [("column", label.into())];
            let aria = t(cx, studio::STREAM_RESIZE_COLUMN_ARIA, &aria);
            let view = cx.weak_entity();
            let grip = resize_grip(
                ("db-mcp-preview-column-grip", at),
                aria.clone(),
                &self.grips[at],
                ColumnDrag { column: at },
                move |key, _, cx| {
                    view.update(cx, |this, cx| {
                        let (min, max) = (scale::RESULT_COLUMN_W.0, scale::RESULT_COLUMN_DRAGGED_W);
                        let width = match key {
                            GripKey::Left => this.widths[at] - scale::RESULT_KEY_STEP,
                            GripKey::Right => this.widths[at] + scale::RESULT_KEY_STEP,
                            GripKey::Home => min,
                            GripKey::End => max,
                        };
                        this.widths[at] = width.clamp(min, max);
                        cx.notify();
                    })
                    .ok();
                },
            )
            .w(px(scale::COLUMN_GRIP))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, _| {
                    this.drag_from = Some((event.position, this.widths[at]));
                }),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.widths[at] = this.measured[at];
                    cx.notify();
                }
            }));
            div()
                .relative()
                .flex_none()
                .w(px(self.widths[at]))
                .px(px(scale::ARGV_CELL_PAD))
                .text_color(colours::FG_MUTED.hsla())
                .child(name)
                .child(
                    mark("db-mcp-preview-column-resize", grip)
                        .focus(&self.grips[at])
                        .role(gpui::Role::Splitter, aria)
                        .data("valuenow", self.widths[at].round().to_string())
                        .data("valuemin", scale::RESULT_COLUMN_W.0.round().to_string())
                        .data(
                            "valuemax",
                            scale::RESULT_COLUMN_DRAGGED_W.round().to_string(),
                        ),
                )
        });
        div()
            .flex()
            .items_center()
            .h(px(scale::ARGV_ROW))
            .child(div().flex_none().w(px(scale::ARGV_CHEVRON)))
            .children(cells)
            .into_any_element()
    }

    fn cell(
        &self,
        row: usize,
        at: usize,
        cell: Option<&String>,
        expand: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.rows[row];
        let width = self.widths[at];
        let store = self.bounds.clone();
        let mut out = div()
            .id(("db-mcp-preview-cell-box", at))
            .relative()
            .flex_none()
            .w(px(width))
            .px(px(scale::ARGV_CELL_PAD))
            .overflow_hidden()
            .font_data()
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                // The open value stays on its cell.
                if *over && this.shown.is_none() {
                    this.hover = Some((row, at));
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, _, _| {
                        store.borrow_mut().insert((row, at), bounds);
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            );
        out = match cell {
            None => out.child(
                div()
                    .italic()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, studio::COMMON_NULL_VALUE_LABEL, &[]))),
            ),
            Some(value) if state.open || state.height.is_some() => out.child(
                div()
                    .pr(px(scale::ARGV_CHEVRON))
                    .when_some(state.height, |el, h| {
                        el.max_h(px(h) - Space::S2.px()).overflow_hidden()
                    })
                    .child(text(value.clone())),
            ),
            Some(value) => {
                let line = value.replace('\n', " ");
                let natural = text_width(&line, window) + scale::ARGV_CHEVRON;
                let shown = f64::from(width - 2.0 * scale::ARGV_CELL_PAD);
                let line = clipped(line).pr(px(scale::ARGV_CHEVRON));
                out.child(mark("truncated-text", line).font_data().scroll_at(
                    0.0,
                    0.0,
                    f64::from(natural).max(shown),
                    f64::from(scale::ARGV_ROW),
                ))
            }
        };
        if expand && cell.is_some() {
            let me = cx.weak_entity();
            let button = action_button("db-mcp-preview-expand")
                .icon("screen-full")
                .name(t(cx, studio::DB_MCP_PREVIEW_CELL_SHOW_TOOLTIP, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::IconSm)
                .focus_handle(&state.expand)
                .on_press(move |_, cx| {
                    cx.stop_propagation();
                    me.update(cx, |this, cx| {
                        this.shown = Some((row, at));
                        this.rows[row].cursor = at;
                        cx.notify();
                    })
                    .ok();
                });
            let holder = div()
                .id("db-mcp-preview-expand-holder")
                .absolute()
                .top_0()
                .right_0()
                .bg(colours::BG_ELEVATED.hsla())
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    match event.keystroke.key.as_str() {
                        "left" => this.rove(row, at, false, cx),
                        "right" => this.rove(row, at, true, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(row_action(button));
            out = out.child(holder);
        }
        let marked = mark("db-mcp-preview-value", out).data("col", at.to_string());
        if cell.is_none() {
            marked.flag("null", true).into_any_element()
        } else {
            marked.into_any_element()
        }
    }

    fn row(
        &self,
        at: usize,
        cells: &[Option<String>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.rows[at];
        let open = state.open || state.height.is_some();
        // A drag of the grip leaves focus on it; only the keyboard there holds the row.
        let dragged = state.handle.is_focused(window) && !window.last_input_was_keyboard();
        let held = (state.focus.contains_focused(window, cx) && !dragged)
            || self.shown.is_some_and(|c| c.0 == at);
        let hovered = self.hover.filter(|(row, _)| *row == at);
        let target = (held || hovered.is_some()).then(|| {
            hovered
                .map(|(_, col)| col)
                .filter(|col| cells[*col].is_some())
                .unwrap_or(state.cursor)
        });
        let me = cx.weak_entity();
        let label = if open {
            studio::DB_MCP_PREVIEW_ROW_COLLAPSE_TOOLTIP
        } else {
            studio::DB_MCP_PREVIEW_ROW_EXPAND_HINT
        };
        let toggle = action_button("db-mcp-preview-row-toggle")
            .icon(if open {
                "chevron-down"
            } else {
                "chevron-right"
            })
            .name(t(cx, label, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::IconSm)
            .focus_handle(&state.toggle)
            .on_press(move |_, cx| {
                cx.stop_propagation();
                me.update(cx, |this, cx| this.toggle_row(at, cx)).ok();
            });
        // Faded by state, not by a group hover: a mark records only its own alpha.
        let shown = open || state.toggle.is_focused(window) || self.over == Some(at);
        let toggle = faded(div().child(toggle), f32::from(shown));
        let grip = div()
            .id("db-mcp-preview-row-grip")
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(scale::ROW_GRIP))
            .cursor_row_resize()
            .track_focus(&state.handle)
            .focus_visible(|style| style.bg(colours::FOCUS.hsla()))
            .on_drag(RowDrag { row: at }, |_, _, _, cx| cx.new(|_| Nothing))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, _| {
                    let height = this.row_height(at);
                    this.drag_from = Some((event.position, height));
                }),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                if event.click_count() == 2 {
                    this.rows[at].height = None;
                    this.rows[at].open = false;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                // Not the row's press.
                if matches!(key, "enter" | "space") {
                    return cx.stop_propagation();
                }
                let Some(height) = size_after_key(
                    key,
                    ("up", "down"),
                    (this.row_height(at), scale::RESULT_KEY_STEP),
                    (scale::ARGV_ROW, scale::RESULT_ROW_MAX_H),
                ) else {
                    return;
                };
                cx.stop_propagation();
                this.rows[at].height = Some(height);
                cx.notify();
            }));
        let aria = t(cx, studio::DB_MCP_PREVIEW_ROW_RESIZE_ARIA, &[]);
        let first = div()
            .relative()
            .flex_none()
            .w(px(scale::ARGV_CHEVRON))
            .child(toggle)
            .child(
                mark("db-mcp-preview-row-resize", grip)
                    .focus(&state.handle)
                    .role(gpui::Role::Splitter, aria),
            );
        let expand_cells: Vec<AnyElement> = cells
            .iter()
            .enumerate()
            .map(|(col, cell)| self.cell(at, col, cell.as_ref(), target == Some(col), window, cx))
            .collect();
        let pressed = cx.weak_entity();
        let press: Press = Rc::new(move |_, cx| {
            pressed.update(cx, |this, cx| this.toggle_row(at, cx)).ok();
        });
        let row = pressable(("db-mcp-preview-row", at), &state.focus, false, Some(press))
            .flex()
            .min_h(px(scale::ARGV_ROW))
            .focus_ring()
            .aria_expanded(open)
            .when_some(state.height, |el, h| el.h(px(h)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !*over && this.hover.is_some_and(|(row, _)| row == at) && this.shown.is_none() {
                    this.hover = None;
                }
                if *over {
                    this.over = Some(at);
                } else if this.over == Some(at) {
                    this.over = None;
                }
                cx.notify();
            }))
            .child(first)
            .children(expand_cells);
        mark("db-mcp-preview-row", row)
            .focus(&state.focus)
            .into_any_element()
    }

    fn row_height(&self, at: usize) -> f32 {
        let drawn = self
            .bounds
            .borrow()
            .get(&(at, 0))
            .map_or(scale::ARGV_ROW, |b| f32::from(b.size.height));
        self.rows[at].height.unwrap_or(drawn.max(scale::ARGV_ROW))
    }

    fn table(&self, grid: &Grid, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = scale::ARGV_CHEVRON + self.widths.iter().sum::<f32>();
        let rows: Vec<AnyElement> = grid
            .rows
            .iter()
            .enumerate()
            .map(|(at, cells)| self.row(at, cells, window, cx))
            .collect();
        let body = column(Space::S0)
            .min_w(px(width))
            .child(self.header(grid, cx))
            .children(rows);
        let scroll = div()
            .id("db-mcp-preview-scroll")
            .max_h(px(scale::BODY_MAX_H))
            .overflow_scroll()
            .on_drag_move::<RowDrag>(cx.listener(|this, event: &DragMoveEvent<RowDrag>, _, cx| {
                let at = event.drag(cx).row;
                if let Some((from, height)) = this.drag_from {
                    let height = height + f32::from(event.event.position.y - from.y);
                    this.rows[at].height =
                        Some(height.clamp(scale::ARGV_ROW, scale::RESULT_ROW_MAX_H));
                    cx.notify();
                }
            }))
            .on_drag_move::<ColumnDrag>(cx.listener(
                |this, event: &DragMoveEvent<ColumnDrag>, _, cx| {
                    let at = event.drag(cx).column;
                    if let Some((from, width)) = this.drag_from {
                        let width = width + f32::from(event.event.position.x - from.x);
                        this.widths[at] =
                            width.clamp(scale::RESULT_COLUMN_W.0, scale::RESULT_COLUMN_DRAGGED_W);
                        cx.notify();
                    }
                },
            ))
            .track_scroll(&self.scroll)
            .child(body)
            .thumbs_of(&self.scroll);
        mark("db-mcp-preview-table", scroll)
            .scroll(&self.scroll)
            .into_any_element()
    }

    /// The whole value of one cell, with its length and Copy.
    fn popover(&self, grid: &Grid, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (row, col) = self.shown?;
        let value = grid.rows.get(row)?.get(col)?.clone()?;
        let at = self
            .bounds
            .borrow()
            .get(&(row, col))
            .map(Bounds::bottom_left)?;
        let target = [
            ("target", grid.columns[col].label.clone().into()),
            ("row", Arg::Count(row as i64 + 1)),
        ];
        let label = t(cx, studio::CELL_EDITOR_TARGET_LABEL, &target);
        let count = [("count", Arg::Count(value.chars().count() as i64))];
        let count = t(cx, studio::DB_MCP_PREVIEW_CELL_CHARS_STATUS, &count);
        let copied = value.clone();
        let done = t(cx, common::COPY_COPIED_VALUE_ANNOUNCE, &[]);
        let copy = action_button("db-mcp-preview-cell-copy")
            .icon("copy")
            .name(t(cx, common::ACTION_COPY_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::IconSm)
            .on_press(move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                announce(done.clone(), cx);
            });
        let head = kira_ui::row(Space::S2)
            .justify_between()
            .text_color(colours::FG_MUTED.hsla())
            .child(text(label))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S1)
                    .child(text(count))
                    .child(copy),
            );
        let full = data_of(text(value))
            .id("db-mcp-preview-cell-value")
            .max_h(px(scale::LIST_MAX_H))
            .overflow_y_scroll()
            .thumbs();
        let me = cx.weak_entity();
        Some(
            point_popover("db-mcp-preview-cell", at)
                .on_close(move |window, cx| {
                    me.update(cx, |this, cx| this.close_cell(window, cx)).ok();
                })
                .child(head)
                .child(mark("popover-text", full))
                .into_any_element(),
        )
    }
}

fn text_width(line: &str, window: &mut Window) -> f32 {
    // Enough to say a cell is cut; the whole of a long value is not shaped each draw.
    let line: String = line.chars().take(400).collect();
    let size = window.text_style().font_size.to_pixels(window.rem_size());
    let run = TextRun {
        len: line.len(),
        font: font("JetBrains Mono") as Font,
        color: colours::FG.hsla(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(line.into(), size, &[run], None);
    f32::from(shaped.width)
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut column = div().flex().flex_col().gap(px(scale::CELL_GAP));
        if let Some(error) = &self.error {
            column = column.child(failure("db-mcp-preview-error", error.clone()));
            return mark("db-mcp-preview", column);
        }
        let tabs = self.grid.is_some().then(|| self.view_tabs(window, cx));
        if self.unreadable {
            let hint = t(cx, studio::DB_MCP_PREVIEW_UNREADABLE_HINT, &[]);
            column = column.child(muted(hint));
        }
        let muted = |testid: &'static str, words: String| mark(testid, muted(words));
        let tab_line = if self.grid.is_some() && !self.show_raw {
            scale::ARGV_ROW
        } else {
            scale::TAB_LINE
        };
        let body = match self.grid.take() {
            Some(grid) if !self.show_raw => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(scale::CELL_GAP))
                    .child(self.table(&grid, window, cx))
                    .children(self.popover(&grid, cx));
                self.grid = Some(grid);
                body
            }
            grid => {
                let body = div().children(self.raw.as_ref().map(|code| code.element(cx)));
                self.grid = grid;
                body
            }
        };
        // The tabs centre on the grid's header, or on the first code line.
        let tabs = tabs.map(|tabs| {
            let line = div().flex().items_center().h(px(tab_line)).child(tabs);
            line.into_any_element()
        });
        column = column.child(with_tabs(body, tabs));
        if !self.footnote.is_empty() {
            column = column.child(muted("db-mcp-preview-summary", self.footnote.join(" · ")));
        }
        let masked: Vec<&str> = self.grid.as_ref().map_or_else(Vec::new, |grid| {
            let masked = grid.columns.iter().filter(|c| c.masked);
            masked.map(|c| c.label.as_str()).collect()
        });
        if !masked.is_empty() {
            let names = [("names", masked.join(", ").into())];
            let words = t(cx, studio::DB_MCP_PREVIEW_MASKED_COLUMNS_STATUS, &names);
            column = column.child(muted("db-mcp-preview-mask", words));
        }
        mark("db-mcp-preview", column)
    }
}
