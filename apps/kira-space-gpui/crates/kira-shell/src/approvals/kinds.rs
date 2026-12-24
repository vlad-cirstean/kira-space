//! The approval kinds of the database tools: how a `db.query` and an `exec.run` card read.

use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};
use kira_core::approvals::{ApprovalKind, ApprovalsView, Fact, Risk, Tone, Verdict, WherePart};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_core::view::approval::{boxed, detail_row};
use kira_core::view::method::method_colour;
use kira_editor::{EditorLanguage, FittedCode};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::beautify;
use kira_studio::connections::mcp::Enforcement;
use kira_ui::forms::form_checkbox;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::tokens::{colours, lengths};
use kira_wire::approvals::Item;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::exec;
use super::exec_card::ExecCard;
use super::panels::{InputsPanel, KeptPanel};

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

pub(crate) fn kinds() -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
    vec![
        ("db.query", Rc::new(DbQuery)),
        ("exec.run", Rc::new(ExecRun)),
        ("exec.response", Rc::new(super::response::ExecResponse)),
    ]
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct KeptUse {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) r#type: String,
    pub(super) secret: bool,
    pub(super) items: i64,
    pub(super) preview: String,
    pub(super) created_at: String,
    pub(super) expires_at: String,
    pub(super) pending: bool,
    pub(super) source: KeptSource,
    #[serde(deserialize_with = "nullable")]
    pub(super) sites: Vec<KeptSite>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct KeptSource {
    pub(super) kind: String,
    pub(super) request: String,
    pub(super) client: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct KeptSite {
    pub(super) field: String,
    pub(super) index: usize,
}

fn nullable<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    from: D,
) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(from)?.unwrap_or_default())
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
    #[serde(flatten)]
    filter: exec::Filter,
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
    // The clock's type parses the time; the crate that names it is not a dependency here.
    let now = Clock::now(cx);
    let early = |u: &KeptUse| {
        let mut at = now;
        u.expires_at.parse().map(|parsed| at = parsed).is_ok()
            && at.as_millisecond() < item.expires_at
    };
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

    fn plan_risks(plan: &Plan, cx: &App) -> Vec<Risk> {
        let mut out = Vec::new();
        if let Some(rows) = plan.estimated_rows_read {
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
        holder = holder.tooltip(tooltip(why, None));
    }
    Some(holder.into_any_element())
}

impl ApprovalKind for DbQuery {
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
        let Some(p) = parse::<Query>(item) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let kind = item.target.kind.as_str();
        if !kind.is_empty() && !ENGINES.contains(&kind) {
            out.push(WherePart {
                text: kind.to_owned().into(),
                label: Some("kind"),
                ..WherePart::default()
            });
        }
        if !p.host.is_empty() {
            out.push(where_data(p.host, "host"));
        }
        if !p.path.is_empty() {
            let mut part = where_data(p.path, "database");
            part.chip = true;
            out.push(part);
        }
        out
    }

    fn risks(&self, item: &Item, cx: &App) -> Vec<Risk> {
        let Some(p) = parse::<Query>(item) else {
            return Vec::new();
        };
        let mut out = p
            .plan
            .as_ref()
            .map_or_else(Vec::new, |plan| Self::plan_risks(plan, cx));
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
        let Some(p) = parse::<Query>(item) else {
            return unreadable(item, view, cx);
        };
        let statement = FittedCode::new(
            "db-mcp-approval-statement",
            EditorLanguage::Sql,
            p.statement,
            t(cx, common::FIELD_COMMAND_LABEL, &[]),
            window,
            cx,
        );
        let params = p.params.unwrap_or_default();
        let placeholders = p.placeholders.unwrap_or_default();
        let bound = params
            .into_iter()
            .enumerate()
            .map(|(at, name)| Pair {
                name: placeholders.get(at).cloned().unwrap_or_default(),
                value: name,
            })
            .collect();
        cx.new(|_| QueryBody {
            statement,
            params: bound,
            filter: p.filter,
        })
        .into()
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

fn pairs(testid: &'static str, rows: &[Pair]) -> AnyElement {
    let lines = rows.iter().map(|pair| {
        div()
            .flex()
            .gap(px(lengths::S_2))
            .font_family("JetBrains Mono")
            .child(
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(pair.name.clone())),
            )
            .child(div().min_w_0().child(text(pair.value.clone())))
    });
    mark(testid, div().flex().flex_col().children(lines)).into_any_element()
}

