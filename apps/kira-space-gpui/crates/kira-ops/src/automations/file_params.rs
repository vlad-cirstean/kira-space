//! The Parameters tab and the saved values section under the YAML.

use kira_ui::Fit;
use kira_ui::controls::{muted, muted_sm_of};
use kira_ui::layout::{column, row};
use kira_ui::scale::Space;
use kira_ui::spacer;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, IntoElement, ParentElement as _, Styled as _, Window,
};
use kira_core::text::t;
use kira_core::view::config_secrets::{
    ConfigSecrets, SecretChange, SecretList, SecretRow, SecretWrite,
};
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_ui::controls::{
    ActionButton, ButtonSize, ButtonVariant, CardVariant, action_button, badge, card, data_text,
};
use kira_ui::forms::{field_legend, form_input, secret_input, sync_placeholder};
use kira_ui::mark::mark;
use kira_wire::Json;
use kira_wire::bridge as b;
use kira_wire::scripts::SetSecretsArgs;

use super::file_dialog::FileDialog;
use super::form_parts::BoxHost as _;
use super::form_parts::error_line;
use super::run_model::{flag_at, is_smart, list_at, one_or_many, param_errors, strings, text_at};
use super::vars::param_env;
use crate::choice::choice;

/// A literal variable name, not copy.
const PARAM_VAR: &str = "$KIRA_PARAM_<NAME>";

