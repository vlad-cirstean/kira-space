//! The Script, Folder and MCP tabs.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::text::t;
use kira_core::view::overlays::open_named_menu;
use kira_core::view::swatch::swatch_row;
use kira_i18n::messages::catalog::{automations as msg, common, workbench};
use kira_query::client;
use kira_studio::environments::{
    BINDING_ACTIVE, BINDING_OFF, active_environment, environment_stem,
};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{ToggleItem, form_input, form_textarea, toggle_group};
use kira_ui::mark::{mark, text};
use kira_wire::Json;
use kira_wire::bridge as b;
use kira_wire::scriptruns::ResolveDirArgs;

use super::file_dialog::FileDialog;
use super::form_parts::{column, error_line, field, hint, row};
use super::run_model::{flag_at, is_smart, list_at, text_at};
use super::vars::{BUILTIN_VARS, vars_used};

/// One value of a toggle row.
pub(super) fn choice(
    testid: impl Into<SharedString>,
    items: &[(&'static str, String)],
    selected: &str,
    set: impl Fn(&mut FileDialog, String, &mut Context<FileDialog>) + 'static,
    cx: &mut Context<FileDialog>,
) -> AnyElement {
    let items = items
        .iter()
        .map(|(value, label)| ToggleItem {
            value: (*value).into(),
            label: label.clone().into(),
            icon: None,
        })
        .collect();
    let weak = cx.weak_entity();
    toggle_group(testid, items, vec![SharedString::from(selected.to_owned())])
        .on_change(move |chosen: Vec<SharedString>, _, cx| {
            // A press on the chosen one keeps it.
            if let Some(value) = chosen.first().map(ToString::to_string) {
                weak.update(cx, |this, cx| set(this, value, cx)).ok();
            }
        })
        .into_any_element()
}

impl FileDialog {
    pub(super) fn text_line(
        &mut self,
        testid: &'static str,
        path: &'static [&'static str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = text_at(&self.form.model, path);
        let state = self.line(
            testid,
            &value,
            Box::new(move |this, next, cx| this.set(path, Some(Json::String(next)), cx)),
            window,
            cx,
        );
        form_input(testid, &state).into_any_element()
    }

    fn binding(&self) -> String {
        let chosen = text_at(&self.form.model, &["environment"]);
        if chosen.is_empty() {
            BINDING_OFF.to_owned()
        } else {
            chosen
        }
    }

    fn environment_label(&self, binding: &str, cx: &Context<Self>) -> String {
        match binding {
            BINDING_OFF => t(cx, common::OFF_STATUS, &[]),
            BINDING_ACTIVE => active_environment(&self.environments).map_or_else(
                || t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
                |e| e.name.clone(),
            ),
            stem => self
                .environments
                .iter()
                .find(|e| environment_stem(e) == stem)
                .map_or_else(|| stem.to_owned(), |e| e.name.clone()),
        }
    }

    /// Reads the environments, then opens the picker under the pointer.
    fn pick_environment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let call = client::call(b::ENVIRONMENTS_SERVICE_LIST, [], cx);
        cx.spawn_in(window, async move |this, cx| {
            let list = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                if let Ok(list) = list {
                    this.environments = list;
                }
                let items = this.environment_menu(cx);
                open_named_menu(window, at, "api-environment-menu", items, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn environment_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
        let option = |testid: &'static str, value: String, label: String| {
            let weak = weak.clone();
            let picked = value.clone();
            RadioRow::Option(Box::new(RadioOption {
                entry: Entry {
                    id: value.clone().into(),
                    test_id: Some(testid.into()),
                    label: label.into(),
                    ..Entry::default()
                },
                value: Some(value.into()),
                rerun: false,
                run: std::rc::Rc::new(move |cx| {
                    let (weak, picked) = (weak.clone(), picked.clone());
                    cx.defer(move |cx| {
                        weak.update(cx, |this, cx| {
                            this.set(&["environment"], Some(Json::String(picked)), cx);
                        })
                        .ok();
                    });
                }),
            }))
        };
        let active = active_environment(&self.environments).map_or_else(
            || t(cx, workbench::ENVIRONMENTS_PICKER_NONE_ACTIVE_OPTION, &[]),
            |e| {
                t(
                    cx,
                    workbench::ENVIRONMENTS_PICKER_ACTIVE_OPTION,
                    &[("name", e.name.clone().into())],
                )
            },
        );
        let mut options = vec![
            option(
                "api-environment-option-off",
                BINDING_OFF.to_owned(),
                t(cx, common::OFF_STATUS, &[]),
            ),
            option(
                "api-environment-option-active",
                BINDING_ACTIVE.to_owned(),
                active,
            ),
        ];
        options.extend(self.environments.iter().map(|e| {
            option(
                "api-environment-option",
                environment_stem(e).to_owned(),
                e.name.clone(),
            )
        }));
        vec![MenuItem::Radio {
            id: "environment".into(),
            value: Some(self.binding().into()),
            items: options,
        }]
    }

    fn body_uses(&self, body: &str, cx: &Context<Self>) -> Option<String> {
        let mut known: Vec<String> = list_at(&self.form.model, &["params"])
            .iter()
            .map(|p| text_at(p, &["name"]))
            .collect();
        known.extend(BUILTIN_VARS.iter().map(|v| (*v).to_owned()));
        let used: Vec<String> = if is_smart(&self.form.model) {
            vars_used(body)
                .into_iter()
                .filter(|v| known.iter().any(|k| k == v))
                .map(|v| format!("{{{v}}}"))
                .collect()
        } else {
            known
                .iter()
                .map(|name| format!("$KIRA_PARAM_{}", name.to_uppercase()))
                .filter(|token| body.contains(token.as_str()))
                .collect()
        };
        (!used.is_empty()).then(|| {
            format!(
                "{} {}",
                t(cx, common::FIELD_PARAMETERS_LABEL, &[]),
                used.join(", ")
            )
        })
    }

    pub(super) fn script_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let smart = is_smart(&self.form.model);
        let mut out = column();
        let mut name = field(
            t(cx, common::FIELD_NAME_LABEL, &[]),
            self.text_line("script-dialog-name", &["name"], window, cx),
        );
        if let Some(error) = self.error_for("/name") {
            name = name.child(error_line("script-dialog-name-error", error));
        }
        out = out.child(name);
        let collection = field(
            t(cx, common::COLLECTION_LABEL, &[]),
            self.text_line("script-dialog-collection", &["collection"], window, cx),
        );
        let color = text_at(&self.form.model, &["color"]);
        let weak = cx.weak_entity();
        let swatches = swatch_row(
            "script-dialog-color",
            &color,
            move |name, _, cx| {
                weak.update(cx, |this, cx| {
                    let value = if name == "none" { "" } else { name };
                    this.set(&["color"], Some(Json::String(value.to_owned())), cx);
                })
                .ok();
            },
            cx,
        );
        out = out.child(
            row()
                .child(div().flex_1().child(collection))
                .child(field(t(cx, common::FIELD_COLOUR_LABEL, &[]), swatches)),
        );

        let binding = self.binding();
        let label = self.environment_label(&binding, cx);
        let weak = cx.weak_entity();
        let picker = action_button("api-environment-select")
            .label(label)
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::Kira)
            .data("value", binding.clone())
            .on_press(move |window, cx| {
                weak.update(cx, |this, cx| this.pick_environment(window, cx))
                    .ok();
            });
        let mut environment = field(
            t(cx, common::FIELD_ENVIRONMENT_LABEL, &[]),
            mark("script-dialog-environment", row().child(picker)),
        );
        if binding == BINDING_ACTIVE {
            environment = environment.child(mark(
                "script-dialog-environment-hint",
                hint(t(cx, msg::DIALOG_SCRIPT_ENVIRONMENT_ACTIVE_HINT, &[])),
            ));
        }
        if smart && binding != BINDING_OFF {
            environment =
                environment.child(hint(t(cx, msg::DIALOG_SCRIPT_ENVIRONMENT_SMART_HINT, &[])));
        }
        if let Some(error) = self.error_for("/environment") {
            environment = environment.child(error_line("script-dialog-environment-error", error));
        }
        out = out.child(environment);

        let key = if smart { "prompt" } else { "command" };
        let body = text_at(&self.form.model, &[key]);
        let state = self.area(
            "script-dialog-command",
            &body,
            Box::new(move |this, next, cx| this.set(&[key], Some(Json::String(next)), cx)),
            window,
            cx,
        );
        let label = if smart {
            common::PROMPT_LABEL
        } else {
            common::FIELD_COMMAND_LABEL
        };
        let mut command = field(
            t(cx, label, &[]),
            form_textarea("script-dialog-command", &state),
        );
        if let Some(error) = self.error_for(if smart { "/prompt" } else { "/command" }) {
            command = command.child(error_line("script-dialog-command-error", error));
        }
        if let Some(uses) = self.body_uses(&body, cx) {
            command = command.child(mark("script-dialog-uses", hint(uses)));
        }
        out = out.child(command);
        mark("run-tab-script", out).into_any_element()
    }

    /// The folder a run of this file gets, asked once.
    fn ask_folder(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.view(cx).map(|v| v.id.clone()) else {
            return;
        };
        self.folder = Some(Default::default());
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_RESOLVE_DIR,
            (ResolveDirArgs { script_id: id },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if let Ok(dir) = result {
                    this.folder = Some(dir);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t(cx, msg::DIALOG_SCRIPT_CHOOSE_FOLDER_TITLE, &[]).into()),
        };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.first().map(|p| p.display().to_string()) else {
                return;
            };
            this.update(cx, |this, cx| {
                this.set(&["path"], Some(Json::String(path)), cx);
                this.set(&["dir"], Some(Json::String("fixed".into())), cx);
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn folder_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.folder.is_none() {
            self.ask_folder(cx);
        }
        let fixed = text_at(&self.form.model, &["dir"]) == "fixed";
        let items = [
            ("kira", t(cx, msg::DIR_KIRA_LABEL, &[])),
            ("fixed", t(cx, msg::DIALOG_SCRIPT_CHOOSE_FOLDER_LABEL, &[])),
        ];
        let toggle = choice(
            "script-dialog-dir",
            &items,
            if fixed { "fixed" } else { "kira" },
            |this, mode, cx| {
                let value = if mode == "fixed" { "fixed" } else { "" };
                this.set(&["dir"], Some(Json::String(value.to_owned())), cx);
                if mode != "fixed" {
                    this.set(&["path"], Some(Json::String(String::new())), cx);
                }
            },
            cx,
        );
        let mut folder = field(
            t(cx, msg::DIALOG_SCRIPT_RUN_FOLDER_LABEL, &[]),
            mark("script-dialog-dirmode", div().child(toggle)),
        );
        let dir = self.folder.clone().unwrap_or_default();
        if fixed {
            let path = text_at(&self.form.model, &["path"]);
            let shown = if path.is_empty() {
                t(cx, msg::DIALOG_SCRIPT_NO_FOLDER_STATUS, &[])
            } else {
                path
            };
            let weak = cx.weak_entity();
            let choose = action_button("script-dialog-workingdir-choose")
                .label(t(cx, common::ACTION_CHOOSE_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(move |window, cx| {
                    weak.update(cx, |this, cx| this.choose_folder(window, cx))
                        .ok();
                });
            folder = folder.child(
                row()
                    .child(mark(
                        "script-dialog-workingdir",
                        div().flex_1().child(text(shown)),
                    ))
                    .child(choose),
            );
        } else {
            let id = self.view(cx).map(|v| v.id.clone()).unwrap_or_default();
            let base = if dir.base.is_empty() {
                "…"
            } else {
                dir.base.as_str()
            };
            folder = folder.child(mark(
                "script-dialog-dir-preview",
                hint(format!("{base}/automations/{id}")),
            ));
        }
        if !dir.blocker.is_empty() {
            folder = folder.child(error_line("script-dialog-dir-blocker", dir.blocker));
        }
        if let Some(error) = self.error_for("/path").or_else(|| self.error_for("/dir")) {
            folder = folder.child(error_line("script-dialog-folder-error", error));
        }
        let ade = Self::check(
            "script-use-ade-dir",
            t(cx, msg::DIALOG_SCRIPT_USE_ADE_DIR_LABEL, &[]),
            flag_at(&self.form.model, &["use_ade_dir"]),
            false,
            |this, on, cx| this.set(&["use_ade_dir"], Some(Json::Bool(on)), cx),
            cx,
        );
        mark("run-tab-folder", column().child(folder).child(ade)).into_any_element()
    }

    pub(super) fn mcp_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let enabled = flag_at(&self.form.model, &["mcp", "enabled"]);
        let mut out = column()
            .child(Self::check(
                "script-mcp-enabled",
                t(cx, msg::FORM_MCP_ENABLE_LABEL, &[]),
                enabled,
                false,
                |this, on, cx| this.set(&["mcp", "enabled"], Some(Json::Bool(on)), cx),
                cx,
            ))
            .child(hint(t(cx, msg::FORM_MCP_ENABLE_HINT, &[])));
        if !enabled {
            if let Some(error) = self.error_for("/mcp/enabled") {
                out = out.child(error_line("script-mcp-enabled-error", error));
            }
            return mark("run-tab-mcp", out).into_any_element();
        }
        let description = text_at(&self.form.model, &["mcp", "description"]);
        let state = self.area(
            "script-mcp-description",
            &description,
            Box::new(|this, next, cx| {
                this.set(&["mcp", "description"], Some(Json::String(next)), cx);
            }),
            window,
            cx,
        );
        let mut block = field(
            t(cx, common::FIELD_DESCRIPTION_LABEL, &[]),
            form_textarea("script-mcp-description", &state),
        )
        .child(hint(t(cx, msg::FORM_MCP_DESCRIPTION_HINT, &[])));
        if let Some(error) = self.error_for("/mcp/description") {
            block = block.child(error_line("script-mcp-description-error", error));
        }
        out = out.child(block);

        let run = text_at(&self.form.model, &["mcp", "run"]);
        let items = [
            ("prompt", t(cx, common::MCP_ASK_FIRST_LABEL, &[])),
            ("allow", t(cx, msg::FORM_MCP_ALLOW_LABEL, &[])),
        ];
        let toggle = choice(
            "script-mcp",
            &items,
            if run == "allow" { "allow" } else { "prompt" },
            |this, value, cx| this.set(&["mcp", "run"], Some(Json::String(value)), cx),
            cx,
        );
        let mut block = field(
            t(cx, msg::FORM_MCP_RUN_LABEL, &[]),
            mark("script-mcp-run", div().child(toggle)),
        );
        if let Some(error) = self.error_for("/mcp/run") {
            block = block.child(error_line("script-mcp-run-error", error));
        }
        out = out.child(block);

        let long = text_at(&self.form.model, &["mcp", "mode"]) == "long";
        let items = [
            ("short", t(cx, msg::FORM_MCP_SHORT_LABEL, &[])),
            ("long", t(cx, msg::FORM_MCP_LONG_LABEL, &[])),
        ];
        let toggle = choice(
            "script-mcp",
            &items,
            if long { "long" } else { "short" },
            |this, value, cx| this.set(&["mcp", "mode"], Some(Json::String(value)), cx),
            cx,
        );
        let mut block = field(
            t(cx, msg::FORM_MCP_MODE_LABEL, &[]),
            mark("script-mcp-mode", div().child(toggle)),
        )
        .child(hint(t(cx, msg::FORM_MCP_MODE_HINT, &[])));
        if let Some(error) = self.error_for("/mcp/mode") {
            block = block.child(error_line("script-mcp-mode-error", error));
        }
        out = out.child(block);

        let mut block = field(
            t(cx, common::FIELD_TIMEOUT_LABEL, &[]),
            self.text_line("script-mcp-timeout", &["mcp", "timeout"], window, cx),
        )
        .child(hint(t(cx, msg::SCHEDULE_TIMEOUT_RANGE_HINT, &[])));
        if let Some(error) = self.error_for("/mcp/timeout") {
            block = block.child(error_line("script-mcp-timeout-error", error));
        }
        mark("run-tab-mcp", out.child(block)).into_any_element()
    }
}