struct QueryBody {
    statement: FittedCode,
    params: Vec<Pair>,
    filter: exec::Filter,
}

impl Render for QueryBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div().child(mark(
            "db-mcp-approval-body",
            div().child(self.statement.element(cx)),
        ));
        if !self.params.is_empty() {
            body = body.child(pairs("db-approval-params", &self.params));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(boxed("db-approval-box-statement", body))
            .children(exec::filter("db", &self.filter, cx))
    }
}

struct QueryDetails {
    p: Query,
    read_only: bool,
}

impl Render for QueryDetails {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = |m: Message| t(cx, m, &[]);
        let mut column = div().flex().flex_col().gap(px(lengths::S_1)).child(mark(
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

struct ExecRun;

impl ApprovalKind for ExecRun {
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
            for (value, label) in [(binary, "tool"), (p.server, "server")] {
                if !value.is_empty() {
                    out.push(where_data(value, label));
                }
            }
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
        let kept: Vec<KeptUse> = request
            .kept
            .iter()
            .flatten()
            .filter(|u| !u.pending)
            .cloned()
            .collect();
        let kept = (!kept.is_empty()).then(|| KeptPanel::new(kept, view_state, cx));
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
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_2))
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
        let kept = self
            .kept
            .clone()
            .map(|kept| boxed("exec-approval-box-kept", div().child(kept)));
        let inputs = self
            .inputs
            .clone()
            .map(|inputs| boxed("exec-approval-box-inputs", div().child(inputs)));
        mark(
            "exec-approval-body",
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_2))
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
}

impl RequestView {
    pub(super) fn new(request: Request, window: &mut Window, cx: &mut App) -> Self {
        let form = request.body.as_ref().and_then(|body| body.form.clone());
        let mut content_type = String::new();
        let body = request.body.map(|body| {
            content_type.clone_from(&body.content_type);
            if body.form.is_some() {
                return Err(String::new());
            }
            let json = (body.content_type.to_ascii_lowercase().contains("json") && !body.truncated)
                .then(|| beautify::indent_json(&body.text))
                .flatten();
            match json {
                Some(pretty) => Ok(FittedCode::new(
                    "api-approval-body-text",
                    EditorLanguage::Json,
                    pretty,
                    t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[]),
                    window,
                    cx,
                )),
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
        }
    }

    pub(super) fn element(&self, cx: &App) -> gpui::Div {
        let line = div()
            .flex()
            .flex_wrap()
            .gap(px(lengths::S_2))
            .font_family("JetBrains Mono")
            .child(
                div()
                    .text_color(method_colour(&self.method).hsla())
                    .child(text(self.method.clone())),
            )
            .child(div().min_w_0().child(text(self.url.clone())));
        let mut inner = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(mark("api-approval-url", line));
        match &self.body {
            _ if self.form.is_some() => {
                let form = self.form.as_deref().unwrap_or_default();
                inner = inner.child(pairs("api-approval-form", form));
            }
            Some(Ok(code)) => inner = inner.child(code.element(cx)),
            Some(Err(raw)) => {
                let raw = div().font_family("JetBrains Mono").child(text(raw.clone()));
                inner = inner.child(mark("api-approval-body-text", raw));
            }
            None => {}
        }
        if !self.headers.is_empty() {
            inner = inner.child(detail_row(
                t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[]),
                pairs("api-approval-headers", &self.headers),
            ));
        }
        if !self.variables.is_empty() {
            inner = inner.child(detail_row(
                t(cx, common::MODULE_VARIABLES_LABEL, &[]),
                pairs("api-approval-variables", &self.variables),
            ));
        }
        inner
    }
}
