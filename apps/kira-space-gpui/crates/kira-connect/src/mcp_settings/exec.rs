//! What the exec tool may run: per CLI its install state, the default of each effect and its rules.
//! Each write sends the whole list or map.

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, IntoElement,
    ParentElement as _, Render, Role, SharedString, Styled as _, Subscription, Window, div, px,
};
use kira_core::announce::announce;
use kira_core::behaviour::action::AsyncAction;
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::dialog_host::DialogHost;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::muted;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge,
};
use kira_ui::forms::{ToggleItem, field, form_switch, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::scale::HAIRLINE;
use kira_ui::tokens::colours;
use kira_wire::bridge::{
    DB_MCP_SERVICE_EXEC_TOOLS, ExecTool, ExecToolsArgs, ExecToolsResult, SETTINGS_SERVICE_SET,
    SettingsSetArgs,
};
use kira_wire::execcmd::{Action, ReviewClasses};
use kira_wire::execrules::Rule;
use kira_wire::model::{DbMcpPatch, DbMcpSettings, SettingsPatch};

use super::exec_rules::{allows_any, level, levels};
use super::row;
use super::rule_dialog::RuleDialog;

const ACTIONS: [&str; 3] = ["allow", "ask", "deny"];

pub(super) fn action_label(action: &str) -> Message {
    match action {
        "allow" => studio::PROJECT_CONNECTION_DIALOG_MCP_ALLOW_LABEL,
        "ask" => studio::PROJECT_CONNECTION_DIALOG_MCP_PROMPT_LABEL,
        _ => common::ACTION_DENY_LABEL,
    }
}

pub(super) fn action_items(cx: &App) -> Vec<ToggleItem> {
    ACTIONS
        .iter()
        .map(|&value| ToggleItem {
            value: value.into(),
            label: t(cx, action_label(value), &[]).into(),
            icon: None,
        })
        .collect()
}

pub(super) fn repositories_or(cx: &App) -> String {
    t(cx, common::MODULE_REPOSITORIES_LABEL, &[])
}

/// Which write a failure belongs under.
#[derive(Clone, PartialEq)]
enum Write {
    Unknown,
    Review(String),
    Defaults(String),
    Rules(String),
}

pub(super) struct ExecPane {
    tools: Option<Query<ExecToolsResult>>,
    editor: Entity<DialogHost<RuleDialog>>,
    writing: AsyncAction,
    wrote: Write,
    _subscriptions: Vec<Subscription>,
}

impl ExecPane {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tools = Key::new(DB_MCP_SERVICE_EXEC_TOOLS, &(ExecToolsArgs {},))
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        // Installs change outside the app: read again on each visit.
        client::invalidate(&Prefix::method(DB_MCP_SERVICE_EXEC_TOOLS), cx);
        let editor = cx.new(|cx| DialogHost::new(window, cx));
        let mut subscriptions: Vec<Subscription> =
            tools.as_ref().map(|q| q.observe(cx)).into_iter().collect();
        subscriptions.push(SettingsStore::observe(cx));
        Self {
            tools,
            editor,
            writing: AsyncAction::default(),
            wrote: Write::Unknown,
            _subscriptions: subscriptions,
        }
    }

    fn write(&mut self, what: Write, patch: DbMcpPatch, cx: &mut Context<Self>) {
        if self.writing.pending() {
            return;
        }
        self.wrote = what;
        let patch = SettingsPatch {
            db_mcp: Some(patch),
            ..SettingsPatch::default()
        };
        self.writing.run(
            cx,
            |this: &mut Self| &mut this.writing,
            move |cx| client::call(SETTINGS_SERVICE_SET, (SettingsSetArgs { patch },), cx).wait(),
            |settings, _, cx| SettingsStore::apply(settings, cx),
        );
    }

    /// The actions no toggle takes while a write is out: `write` would drop the press.
    fn held_values(&self) -> Vec<SharedString> {
        let pending = self.writing.pending();
        ACTIONS
            .iter()
            .filter(|_| pending)
            .map(|&value| value.into())
            .collect()
    }

    fn failure(&self, what: &Write, testid: String) -> Option<AnyElement> {
        let error = self.writing.error().filter(|_| self.wrote == *what)?;
        let error = alert(AlertVariant::Error).child(text(error.to_owned()));
        Some(mark(testid, error).into_any_element())
    }

    fn edit(&mut self, tool: ExecTool, index: Option<usize>, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |editor, cx| {
            editor.open(
                |owner, window, cx| RuleDialog::new(owner, tool, index, window, cx),
                window,
                cx,
            );
        });
    }

    fn unknown(&self, settings: &DbMcpSettings, cx: &mut Context<Self>) -> impl IntoElement {
        let label = t(cx, studio::SETTINGS_DB_MCP_EXEC_UNKNOWN_LABEL, &[]);
        let pane = cx.weak_entity();
        let choice = toggle_group(
            "settings-db-mcp-exec-unknown",
            action_items(cx),
            vec![settings.exec_unknown.clone().into()],
        )
        .disabled_values(self.held_values())
        .on_change(move |chosen, _, cx| {
            if let Some(value) = chosen.first() {
                let patch = DbMcpPatch {
                    exec_unknown: Some(value.to_string()),
                    ..DbMcpPatch::default()
                };
                pane.update(cx, |this, cx| this.write(Write::Unknown, patch, cx))
                    .ok();
            }
        });
        let hint = match settings.exec_unknown.as_str() {
            "ask" => studio::SETTINGS_DB_MCP_EXEC_UNKNOWN_ASK_BODY,
            "deny" => studio::SETTINGS_DB_MCP_EXEC_UNKNOWN_DENY_BODY,
            _ => studio::SETTINGS_DB_MCP_EXEC_UNKNOWN_ALLOW_BODY,
        };
        let block = field(label)
            .child(choice)
            .child(mark(
                "settings-db-mcp-exec-unknown-hint",
                muted(t(cx, hint, &[])).min_w_0(),
            ))
            .children(self.failure(&Write::Unknown, "settings-db-mcp-exec-unknown-error".into()));
        mark("settings-db-mcp-exec-unknown-field", div().child(block))
    }

    fn status(&self, tool: &ExecTool, cx: &App) -> impl IntoElement {
        let (variant, label) = match tool.status.kind.as_str() {
            "ok" => (BadgeVariant::Ok, common::INSTALLED_LABEL),
            "builtin" => (BadgeVariant::Ok, studio::SETTINGS_EXEC_STATE_BUILTIN_STATUS),
            _ => (BadgeVariant::Error, common::CLI_TOOL_NOT_FOUND_STATUS),
        };
        badge(format!("settings-exec-tool-status-{}", tool.binary))
            .variant(variant)
            .label(t(cx, label, &[]))
    }

    /// The install steps of this OS, each with its command to copy.
    fn setup(&self, tool: &ExecTool, cx: &mut Context<Self>) -> gpui::Div {
        let mut body = column(Space::S2).min_w_0();
        if !tool.status.reason.is_empty() {
            let reason = alert(AlertVariant::Warn).child(text(tool.status.reason.clone()));
            let testid = format!("settings-exec-tool-reason-{}", tool.binary);
            body = body.child(mark(testid, reason));
        }
        let os = match std::env::consts::OS {
            "macos" => "darwin",
            "windows" => "windows",
            _ => "linux",
        };
        let steps = tool
            .setup
            .steps
            .iter()
            .filter(|s| s.os.is_empty() || s.os == os)
            .map(|step| {
                let purpose = match step.purpose.as_str() {
                    "install" => Some(common::CLI_TOOL_STEP_INSTALL_LABEL),
                    "extension" => Some(common::CLI_TOOL_STEP_EXTENSION_LABEL),
                    "defaults" => Some(common::CLI_TOOL_STEP_DEFAULTS_LABEL),
                    "login" => Some(common::CLI_TOOL_STEP_LOGIN_LABEL),
                    "loginToken" => Some(common::CLI_TOOL_STEP_LOGIN_TOKEN_LABEL),
                    "check" => Some(common::CLI_TOOL_STEP_CHECK_LABEL),
                    _ => None,
                };
                let purpose = purpose.map_or_else(|| step.purpose.clone(), |m| t(cx, m, &[]));
                let command = step.command.clone();
                let copied = t(cx, workbench::OP_LOG_COPIED_COMMAND_ANNOUNCE, &[]);
                let copy = action_button(format!(
                    "settings-exec-tool-copy-{}-{}",
                    tool.binary, step.purpose
                ))
                .icon("copy")
                .name(t(cx, common::COPY_COMMAND_LABEL, &[]))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconSm)
                .on_press(move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(command.clone()));
                    announce(copied.clone(), cx);
                });
                let line = div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S1)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_data()
                            .child(text(step.command.clone())),
                    )
                    .child(copy);
                let item = div()
                    .flex()
                    .flex_col()
                    .child(muted(purpose).min_w_0())
                    .child(line);
                mark(
                    format!("settings-exec-tool-step-{}-{}", tool.binary, step.purpose),
                    item,
                )
                .role(Role::ListItem, step.command.clone())
            })
            .collect::<Vec<_>>();
        let testid = format!("settings-exec-tool-steps-{}", tool.binary);
        body = body.child(mark(testid, column(Space::S2).min_w_0().children(steps)));
        let url = tool.setup.docs_url.clone();
        let docs = action_button(format!("settings-exec-tool-docs-{}", tool.binary))
            .label(t(cx, common::CLI_TOOL_DOCS_LABEL, &[]))
            .variant(ButtonVariant::Link)
            .size(ButtonSize::Inline)
            .on_press(move |_, cx| kira_core::external::open_announced(&url, cx));
        body.child(div().flex().child(docs))
    }

    /// One toggle group per effect, then the review switches.
    fn defaults(
        &self,
        tool: &ExecTool,
        settings: &DbMcpSettings,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let held = levels(tool, &settings.exec_defaults);
        let mut body = column(Space::S2).min_w_0();
        for effect in &tool.effects {
            let named = [("effect", effect.clone().into())];
            let label = t(cx, studio::SETTINGS_EXEC_DEFAULT_LABEL, &named);
            let testid = format!("settings-exec-default-{}-{effect}", tool.binary);
            let pane = cx.weak_entity();
            let all = settings.exec_defaults.clone();
            let (binary, effect, current) = (tool.binary.clone(), effect.clone(), held.clone());
            let choice = toggle_group(
                testid,
                action_items(cx),
                vec![level(&held, &effect).0.to_string().into()],
            )
            .disabled_values(self.held_values())
            .on_change(move |chosen, _, cx| {
                let Some(value) = chosen.first() else { return };
                let mut next = current.clone();
                let action = Action(value.to_string().into());
                match effect.as_str() {
                    "read" => next.read = action,
                    "write" => next.write = action,
                    _ => next.destructive = action,
                }
                let mut all = all.clone();
                all.insert(binary.clone(), next);
                let patch = DbMcpPatch {
                    exec_defaults: Some(all),
                    ..DbMcpPatch::default()
                };
                let what = Write::Defaults(binary.clone());
                pane.update(cx, |this, cx| this.write(what, patch, cx)).ok();
            });
            body = body.child(field(label).child(choice));
        }
        if tool.review {
            body = body.child(self.review(tool, settings, cx));
        }
        body.children(self.failure(
            &Write::Defaults(tool.binary.clone()),
            format!("settings-exec-default-error-{}", tool.binary),
        ))
    }

    /// One switch per effect: hold that output for review before the agent gets it.
    fn review(
        &self,
        tool: &ExecTool,
        settings: &DbMcpSettings,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let held = settings
            .exec_review
            .get(&tool.binary)
            .cloned()
            .unwrap_or_default();
        let on = |classes: &ReviewClasses, effect: &str| match effect {
            "read" => classes.read,
            "write" => classes.write,
            _ => classes.destructive,
        };
        let mut body = column(Space::S2).min_w_0();
        for effect in &tool.effects {
            let named = [("effect", effect.clone().into())];
            let label = t(cx, studio::SETTINGS_EXEC_REVIEW_LABEL, &named);
            let help = t(cx, studio::SETTINGS_EXEC_REVIEW_DESCRIPTION, &named);
            let testid = format!("settings-exec-review-{}-{effect}", tool.binary);
            let pane = cx.weak_entity();
            let all = settings.exec_review.clone();
            let (binary, effect_name, classes) =
                (tool.binary.clone(), effect.clone(), held.clone());
            let switch = form_switch(testid, label.clone())
                .checked(on(&held, effect))
                .disabled(self.writing.pending())
                .on_change(move |next, _, cx| {
                    let mut classes = classes.clone();
                    match effect_name.as_str() {
                        "read" => classes.read = next,
                        "write" => classes.write = next,
                        _ => classes.destructive = next,
                    }
                    let mut all = all.clone();
                    all.insert(binary.clone(), classes);
                    let patch = DbMcpPatch {
                        exec_review: Some(all),
                        ..DbMcpPatch::default()
                    };
                    let what = Write::Review(binary.clone());
                    pane.update(cx, |this, cx| this.write(what, patch, cx)).ok();
                });
            let words = div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(text(label))
                .child(muted(help).min_w_0());
            body = body.child(div().flex().gap_by(Space::S2).child(switch).child(words));
        }
        body.children(self.failure(
            &Write::Review(tool.binary.clone()),
            format!("settings-exec-review-error-{}", tool.binary),
        ))
    }

    fn rule(
        &self,
        tool: &ExecTool,
        index: usize,
        rule: &Rule,
        rules: &[Rule],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let variant = match rule.action.0.as_ref() {
            "allow" => BadgeVariant::Ok,
            "deny" => BadgeVariant::Error,
            _ => BadgeVariant::Warn,
        };
        let listed = |values: &[String], any: Message| {
            if values.iter().any(|v| v == "*") {
                t(cx, any, &[])
            } else {
                values.join(", ")
            }
        };
        let words = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_by(Space::S2)
            .child(
                badge(format!("settings-exec-rule-action-{index}"))
                    .variant(variant)
                    .label(t(cx, action_label(&rule.action.0), &[])),
            )
            .child(text(rule.targets.join(", ")))
            .child(
                muted(listed(
                    &rule.verbs,
                    studio::SETTINGS_EXEC_RULE_ANY_VERB_LABEL,
                ))
                .min_w_0(),
            )
            .child(
                muted(listed(
                    &rule.effects,
                    studio::SETTINGS_EXEC_RULE_ANY_EFFECT_LABEL,
                ))
                .min_w_0(),
            );
        let button = |testid: &'static str, icon: &'static str, label: Message| {
            let label = t(cx, label, &[]);
            action_button(testid)
                .icon(icon)
                .name(label)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::IconSm)
        };
        let pane = cx.weak_entity();
        let held = tool.clone();
        let edit = button(
            "exec-rule-edit",
            "edit",
            studio::SETTINGS_EXEC_RULE_EDIT_ARIA,
        )
        .on_press(move |window, cx| {
            pane.update(cx, |this, cx| {
                this.edit(held.clone(), Some(index), window, cx);
            })
            .ok();
        });
        let pane = cx.weak_entity();
        let mut rest = rules.to_vec();
        rest.remove(index);
        let binary = tool.binary.clone();
        let remove = button(
            "exec-rule-remove",
            "trash",
            studio::PROJECT_CONNECTION_DIALOG_REMOVE_RULE_TOOLTIP,
        )
        .pending(self.writing.pending())
        .on_press(move |_, cx| {
            let patch = DbMcpPatch {
                exec_rules: Some(rest.clone()),
                ..DbMcpPatch::default()
            };
            let what = Write::Rules(binary.clone());
            pane.update(cx, |this, cx| this.write(what, patch, cx)).ok();
        });
        mark(
            format!("settings-exec-rule-{}", tool.binary),
            row(words, div().child(edit).child(remove)),
        )
        .into_any_element()
    }

    fn rules(
        &self,
        tool: &ExecTool,
        settings: &DbMcpSettings,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let all = &settings.exec_rules;
        let own: Vec<(usize, &Rule)> = all
            .iter()
            .enumerate()
            .filter(|(_, r)| r.tool == tool.binary)
            .collect();
        let mut body = column(Space::S2).min_w_0();
        if own.is_empty() {
            let empty = muted(t(cx, studio::SETTINGS_EXEC_RULES_EMPTY_BODY, &[])).min_w_0();
            let testid = format!("settings-exec-rules-empty-{}", tool.binary);
            body = body.child(mark(testid, empty));
        } else {
            let rows: Vec<AnyElement> = own
                .iter()
                .map(|(index, rule)| self.rule(tool, *index, rule, all, cx))
                .collect();
            let testid = format!("settings-exec-rules-{}", tool.binary);
            body = body.child(mark(testid, div().flex().flex_col().children(rows)));
        }
        body = body.children(self.failure(
            &Write::Rules(tool.binary.clone()),
            format!("settings-exec-rules-error-{}", tool.binary),
        ));
        let pane = cx.weak_entity();
        let held = tool.clone();
        let add = action_button(format!("settings-exec-rules-add-{}", tool.binary))
            .label(t(cx, studio::SETTINGS_EXEC_RULES_ADD_LABEL, &[]))
            .icon("add")
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |window, cx| {
                pane.update(cx, |this, cx| this.edit(held.clone(), None, window, cx))
                    .ok();
            });
        body = body.child(div().flex().child(add));
        let held = levels(tool, &settings.exec_defaults);
        let denied = tool
            .effects
            .iter()
            .all(|effect| *level(&held, effect) == Action::DENY)
            && !all.iter().any(|r| r.action == Action::ALLOW);
        if denied {
            let named = [("tool", tool.label.clone().into())];
            let words = t(cx, studio::SETTINGS_EXEC_NO_ALLOW_BODY, &named);
            let warning = alert(AlertVariant::Warn).child(text(words));
            let testid = format!("settings-exec-no-allow-{}", tool.binary);
            body = body.child(mark(testid, warning));
        }
        if allows_any(own.iter().map(|(_, r)| *r)) {
            let words = t(cx, studio::SETTINGS_EXEC_ALLOW_ANY_BODY, &[]);
            let warning = alert(AlertVariant::Warn).child(text(words));
            let testid = format!("settings-exec-allow-any-{}", tool.binary);
            body = body.child(mark(testid, warning));
        }
        body
    }

    fn tool(
        &self,
        tool: &ExecTool,
        settings: &DbMcpSettings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let head = div()
            .flex()
            .justify_between()
            .items_center()
            .child(text(tool.label.clone()))
            .child(self.status(tool, cx));
        let mut body = column(Space::S2).min_w_0().child(head);
        let details: Vec<&String> = [&tool.status.version, &tool.status.path]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect();
        if !details.is_empty() {
            let parts = details
                .into_iter()
                .map(|d| muted(d.clone()).min_w_0().font_data());
            let testid = format!("settings-exec-tool-details-{}", tool.binary);
            body = body.child(
                mark(
                    testid,
                    div().flex().flex_wrap().gap_by(Space::S4).children(parts),
                )
                .font_data(),
            );
        }
        if !tool.builtin && tool.status.kind != "ok" {
            body = body.child(self.setup(tool, cx));
        }
        let body = body
            .child(self.defaults(tool, settings, cx))
            .child(self.rules(tool, settings, cx))
            .border_t(px(HAIRLINE))
            .border_color(colours::BORDER.hsla())
            .pt(Space::S2.px());
        mark(format!("settings-exec-tool-{}", tool.binary), body).into_any_element()
    }
}