fn text_json(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

/// One default is a string, a multiselect's always a list.
fn default_json(kind: &str, values: &[String]) -> Option<Json> {
    match values {
        [] => None,
        [one] if kind != "multiselect" => Some(text_json(one.clone())),
        many => Some(Json::Array(many.iter().cloned().map(text_json).collect())),
    }
}

/// Sets `key` of a row, removing it for `None`.
fn set_key(param: &mut Json, key: &str, value: Option<Json>) {
    let Some(map) = param.as_object_mut() else {
        return;
    };
    match value {
        Some(value) => {
            map.insert(key.to_owned(), value);
        }
        None => {
            map.remove(key);
        }
    }
}

fn options_of(param: &Json) -> Vec<String> {
    strings(list_at(param, &["options"]))
}

fn set_options(param: &mut Json, options: Vec<String>) {
    let value =
        (!options.is_empty()).then(|| Json::Array(options.into_iter().map(text_json).collect()));
    set_key(param, "options", value);
}

fn set_default(param: &mut Json, values: &[String]) {
    let kind = text_at(param, &["type"]);
    set_key(param, "default", default_json(&kind, values));
}

impl FileDialog {
    fn set_params(&mut self, rows: Vec<Json>, cx: &mut Context<Self>) {
        let value = (!rows.is_empty()).then(|| Json::Array(rows));
        self.set(&["params"], value, cx);
    }

    fn edit_param(&mut self, index: usize, change: impl FnOnce(&mut Json), cx: &mut Context<Self>) {
        let mut rows = list_at(&self.form.model, &["params"]).to_vec();
        if let Some(param) = rows.get_mut(index) {
            change(param);
            self.set_params(rows, cx);
        }
    }

    fn add_param(&mut self, cx: &mut Context<Self>) {
        let mut rows = list_at(&self.form.model, &["params"]).to_vec();
        let mut param = Json::Object(Default::default());
        set_key(&mut param, "name", Some(text_json("")));
        set_key(&mut param, "type", Some(text_json("text")));
        rows.push(param);
        self.set_params(rows, cx);
    }

    fn secret_value(&mut self, name: String, value: Option<String>, cx: &mut Context<Self>) {
        if name.is_empty() {
            return;
        }
        match value {
            Some(value) if value.is_empty() => {
                self.secrets.remove(&name);
            }
            value => {
                self.secrets.insert(name, value);
            }
        }
        cx.notify();
    }

    pub(super) fn saved_names(&self, cx: &App) -> Vec<String> {
        let id = self.view(cx).map(|v| v.id.clone()).unwrap_or_default();
        self.store
            .read(cx)
            .script(&id, cx)
            .map(|s| s.saved_secrets.clone())
            .unwrap_or_default()
    }

    fn secret_row(
        &mut self,
        index: usize,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let typed = self
            .secrets
            .get(name)
            .cloned()
            .flatten()
            .unwrap_or_default();
        let cleared = matches!(self.secrets.get(name), Some(None));
        let saved = !name.is_empty() && !cleared && self.saved_names(cx).iter().any(|n| n == name);
        let off = !self.store.read(cx).secret_storage(cx);
        let testid = format!("param-secret-value-{index}");
        let held = name.to_owned();
        let state = self.line(
            &testid,
            &typed,
            Box::new(move |this, next, cx| this.secret_value(held.clone(), Some(next), cx)),
            window,
            cx,
        );
        let shown = self.shown_secrets.iter().any(|n| n == name);
        let weak = cx.weak_entity();
        let held = name.to_owned();
        let input = secret_input(testid, &state, t(cx, common::ACTION_SHOW_LABEL, &[]))
            .visible(shown)
            .revealable(!saved || !typed.is_empty())
            .disabled(off || name.is_empty())
            .on_toggle(move |_, cx| {
                weak.update(cx, |this, cx| {
                    match this.shown_secrets.iter().position(|n| n == &held) {
                        Some(at) => {
                            this.shown_secrets.remove(at);
                        }
                        None => this.shown_secrets.push(held.clone()),
                    }
                    cx.notify();
                })
                .ok();
            });
        if !saved {
            sync_placeholder(&state, t(cx, common::UNSET_STATUS, &[]).into(), window, cx);
        }
        let mut line = row(Space::S3).child(input.font_data().fit(Fit::Grow));
        if saved {
            let weak = cx.weak_entity();
            let held = name.to_owned();
            line = line
                .child(badge(format!("param-secret-saved-{index}")).label(t(
                    cx,
                    msg::PARAMS_SECRET_VALUE_SAVED_STATUS,
                    &[],
                )))
                .child(
                    action_button(format!("param-secret-clear-{index}"))
                        .label(t(cx, common::ACTION_CLEAR_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .on_press(move |_, cx| {
                            weak.update(cx, |this, cx| this.secret_value(held.clone(), None, cx))
                                .ok();
                        }),
                );
        }
        let mut out = column(Space::S3).child(line);
        if off {
            out = out.child(mark(
                format!("param-secret-off-{index}"),
                muted(t(cx, msg::PARAMS_SECRET_VALUE_STORAGE_OFF_DESCRIPTION, &[])),
            ));
        }
        mark(format!("param-secret-field-{index}"), out).into_any_element()
    }

    fn option_rows(
        &mut self,
        index: usize,
        param: &Json,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let options = options_of(param);
        let defaults = one_or_many(param.as_object().and_then(|m| m.get("default")));
        let mut out = column(Space::S3);
        for (k, option) in options.iter().enumerate() {
            let testid = format!("param-option-{index}-{k}");
            let state = self.line(
                &testid,
                option,
                Box::new(move |this, next, cx| {
                    this.edit_param(
                        index,
                        |p| {
                            let mut options = options_of(p);
                            let Some(slot) = options.get_mut(k) else {
                                return;
                            };
                            let old = std::mem::replace(slot, next.clone());
                            let mut defaults =
                                one_or_many(p.as_object().and_then(|m| m.get("default")));
                            for d in &mut defaults {
                                if *d == old {
                                    d.clone_from(&next);
                                }
                            }
                            set_options(p, options);
                            set_default(p, &defaults);
                        },
                        cx,
                    );
                }),
                window,
                cx,
            );
            let held = option.clone();
            let default = Self::check(
                format!("param-default-option-{index}-{k}"),
                t(
                    cx,
                    msg::PARAMS_DEFAULT_ARIA,
                    &[("option", option.clone().into())],
                ),
                defaults.contains(option),
                false,
                move |this, on, cx| {
                    let held = held.clone();
                    this.edit_param(
                        index,
                        |p| {
                            let many = text_at(p, &["type"]) == "multiselect";
                            let mut d = one_or_many(p.as_object().and_then(|m| m.get("default")));
                            d.retain(|x| *x != held);
                            if on {
                                if !many {
                                    d.clear();
                                }
                                d.push(held);
                            }
                            set_default(p, &d);
                        },
                        cx,
                    );
                },
                cx,
            );
            let mut line = row(Space::S2)
                .child(default)
                .child(form_input(testid, &state).fit(Fit::Grow));
            for (suffix, glyph, label, by) in [
                ("up", "arrow-up", common::MOVE_UP_TOOLTIP, -1_isize),
                ("down", "arrow-down", common::MOVE_DOWN_TOOLTIP, 1),
                ("remove", "close", msg::PARAMS_REMOVE_OPTION_TOOLTIP, 0),
            ] {
                let weak = cx.weak_entity();
                line = line.child(
                    action_button(format!("param-option-{suffix}-{index}-{k}"))
                        .icon(glyph)
                        .label(t(cx, label, &[]))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::KiraIcon)
                        .on_press(move |_, cx| {
                            weak.update(cx, |this, cx| {
                                this.edit_param(
                                    index,
                                    |p| {
                                        let mut options = options_of(p);
                                        if by == 0 {
                                            if k < options.len() {
                                                let old = options.remove(k);
                                                let mut d = one_or_many(
                                                    p.as_object().and_then(|m| m.get("default")),
                                                );
                                                d.retain(|x| *x != old);
                                                set_default(p, &d);
                                            }
                                        } else if let Some(to) = k.checked_add_signed(by)
                                            && to < options.len()
                                        {
                                            options.swap(k, to);
                                        }
                                        set_options(p, options);
                                    },
                                    cx,
                                );
                            })
                            .ok();
                        }),
                );
            }
            out = out.child(line);
        }
        let weak = cx.weak_entity();
        out = out.child(
            action_button(format!("param-option-add-{index}"))
                .label(t(cx, msg::PARAMS_ADD_OPTION_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| {
                        this.edit_param(
                            index,
                            |p| {
                                let mut options = options_of(p);
                                options.push(String::new());
                                set_options(p, options);
                            },
                            cx,
                        );
                    })
                    .ok();
                }),
        );
        mark(format!("param-options-{index}"), out).into_any_element()
    }

    fn param_row(
        &mut self,
        index: usize,
        param: &Json,
        errors: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = text_at(param, &["name"]);
        let kind = text_at(param, &["type"]);
        let secret = flag_at(param, &["secret"]);
        let testid = format!("param-name-{index}");
        let state = self.line(
            &testid,
            &name,
            Box::new(move |this, next, cx| {
                this.edit_param(index, |p| set_key(p, "name", Some(text_json(next))), cx);
            }),
            window,
            cx,
        );
        let items = [
            ("text", t(cx, common::FIELD_TEXT_LABEL, &[])),
            ("select", t(cx, common::ACTION_SELECT_LABEL, &[])),
            ("multiselect", t(cx, msg::PARAMS_MULTISELECT_OPTION, &[])),
        ];
        let group = type_group(index, &items, &kind, cx);
        let weak = cx.weak_entity();
        sync_placeholder(
            &state,
            t(cx, common::FIELD_NAME_LABEL, &[]).into(),
            window,
            cx,
        );
        let remove = remove_button(
            format!("param-remove-{index}"),
            "close",
            t(
                cx,
                msg::PARAMS_REMOVE_TOOLTIP,
                &[("name", name.clone().into())],
            ),
        )
        .on_press(move |_, cx| {
            weak.update(cx, |this, cx| {
                let mut rows = list_at(&this.form.model, &["params"]).to_vec();
                if index < rows.len() {
                    rows.remove(index);
                    this.set_params(rows, cx);
                }
            })
            .ok();
        });
        let mut out = column(Space::S3).p(Space::S5.px()).child(
            row(Space::S3)
                .child(form_input(testid, &state).font_data().fit(Fit::Grow))
                .child(group)
                .child(remove),
        );
        if !name.is_empty() {
            let token = if is_smart(&self.form.model) {
                format!("{{{name}}}")
            } else {
                param_env(&name)
            };
            out = out.child(mark(
                format!("param-token-{index}"),
                muted_sm_of(data_text(token)),
            ));
        }
        for message in errors {
            out = out.child(error_line(format!("param-error-{index}"), message.clone()));
        }
        if kind == "text" && !secret {
            let value = one_or_many(param.as_object().and_then(|m| m.get("default")))
                .into_iter()
                .next()
                .unwrap_or_default();
            let testid = format!("param-default-{index}");
            let state = self.line(
                &testid,
                &value,
                Box::new(move |this, next, cx| {
                    let values: Vec<String> =
                        (!next.is_empty()).then_some(next).into_iter().collect();
                    this.edit_param(index, |p| set_default(p, &values), cx);
                }),
                window,
                cx,
            );
            let example = t(cx, common::STATE_DEFAULT_OPTION, &[]);
            sync_placeholder(&state, example.into(), window, cx);
            out = out.child(form_input(testid, &state));
        } else if kind == "text" {
            out = out.child(self.secret_row(index, &name, window, cx));
        } else {
            out = out.child(self.option_rows(index, param, window, cx));
        }
        let mut flags = row(Space::S6).child(Self::check(
            format!("param-required-{index}"),
            t(cx, common::REQUIRED_LABEL, &[]),
            flag_at(param, &["required"]),
            false,
            move |this, on, cx| {
                this.edit_param(
                    index,
                    |p| set_key(p, "required", on.then_some(Json::Bool(true))),
                    cx,
                );
            },
            cx,
        ));
        if kind == "text" {
            flags = flags.child(Self::check(
                format!("param-secret-{index}"),
                t(cx, common::SECRET_LABEL, &[]),
                secret,
                false,
                move |this, on, cx| {
                    this.edit_param(
                        index,
                        |p| {
                            set_key(p, "secret", on.then_some(Json::Bool(true)));
                            if on {
                                set_key(p, "default", None);
                            }
                        },
                        cx,
                    );
                },
                cx,
            ));
        }
        card(CardVariant::Section)
            .child(mark("param-row", out.child(flags)))
            .into_any_element()
    }

    pub(super) fn params_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rows = list_at(&self.form.model, &["params"]).to_vec();
        let errors = param_errors(&self.form.model, cx);
        let weak = cx.weak_entity();
        let add = action_button("param-add")
            .label(t(cx, msg::PARAMS_ADD_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| this.add_param(cx)).ok();
            });
        let words = if is_smart(&self.form.model) {
            t(
                cx,
                msg::PARAMS_SMART_HINT_DESCRIPTION,
                &[("token", "{name}".into()), ("variable", PARAM_VAR.into())],
            )
        } else {
            t(
                cx,
                msg::PARAMS_SCRIPT_HINT_DESCRIPTION,
                &[("variable", PARAM_VAR.into())],
            )
        };
        let head = row(Space::S3)
            .items_center()
            .child(field_legend(t(cx, common::FIELD_PARAMETERS_LABEL, &[])))
            .child(spacer())
            .child(add);
        let mut out = column(Space::S6).child(column(Space::S2).child(head).child(muted(words)));
        for (index, param) in rows.iter().enumerate() {
            let messages = errors.get(index).cloned().unwrap_or_default();
            out = out.child(self.param_row(index, param, &messages, window, cx));
        }
        mark("params-editor", out).into_any_element()
    }

    /// The saved values of the listed script's secret params, under the YAML.
    pub(super) fn secrets_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.view(cx)?.id.clone();
        let store = self.store.read(cx);
        let script = store.script(&id, cx)?;
        let rows: Vec<SecretRow> = script
            .params
            .iter()
            .filter(|p| p.secret)
            .map(|p| SecretRow {
                name: p.name.clone(),
                set: script.saved_secrets.contains(&p.name),
                referenced: true,
            })
            .collect();
        if rows.is_empty() {
            return None;
        }
        let available = store.secret_storage(cx);
        let list = SecretList {
            rows,
            available,
            reason: (!available)
                .then(|| t(cx, msg::PARAMS_SECRET_VALUE_STORAGE_OFF_DESCRIPTION, &[])),
        };
        let section = match &self.saved_section {
            Some(section) => section.clone(),
            None => {
                let hint = t(cx, msg::FILE_SECRETS_HINT, &[]);
                let write = secret_write(id);
                let title = t(cx, msg::FILE_SECRETS_TITLE, &[]);
                let section = cx.new(|cx| {
                    ConfigSecrets::new("run-secret", hint, write, window, cx)
                        .title(title)
                        .guard_discard()
                });
                self.saved_section = Some(section.clone());
                section
            }
        };
        section.update(cx, |s, cx| s.show(list, cx));
        Some(section.into_any_element())
    }
}

