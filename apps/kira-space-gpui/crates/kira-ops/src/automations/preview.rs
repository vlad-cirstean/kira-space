//! What a preview says would run.

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::CallError;
use kira_query::error::error_text;
use kira_ui::controls::{AlertVariant, alert};
use kira_ui::mark::{Mark, mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::scriptruns::Preview;

const MASKED: &str = "••••••••";

/// What a dialog shows of a script that was deleted while it was open.
pub(crate) fn script_gone(cx: &App) -> Vec<AnyElement> {
    vec![
        alert(AlertVariant::Error)
            .child(text(t(cx, msg::SCRIPT_GONE_ERROR, &[])))
            .into_any_element(),
    ]
}

/// A failed preview keeps the last one and says why.
pub(crate) fn keep_preview(
    result: Result<Preview, CallError>,
    preview: &mut Option<Preview>,
    failed: &mut Option<String>,
) {
    match result {
        Ok(read) => {
            *preview = Some(read);
            *failed = None;
        }
        Err(error) => *failed = Some(error_text(&error)),
    }
}

/// `words` with each variable's value, or name, shown as a chip.
pub(crate) fn var_text(words: &str, vars: &[(&str, &str)]) -> gpui::Div {
    let mut line = div().flex().flex_wrap();
    let mut rest = words;
    loop {
        let found = vars
            .iter()
            .filter(|(_, value)| !value.is_empty())
            .filter_map(|&(name, value)| rest.find(value).map(|at| (at, name, value)))
            .min_by_key(|&(at, ..)| at);
        let Some((at, name, value)) = found else {
            break;
        };
        if at > 0 {
            line = line.child(text(rest[..at].to_owned()));
        }
        // A branch reads as the web's branch chip.
        let chip = var_mark(name, value);
        line = line.child(if name == "branch" {
            chip.data("chip", "branch").into_any_element()
        } else {
            chip.into_any_element()
        });
        rest = &rest[at + value.len()..];
    }
    if !rest.is_empty() {
        line = line.child(text(rest.to_owned()));
    }
    line
}

pub(crate) fn var_chip(name: &str, value: &str) -> AnyElement {
    var_mark(name, value).into_any_element()
}

fn var_mark(name: &str, value: &str) -> Mark<gpui::Div> {
    let chip = div()
        .px(px(lengths::S_1))
        .text_color(colours::INFO.hsla())
        .child(text(value.to_owned()));
    mark("var-chip", chip).data("var", name.to_owned())
}

pub(crate) fn run_preview(preview: &Preview, agent: String, cx: &App) -> AnyElement {
    let dir = &preview.dir;
    let folder = if dir.mode == "worktree" {
        let key = if dir.pending {
            msg::RUN_WORKTREE_PENDING_LABEL
        } else {
            msg::RUN_WORKTREE_LABEL
        };
        t(
            cx,
            key,
            &[
                ("branch", dir.branch.clone().into()),
                ("folder", dir.path.clone().into()),
            ],
        )
    } else {
        let mode = match dir.mode.as_str() {
            "fixed" => msg::DIR_CHOSEN_LABEL,
            "home" => msg::DIR_HOME_LABEL,
            _ => msg::DIR_KIRA_LABEL,
        };
        let mode = t(cx, mode, &[]);
        t(
            cx,
            msg::RUN_FOLDER_LABEL,
            &[("mode", mode.into()), ("folder", dir.path.clone().into())],
        )
    };
    let line = |id: &'static str, words: String| mark(id, div().child(text(words)));
    let mut card = div().flex().flex_col().gap(px(lengths::S_1)).child(mark(
        "run-folder",
        var_text(&folder, &[("folder", &dir.path), ("branch", &dir.branch)]),
    ));
    let smart = preview.kind == "smart";
    if smart {
        let model = ("model", preview.model.clone().into());
        let timeout = ("timeout", preview.timeout.clone().into());
        let limits = if preview.max_budget_usd > 0.0 {
            let budget = kira_i18n::format::currency(Clock::locale(cx), preview.max_budget_usd);
            t(
                cx,
                msg::RUN_LIMITS_LABEL,
                &[model, ("budget", budget.into()), timeout],
            )
        } else {
            t(cx, msg::RUN_LIMITS_NO_CAP_LABEL, &[model, timeout])
        };
        card = card
            .child(line("run-limits", limits))
            .child(line(
                "run-tools",
                format!("--tools {}", preview.tools.join(",")),
            ))
            .child(line(
                "run-allowed-tools",
                format!("--allowedTools {}", preview.allowed_tools.join(" ")),
            ));
        if !preview.mcp_servers.is_empty() {
            let servers = preview.mcp_servers.join(", ");
            card = card.child(line(
                "run-mcp",
                t(
                    cx,
                    msg::RUN_MCP_SERVERS_LABEL,
                    &[("servers", servers.into())],
                ),
            ));
        }
    } else {
        card = card.child(line("run-command", preview.command.clone()));
    }
    if !preview.env.is_empty() {
        let mut env = div().flex().flex_col();
        for e in &preview.env {
            let value = if !e.secret {
                e.value.clone()
            } else if e.saved {
                let saved = t(cx, msg::PARAMS_SECRET_VALUE_SAVED_STATUS, &[]);
                t(
                    cx,
                    common::WITH_DETAIL_LABEL,
                    &[
                        ("first", MASKED.to_owned().into()),
                        ("second", saved.into()),
                    ],
                )
            } else {
                MASKED.to_owned()
            };
            let from = if e.from_var.starts_with("env:") {
                "environment"
            } else {
                "param"
            };
            env = env.child(
                mark(
                    "run-env-row",
                    div().child(text(format!("{}={value}", e.name))),
                )
                .data("from", from),
            );
        }
        card = card.child(mark("run-env", env));
    }
    if !preview.env_skipped.is_empty() {
        let names = preview.env_skipped.join(", ");
        card = card.child(line(
            "run-env-skipped",
            t(cx, msg::RUN_ENV_SKIPPED_LABEL, &[("names", names.into())]),
        ));
    }
    if !preview.secret_issue.is_empty() {
        card = card.child(mark(
            "run-secret-issue",
            div()
                .text_color(colours::ERROR.hsla())
                .child(text(preview.secret_issue.clone())),
        ));
    }
    if smart {
        card = card.child(line(
            "run-isolated",
            t(cx, msg::RUN_ISOLATED_BODY, &[("agent", agent.into())]),
        ));
    }
    mark("run-preview", card).into_any_element()
}
