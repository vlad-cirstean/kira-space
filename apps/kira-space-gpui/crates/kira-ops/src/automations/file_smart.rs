//! The Smart tab: model and budget, built-in tools, and MCP server grants.

use kira_ui::controls::muted;
use kira_ui::layout::{column, row};
use kira_ui::scale::Space;
use std::collections::HashMap;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{ToggleItem, form_input, toggle_group};
use kira_ui::mark::{mark, text};
use kira_wire::Json;
use kira_wire::bridge as b;
use kira_wire::harness::UserServer;

use super::data::BUILTIN_TOOLS;
use super::file_dialog::FileDialog;
use super::file_params::remove_button;
use super::form_parts::BoxHost as _;
use super::form_parts::{error_line, field};
use super::run_model::{
    DEFAULT_BUDGET, allowed_tools, at, budget_error, flag_at, list_at, strings, text_at,
};

/// The CLI flag name the granted tools go to.
const ALLOWED_FLAG: &str = "--allowedTools";

#[derive(Default)]
pub(super) struct Servers {
    asked: bool,
    listed: Option<(String, Vec<UserServer>)>,
    /// Tool names being typed, by server.
    typed: HashMap<String, String>,
}

fn json_strings(values: Vec<String>) -> Option<Json> {
    (!values.is_empty()).then(|| Json::Array(values.into_iter().map(Json::String).collect()))
}

fn number(value: f64) -> Json {
    serde_json::Number::from_f64(value).map_or(Json::Null, Json::Number)
}

impl FileDialog {
    fn set_smart(&mut self, key: &'static str, value: Option<Json>, cx: &mut Context<Self>) {
        self.set(&["smart", key], value, cx);
    }

    fn server_choice(&self, server: &str) -> Option<(bool, Vec<String>)> {
        list_at(&self.form.model, &["smart", "mcp"])
            .iter()
            .find(|c| text_at(c, &["server"]) == server)
            .map(|c| (flag_at(c, &["all_tools"]), strings(list_at(c, &["tools"]))))
    }

    /// Replaces one server's grant; `None` drops it.
    fn set_server(
        &mut self,
        server: &str,
        grant: Option<(bool, Vec<String>)>,
        cx: &mut Context<Self>,
    ) {
        let mut rows: Vec<Json> = list_at(&self.form.model, &["smart", "mcp"])
            .iter()
            .filter(|c| text_at(c, &["server"]) != server)
            .cloned()
            .collect();
        if let Some((all, tools)) = grant {
            let tools = if all { Vec::new() } else { tools };
            rows.push(serde_json::json!({ "server": server, "all_tools": all, "tools": tools }));
        }
        self.set_smart("mcp", (!rows.is_empty()).then(|| Json::Array(rows)), cx);
    }

    fn add_tool(&mut self, server: &str, cx: &mut Context<Self>) {
        let name = self
            .servers
            .typed
            .get(server)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        if name.is_empty() {
            return;
        }
        let (_, mut tools) = self.server_choice(server).unwrap_or_default();
        tools.retain(|t| *t != name);
        tools.push(name);
        self.servers.typed.remove(server);
        self.set_server(server, Some((false, tools)), cx);
    }

