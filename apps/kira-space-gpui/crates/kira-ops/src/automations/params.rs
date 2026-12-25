//! The inputs of a script's parameters, holding their values; secrets stay masked.

use std::collections::{BTreeMap, HashMap};

use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::IndexPath;
use gpui_component::input::{InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_ui::controls::DATA_FONT;
use kira_ui::forms::{
    Listed, Pick, SelectSize, ToggleItem, form_checkbox, form_input, form_select, secret_input,
    sync_placeholder, toggle_group,
};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::scripts::Param;

struct Field {
    state: Entity<InputState>,
    visible: bool,
    _subscription: Subscription,
}

/// A long choice list: its state and the subscription that reads the pick.
type Select = (Entity<SelectState<Vec<Pick>>>, Subscription);

/// A select with more choices than this is a list, not a toggle group.
const TOGGLE_CHOICES: usize = 5;

/// A value changed.
pub(crate) struct Changed;

pub(crate) struct ParamsForm {
    params: Vec<Param>,
    /// Secret params with a saved value: left blank, the saved one is used.
    saved: Vec<String>,
    values: BTreeMap<String, Vec<String>>,
    initial: BTreeMap<String, Vec<String>>,
    fields: HashMap<String, Field>,
    selects: HashMap<String, Select>,
    disabled: bool,
}

impl EventEmitter<Changed> for ParamsForm {}

impl ParamsForm {
    /// `values` are the ones to start from.
    pub(crate) fn new(
        params: Vec<Param>,
        saved: Vec<String>,
        values: BTreeMap<String, Vec<String>>,
    ) -> Self {
        Self {
            params,
            saved,
            initial: values.clone(),
            values,
            fields: HashMap::new(),
            selects: HashMap::new(),
            disabled: false,
        }
    }

    /// Shows the values with no way to change them.
    pub(crate) fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    pub(crate) fn values(&self) -> &BTreeMap<String, Vec<String>> {
        &self.values
    }

    /// Whether the user changed a value.
    pub(crate) fn dirty(&self) -> bool {
        self.values != self.initial
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.params.is_empty()
    }

    fn set_value(&mut self, name: &str, value: Vec<String>, cx: &mut Context<Self>) {
        self.values.insert(name.to_owned(), value);
        cx.emit(Changed);
        cx.notify();
    }

    fn input(&mut self, p: &Param, window: &mut Window, cx: &mut Context<Self>) -> &Field {
        if !self.fields.contains_key(&p.name) {
            let was = self.values.get(&p.name).and_then(|v| v.first().cloned());
            let state = cx.new(|cx| InputState::new(window, cx));
            if let Some(was) = was {
                state.update(cx, |s, cx| s.set_value(was, window, cx));
            }
            let name = p.name.clone();
            let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    let value = if value.is_empty() {
                        Vec::new()
                    } else {
                        vec![value]
                    };
                    this.set_value(&name, value, cx);
                }
            });
            self.fields.insert(
                p.name.clone(),
                Field {
                    state,
                    visible: false,
                    _subscription: subscription,
                },
            );
        }
        &self.fields[&p.name]
    }

    /// The state of a select past the toggle group's size, showing the held value.
    fn select(
        &mut self,
        p: &Param,
        picks: &[Pick],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<Vec<Pick>>> {
        if let Some((state, _)) = self.selects.get(&p.name) {
            return state.clone();
        }
        let held = self.values.get(&p.name).and_then(|v| v.first());
        let at = picks
            .iter()
            .position(|pick| Some(pick.value.as_ref()) == held.map(String::as_str))
            .or_else(|| picks.iter().position(|pick| pick.value.is_empty()));
        let state =
            cx.new(|cx| SelectState::new(picks.to_vec(), at.map(IndexPath::new), window, cx));
        let name = p.name.clone();
        let subscription = cx.subscribe(
            &state,
            move |this, _, event: &SelectEvent<Vec<Pick>>, cx| {
                let SelectEvent::Confirm(value) = event;
                let value = value
                    .as_ref()
                    .filter(|v| !v.is_empty())
                    .map(ToString::to_string);
                this.set_value(&name, value.into_iter().collect(), cx);
            },
        );
        self.selects
            .insert(p.name.clone(), (state.clone(), subscription));
        state
    }

    fn param(
        &mut self,
        p: &Param,
        saved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = p.name.clone();
        let current = self.values.get(&name).cloned().unwrap_or_default();
        let input_id = format!("run-param-input-{name}");
        let control = match p.r#type.as_str() {
            "text" if p.secret => {
                let field = self.input(p, window, cx);
                let (state, visible) = (field.state.clone(), field.visible);
                let toggle = cx.weak_entity();
                let key = name.clone();
                let input = secret_input(input_id, &state, t(cx, common::ACTION_SHOW_LABEL, &[]))
                    .visible(visible)
                    .disabled(self.disabled)
                    // Nothing can fetch a saved value.
                    .revealable(!saved || !current.is_empty())
                    .on_toggle(move |_, cx| {
                        toggle
                            .update(cx, |this, cx| {
                                if let Some(field) = this.fields.get_mut(&key) {
                                    field.visible = !field.visible;
                                }
                                cx.notify();
                            })
                            .ok();
                    });
                if saved {
                    let words = t(cx, msg::RUN_SECRET_SAVED_PLACEHOLDER, &[]);
                    sync_placeholder(&state, words.into(), window, cx);
                }
                input.into_any_element()
            }
            "text" => {
                let state = self.input(p, window, cx).state.clone();
                form_input(input_id, &state)
                    .disabled(self.disabled)
                    .into_any_element()
            }
            "select" if p.options.len() > TOGGLE_CHOICES => {
                let none: SharedString = t(cx, common::STATE_NONE_OPTION, &[]).into();
                let picks: Vec<Pick> = (!p.required)
                    .then(|| (SharedString::default(), none))
                    .into_iter()
                    .chain(
                        p.options
                            .iter()
                            .map(|o| (o.clone().into(), o.clone().into())),
                    )
                    .map(|(value, label)| Pick {
                        value,
                        label,
                        disabled: false,
                    })
                    .collect();
                let state = self.select(p, &picks, window, cx);
                let listed = Listed {
                    picks: &picks,
                    picked: state.read(cx).selected_index(cx).map(|at| at.row),
                    ..Listed::default()
                };
                let (label, size) = (p.name.clone(), SelectSize::Kira);
                form_select(input_id, &state, label, size, false, self.disabled, listed)
                    .into_any_element()
            }
            "select" => {
                let none = t(cx, common::STATE_NONE_OPTION, &[]);
                let options = (!p.required)
                    .then(String::new)
                    .into_iter()
                    .chain(p.options.iter().cloned());
                let items: Vec<ToggleItem> = options
                    .map(|o| ToggleItem {
                        label: if o.is_empty() {
                            none.clone().into()
                        } else {
                            o.clone().into()
                        },
                        value: o.into(),
                        icon: None,
                    })
                    .collect();
                let selected = current.first().cloned().unwrap_or_default();
                let pick = cx.weak_entity();
                let key = name.clone();
                let off: Vec<SharedString> = items
                    .iter()
                    .filter(|_| self.disabled)
                    .map(|item| item.value.clone())
                    .collect();
                let group = toggle_group(
                    format!("run-param-option-{name}"),
                    items,
                    vec![selected.into()],
                )
                .disabled_values(off)
                .on_change(move |chosen: Vec<SharedString>, _, cx| {
                    // A press on the chosen one keeps it.
                    let Some(chosen) = chosen.first() else {
                        return;
                    };
                    let value = (!chosen.is_empty()).then(|| chosen.to_string());
                    pick.update(cx, |this, cx| {
                        this.set_value(&key, value.into_iter().collect(), cx);
                    })
                    .ok();
                });
                mark(input_id, div().child(group))
                    .data("slot", "secondary-tabs")
                    .into_any_element()
            }
            _ => {
                let mut column = div().flex().flex_col().gap(px(lengths::S_1));
                for option in &p.options {
                    let on = current.contains(option);
                    let pick = cx.weak_entity();
                    let (key, value, options) = (name.clone(), option.clone(), p.options.clone());
                    column = column.child(
                        form_checkbox(format!("run-param-option-{name}-{option}"), option.clone())
                            .checked(on)
                            .disabled(self.disabled)
                            .on_change(move |checked, _, cx| {
                                pick.update(cx, |this, cx| {
                                    let now = this.values.get(&key).cloned().unwrap_or_default();
                                    let next = options
                                        .iter()
                                        .filter(|o| {
                                            if **o == value {
                                                checked
                                            } else {
                                                now.contains(o)
                                            }
                                        })
                                        .cloned()
                                        .collect();
                                    this.set_value(&key, next, cx);
                                })
                                .ok();
                            }),
                    );
                }
                mark(input_id, column).into_any_element()
            }
        };
        let label = if p.required && !saved {
            format!("{name} *")
        } else {
            name.clone()
        };
        mark(
            format!("run-param-{name}"),
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(
                    mark(
                        "run-param-label",
                        div()
                            .font_family(DATA_FONT)
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(px(14.0))
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(label)),
                    )
                    .font_data(),
                )
                .child(control),
        )
        .into_any_element()
    }
}

impl Render for ParamsForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut out = div().flex().flex_col().gap(px(lengths::S_3));
        for p in self.params.clone() {
            let saved = p.secret && self.saved.contains(&p.name);
            out = out.child(self.param(&p, saved, window, cx));
        }
        mark("run-params", out)
    }
}