impl Render for ExecPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = SettingsStore::get(cx).db_mcp;
        let (tools, failed, fetching) = match &self.tools {
            Some(query) => {
                let state = query.state(cx);
                (
                    state.data.map(|d| d.tools.clone()).unwrap_or_default(),
                    state.error.map(error_text),
                    state.refreshing,
                )
            }
            None => (Vec::new(), None, false),
        };
        let mut body = column(Space::S2)
            .min_w_0()
            .child(muted(t(cx, studio::SETTINGS_EXEC_DESCRIPTION, &[])).min_w_0());
        if settings.exec_rules_invalid {
            let words = t(cx, studio::SETTINGS_EXEC_INVALID_BODY, &[]);
            let invalid = alert(AlertVariant::Error).child(text(words));
            body = body.child(mark("settings-exec-rules-invalid", invalid));
        }
        if let Some(error) = failed {
            let error = alert(AlertVariant::Error).child(text(error));
            body = body.child(mark("settings-exec-tools-error", error));
        }
        body = body.child(self.unknown(&settings, cx));
        let sections: Vec<AnyElement> = tools
            .iter()
            .map(|tool| self.tool(tool, &settings, cx))
            .collect();
        let refresh = action_button("settings-exec-tools-refresh")
            .label(t(cx, common::ACTION_REFRESH_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .pending(fetching)
            .on_press(|_, cx| {
                client::invalidate(&Prefix::method(DB_MCP_SERVICE_EXEC_TOOLS), cx);
            });
        body.children(sections)
            .child(div().flex().child(refresh))
            .child(self.editor.clone())
    }
}