    fn ask_servers(&mut self, cx: &mut Context<Self>) {
        self.servers.asked = true;
        let call = client::call(b::SCRIPT_RUNS_SERVICE_MCP_SERVERS, [], cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if let Ok(list) = result {
                    this.servers.listed = Some((list.source, list.servers));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn settings_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let model = text_at(&self.form.model, &["smart", "model"]);
        let store = self.store.read(cx);
        let mut models = store.models().to_vec();
        let shown = if model.is_empty() {
            store.default_model().to_owned()
        } else {
            model
        };
        if !models.contains(&shown) && !shown.is_empty() {
            models.insert(0, shown.clone());
        }
        let weak = cx.weak_entity();
        let toggles = models
            .iter()
            .map(|m| ToggleItem {
                value: m.clone().into(),
                label: m.clone().into(),
                icon: None,
            })
            .collect();
        let group = toggle_group(
            "smart-model-option",
            toggles,
            vec![SharedString::from(shown)],
        )
        .on_change(move |chosen: Vec<SharedString>, _, cx| {
            if let Some(value) = chosen.first().map(ToString::to_string) {
                weak.update(cx, |this, cx| {
                    this.set_smart("model", Some(Json::String(value)), cx);
                })
                .ok();
            }
        });
        let cap_value = at(&self.form.model, &["smart", "max_budget_usd"]).and_then(Json::as_f64);
        // Text that means the model's number stays as typed, so "0." can go on to "0.5".
        let budget = self
            .boxes
            .text("smart-budget", cx)
            .filter(|typed| typed.trim().parse::<f64>().ok() == cap_value)
            .or_else(|| cap_value.map(|v| v.to_string()))
            .unwrap_or_default();
        let no_cap = flag_at(&self.form.model, &["smart", "no_cost_cap"]);
        let budget_state = self.line(
            "smart-budget",
            &budget,
            Box::new(|this, next, cx| {
                let value = next.trim().parse::<f64>().ok().map(number);
                this.set_smart("max_budget_usd", value, cx);
            }),
            window,
            cx,
        );
        let cap = Self::check(
            "smart-no-cost-cap",
            t(cx, msg::SMART_NO_COST_CAP_LABEL, &[]),
            no_cap,
            false,
            |this, on, cx| {
                let budget = at(&this.form.model, &["smart", "max_budget_usd"])
                    .and_then(Json::as_f64)
                    .unwrap_or(0.0);
                if !on && budget <= 0.0 {
                    this.set_smart("max_budget_usd", Some(number(DEFAULT_BUDGET)), cx);
                }
                this.set_smart("no_cost_cap", Some(Json::Bool(on)), cx);
            },
            cx,
        );
        let timeout = self.text_line("smart-timeout", &["smart", "timeout"], window, cx);
        let mut out = column(Space::S3)
            .child(field(
                t(cx, msg::SMART_MODEL_LABEL, &[]),
                mark("smart-model", div().child(group)),
            ))
            .child(
                row(Space::S2)
                    .child(field(
                        t(cx, msg::SMART_BUDGET_LABEL, &[]),
                        form_input("smart-budget", &budget_state).disabled(no_cap),
                    ))
                    .child(cap)
                    .child(field(t(cx, common::FIELD_TIMEOUT_LABEL, &[]), timeout)),
            );
        if let Some(error) = budget_error(&self.form.model, cx) {
            out = out.child(error_line("script-dialog-budget-error", error));
        }
        mark("smart-settings", out).into_any_element()
    }

    fn tools_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tools = strings(list_at(&self.form.model, &["smart", "tools"]));
        let weak = cx.weak_entity();
        let reset = action_button("smart-tools-default")
            .label(t(cx, msg::SMART_DEFAULT_TOOLS_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    let all = BUILTIN_TOOLS.map(String::from).to_vec();
                    this.set_smart("tools", json_strings(all), cx);
                    this.set_smart("bash_patterns", None, cx);
                })
                .ok();
            });
        let mut out = column(Space::S3).child(
            row(Space::S2)
                .child(text(t(cx, msg::SMART_TOOLS_LABEL, &[])))
                .child(reset),
        );
        if tools.is_empty() {
            out = out.child(mark(
                "smart-tools-none",
                muted(t(cx, msg::SMART_TOOLS_NONE_HINT, &[])),
            ));
        }
        let mut boxes = row(Space::S2).flex_wrap();
        for tool in BUILTIN_TOOLS {
            boxes = boxes.child(Self::check(
                format!("smart-tool-{tool}"),
                tool,
                tools.iter().any(|t| t == tool),
                false,
                move |this, on, cx| {
                    let mut next = strings(list_at(&this.form.model, &["smart", "tools"]));
                    next.retain(|t| t != tool);
                    if on {
                        next.push(tool.to_owned());
                    } else if tool == "Bash" {
                        this.set_smart("bash_patterns", None, cx);
                    }
                    this.set_smart(
                        "tools",
                        Some(Json::Array(next.into_iter().map(Json::String).collect())),
                        cx,
                    );
                },
                cx,
            ));
        }
        out = out.child(boxes);
        if tools.iter().any(|t| t == "Bash") {
            out = out.child(self.bash_patterns(window, cx));
        }
        let granted = allowed_tools(&self.form.model).join(" ");
        let granted = if granted.is_empty() {
            t(cx, common::STATE_NONE_OPTION, &[])
        } else {
            granted
        };
        out = out.child(mark(
            "smart-allowed-line",
            muted(format!("{ALLOWED_FLAG} {granted}")),
        ));
        mark("smart-tools", out).into_any_element()
    }

    fn bash_patterns(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let example = t(cx, msg::SMART_BASH_EXAMPLE_EXAMPLE, &[]);
        let mut out = column(Space::S3).child(muted(t(
            cx,
            msg::SMART_BASH_HINT_HINT,
            &[("example", example.into())],
        )));
        for (i, pattern) in strings(list_at(&self.form.model, &["smart", "bash_patterns"]))
            .into_iter()
            .enumerate()
        {
            let weak = cx.weak_entity();
            let held = pattern.clone();
            let remove = remove_button(
                format!("smart-bash-remove-{i}"),
                "close",
                t(
                    cx,
                    msg::SMART_REMOVE_TOOLTIP,
                    &[("name", pattern.clone().into())],
                ),
            )
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    let mut next = strings(list_at(&this.form.model, &["smart", "bash_patterns"]));
                    next.retain(|p| *p != held);
                    this.set_smart("bash_patterns", json_strings(next), cx);
                })
                .ok();
            });
            out = out.child(mark(
                "smart-bash-pattern",
                row(Space::S2)
                    .child(div().flex_1().child(text(pattern)))
                    .child(remove),
            ));
        }
        let typed = self.servers.typed.get("").cloned().unwrap_or_default();
        let state = self.line(
            "smart-bash-input",
            &typed,
            Box::new(|this, next, cx| {
                this.servers.typed.insert(String::new(), next);
                cx.notify();
            }),
            window,
            cx,
        );
        let weak = cx.weak_entity();
        let add = action_button("smart-bash-add")
            .icon("add")
            .label(t(cx, msg::SMART_ADD_PATTERN_ARIA, &[]))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::KiraIcon)
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| {
                    let pattern = this
                        .servers
                        .typed
                        .get("")
                        .map(|p| p.trim().to_owned())
                        .unwrap_or_default();
                    let mut next = strings(list_at(&this.form.model, &["smart", "bash_patterns"]));
                    if pattern.is_empty() || next.contains(&pattern) {
                        return;
                    }
                    next.push(pattern);
                    this.servers.typed.remove("");
                    this.set_smart("bash_patterns", json_strings(next), cx);
                })
                .ok();
            });
        out = out.child(
            row(Space::S2)
                .child(div().flex_1().child(form_input("smart-bash-input", &state)))
                .child(add),
        );
        mark("smart-bash-patterns", out).into_any_element()
    }

    fn server_tools(
        &mut self,
        server: &str,
        all: bool,
        chosen: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let held = server.to_owned();
        let mut out = column(Space::S3).child(Self::check(
            "smart-mcp-all",
            t(cx, msg::SMART_MCP_ALL_TOOLS_LABEL, &[]),
            all,
            false,
            move |this, on, cx| {
                let tools = this.server_choice(&held).map(|c| c.1).unwrap_or_default();
                this.set_server(&held, Some((on, tools)), cx);
            },
            cx,
        ));
        if !all {
            for name in chosen {
                let (held, tool) = (server.to_owned(), name.clone());
                let weak = cx.weak_entity();
                let remove = remove_button(
                    format!("smart-mcp-remove-{server}-{name}"),
                    "close",
                    t(
                        cx,
                        msg::SMART_REMOVE_TOOLTIP,
                        &[("name", name.clone().into())],
                    ),
                )
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| {
                        let mut tools = this.server_choice(&held).map(|c| c.1).unwrap_or_default();
                        tools.retain(|t| *t != tool);
                        this.set_server(&held, Some((false, tools)), cx);
                    })
                    .ok();
                });
                out = out.child(row(Space::S2).child(text(name.clone())).child(remove));
            }
            let typed = self.servers.typed.get(server).cloned().unwrap_or_default();
            let held = server.to_owned();
            let state = self.line(
                &format!("smart-mcp-add-input-{server}"),
                &typed,
                Box::new(move |this, next, _| {
                    this.servers.typed.insert(held.clone(), next);
                }),
                window,
                cx,
            );
            let held = server.to_owned();
            let weak = cx.weak_entity();
            let add = action_button("smart-mcp-add")
                .label(t(cx, common::ACTION_ADD_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| this.add_tool(&held, cx)).ok();
                });
            out = out.child(
                row(Space::S2)
                    .child(
                        div()
                            .flex_1()
                            .child(form_input("smart-mcp-add-input", &state)),
                    )
                    .child(add),
            );
        }
        mark("smart-mcp-tools", out).into_any_element()
    }

    fn mcp_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.servers.asked {
            self.ask_servers(cx);
        }
        let listed = self.servers.listed.clone();
        let app = listed.as_ref().is_some_and(|(source, _)| source == "app");
        let words = if app {
            msg::SMART_MCP_HINT_APP_HINT
        } else {
            msg::SMART_MCP_HINT_HINT
        };
        let mut out = column(Space::S3)
            .child(text(t(cx, msg::SMART_MCP_LABEL, &[])))
            .child(muted(t(
                cx,
                words,
                &[("agent", self.store.read(cx).agent_label(cx).into())],
            )));
        let Some((_, servers)) = listed else {
            return mark("smart-mcp", out).into_any_element();
        };
        if servers.is_empty() {
            out = out.child(mark(
                "smart-mcp-none",
                muted(t(cx, msg::SMART_MCP_NONE_EMPTY_HINT, &[])),
            ));
        }
        for server in servers {
            let grant = self.server_choice(&server.name);
            let held = server.name.clone();
            let toggle = Self::check(
                format!("smart-mcp-switch-{}", server.name),
                server.name.clone(),
                grant.is_some(),
                false,
                move |this, on, cx| {
                    this.set_server(&held, on.then(|| (true, Vec::new())), cx);
                },
                cx,
            );
            let mut line = row(Space::S2)
                .child(toggle)
                .child(muted(format!("{} {}", server.transport, server.target)));
            if !server.status.is_empty() {
                let status = match server.status.as_str() {
                    "connected" => msg::SMART_MCP_STATUS_CONNECTED_STATUS,
                    "failed" => msg::SMART_MCP_STATUS_FAILED_STATUS,
                    "needsAuth" => msg::SMART_MCP_STATUS_NEEDS_AUTH_STATUS,
                    "pending" => msg::SMART_MCP_STATUS_PENDING_STATUS,
                    _ => msg::SMART_MCP_STATUS_UNKNOWN_STATUS,
                };
                line = line.child(mark("smart-mcp-status", muted(t(cx, status, &[]))));
            }
            let mut block = column(Space::S3).child(line);
            if let Some((all, chosen)) = grant {
                block = block.child(self.server_tools(&server.name, all, &chosen, window, cx));
            }
            out = out.child(mark("smart-mcp-server", block).data("server", server.name.clone()));
        }
        mark("smart-mcp", out).into_any_element()
    }

    pub(super) fn smart_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings_row(window, cx);
        let tools = self.tools_section(window, cx);
        let mcp = self.mcp_section(window, cx);
        column(Space::S3)
            .child(settings)
            .child(tools)
            .child(mcp)
            .into_any_element()
    }
}
