//! What a preview says would run.

use super::form_parts::error_line;
use gpui::{AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _, div};
use gpui_component::h_flex;
use kira_core::behaviour::answer::answered;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::Call;
use kira_query::error::error_text;
use kira_ui::controls::data_text;
use kira_ui::controls::error_alert;
use kira_ui::controls::{CardVariant, ChipVariant, branch_chip, card, chip, path_chip};
use kira_ui::icon::icon;
use kira_ui::layout::{column, data_column};
use kira_ui::mark::{Mark, mark, text};
use kira_ui::scale::IconSize;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_wire::scriptruns::Preview;
use kira_wire::scripts::CustomScript;

const MASKED: &str = "••••••••";

/// A dialog title that names the script, else `untitled`.
pub(crate) fn script_title(
    script: Option<&CustomScript>,
    named: Message,
    untitled: Message,
    cx: &App,
) -> String {
    match script {
        Some(s) => t(cx, named, &[("name", s.name.clone().into())]),
        None => t(cx, untitled, &[]),
    }
}

/// The failed call of a dialog, under its preview.
pub(crate) fn failure_alert(testid: &'static str, error: Option<&String>) -> Option<AnyElement> {
    error_alert(testid, error.cloned())
        .into_iter()
        .map(gpui::IntoElement::into_any_element)
        .next()
}

/// What a dialog shows of a script that was deleted while it was open.
pub(crate) fn script_gone(cx: &App) -> Vec<AnyElement> {
    error_alert("script-gone", Some(t(cx, msg::SCRIPT_GONE_ERROR, &[])))
        .into_iter()
        .map(gpui::IntoElement::into_any_element)
        .collect()
}

/// The preview of what would run and the form `K` it was asked with: a start waits until they
/// agree. A failed preview keeps the last one and says why.
pub(crate) struct PreviewGate<K> {
    preview: Option<Preview>,
    previewed: Option<K>,
    error: Option<String>,
}

impl<K> Default for PreviewGate<K> {
    fn default() -> Self {
        Self {
            preview: None,
            previewed: None,
            error: None,
        }
    }
}

impl<K: Clone + PartialEq + 'static> PreviewGate<K> {
    pub(crate) fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    pub(crate) fn error(&self) -> Option<&String> {
        self.error.as_ref()
    }

    /// What would run may have moved: the next `ask` sends again.
    pub(crate) fn forget(&mut self) {
        self.previewed = None;
    }

    /// Whether a start may go: the preview is of `now` and nothing blocks it.
    pub(crate) fn ready(&self, now: &K) -> bool {
        self.error.is_none()
            && self.previewed.as_ref() == Some(now)
            && self
                .preview
                .as_ref()
                .is_some_and(|p| p.missing.is_empty() && p.blocker.is_empty())
    }

    /// Asks for the preview of `key` unless it is shown. An answer to an older form, as `now`
    /// reads it then, is dropped.
    pub(crate) fn ask<V: 'static>(
        &self,
        key: K,
        call: impl FnOnce(&K, &mut Context<V>) -> Call<Preview>,
        select: fn(&mut V) -> &mut Self,
        now: fn(&V, &App) -> K,
        cx: &mut Context<V>,
    ) {
        if self.previewed.as_ref() == Some(&key) {
            return;
        }
        let call = call(&key, cx);
        answered(call.wait(), cx, move |view, result, cx| {
            if now(view, cx) != key {
                return;
            }
            let gate = select(view);
            match result {
                Ok(read) => {
                    gate.preview = Some(read);
                    gate.error = None;
                }
                Err(error) => gate.error = Some(error_text(&error)),
            }
            gate.previewed = Some(key);
        })
        .detach();
    }
}

/// `words` with each variable's value, or name, shown as a chip.
pub(crate) fn var_text(words: &str, vars: &[(&str, &str)]) -> gpui::Div {
    let mut line = h_flex().items_stretch().flex_wrap();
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

/// The web's `VarText`: a folder or branch draws as its chip, any other variable outlined.
fn var_mark(name: &str, value: &str) -> Mark<gpui::Div> {
    let chip = match name {
        "folder" => div().child(path_chip(value.to_owned(), ChipVariant::Default)),
        "branch" => div().child(branch_chip(value.to_owned(), ChipVariant::Default)),
        _ => outlined(value),
    };
    mark("var-chip", chip).data("var", name.to_owned())
}

/// A variable with no chip of its own kind, whatever it is named.
pub(crate) fn plain_var_chip(name: &str, value: &str) -> AnyElement {
    mark("var-chip", outlined(value))
        .data("var", name.to_owned())
        .into_any_element()
}

fn outlined(value: &str) -> gpui::Div {
    let info = colours::INFO.hsla();
    chip(Some(colours::BG_INPUT.hsla()), info, Some(info))
        .pad_x(Space::S2)
        .font_data()
        .child(icon("symbol-variable").sized(IconSize::Xs))
        .child(text(value.to_owned()))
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
    let data = |id: &'static str, words: String| mark(id, data_text(words));
    let mut rows = column(Space::S3).child(mark(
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
        rows = rows
            .child(line("run-limits", limits))
            .child(data(
                "run-tools",
                format!("--tools {}", preview.tools.join(",")),
            ))
            .child(data(
                "run-allowed-tools",
                format!("--allowedTools {}", preview.allowed_tools.join(" ")),
            ));
        if !preview.mcp_servers.is_empty() {
            let servers = preview.mcp_servers.join(", ");
            rows = rows.child(line(
                "run-mcp",
                t(
                    cx,
                    msg::RUN_MCP_SERVERS_LABEL,
                    &[("servers", servers.into())],
                ),
            ));
        }
    } else {
        rows = rows.child(data("run-command", preview.command.clone()));
    }
    if !preview.env.is_empty() {
        let mut env = data_column(Space::S0);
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
        rows = rows.child(mark("run-env", env));
    }
    if !preview.env_skipped.is_empty() {
        let names = preview.env_skipped.join(", ");
        rows = rows.child(line(
            "run-env-skipped",
            t(cx, msg::RUN_ENV_SKIPPED_LABEL, &[("names", names.into())]),
        ));
    }
    if !preview.secret_issue.is_empty() {
        rows = rows.child(error_line("run-secret-issue", preview.secret_issue.clone()));
    }
    if smart {
        rows = rows.child(line(
            "run-isolated",
            t(cx, msg::RUN_ISOLATED_BODY, &[("agent", agent.into())]),
        ));
    }
    mark("run-preview", card(CardVariant::Inset).child(rows)).into_any_element()
}