/// The type toggles carry the row in their test ids.
fn type_group(
    index: usize,
    items: &[(&'static str, String)],
    kind: &str,
    cx: &mut Context<FileDialog>,
) -> AnyElement {
    choice(
        format!("param-type-{index}"),
        items,
        kind,
        move |this, next, cx| {
            this.edit_param(
                index,
                |p| {
                    set_key(p, "type", Some(text_json(next.clone())));
                    if next == "text" {
                        set_key(p, "options", None);
                    }
                    set_key(p, "default", None);
                    set_key(p, "secret", None);
                },
                cx,
            );
        },
        cx,
    )
}

fn secret_write(id: String) -> SecretWrite {
    Rc::new(move |change, cx| {
        let (name, value) = match change {
            SecretChange::Set { name, mut value } => (name, Some(value.take())),
            SecretChange::Delete { name } => (name, None),
        };
        let args = SetSecretsArgs {
            id: id.clone(),
            values: BTreeMap::from([(name, value)]),
        };
        let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_SET_SECRETS, (args,), cx);
        Box::pin(async move {
            call.wait().await?;
            Ok(())
        })
    })
}

/// The icon button that takes a row out of its list.
pub(super) fn remove_button(id: String, icon: &'static str, label: String) -> ActionButton {
    action_button(id)
        .icon(icon)
        .label(label)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::KiraIcon)
}
