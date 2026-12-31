//! The variables this request uses, where each comes from, and an input to add a missing one.

use gpui::SharedString;
use gpui::prelude::FluentBuilder as _;
use kira_ui::IconSize;
use kira_ui::ScrollThumbs as _;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::error_alert;
use kira_ui::controls::muted_sm_of;
use kira_ui::controls::tool_button;
use kira_ui::controls::value_button;
use kira_ui::controls::{Press, focus_for};
use kira_ui::controls::{data_of, hint_of};
use kira_ui::controls::{hint, inked};
use kira_ui::layout::row;
use kira_ui::layout::{Side, ruled_row};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::PointPopover;
use kira_ui::scale::LIST_MAX_H;
use kira_ui::scale::VARIABLE_ROW_MIN_H;
use kira_ui::style::KiraStyle as _;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Pixels, Point, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_core::view::inline_edit::applied_edit;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::reference::is_dynamic;
use kira_ui::controls::{ButtonSize, ButtonVariant, Hue, action_button, colour_chip};
use kira_ui::forms::{InlineEdit, InputSize, form_input};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{Draft, point_popover, tooltip_card, tooltip_of};
use kira_ui::tokens::colours;
use kira_wire::environments::VariableEdit;
use kira_wire::model::{Variable, VariableScope};

use super::RequestView;
use crate::environments::{report, send_edits};

const MASK: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

/// The open popover and what has been typed into it.
pub(crate) struct VarPanel {
    pub at: Point<Pixels>,
    /// Where a typed value goes: an environment id, `""` for the collection default.
    target: Option<String>,
    fix: HashMap<String, (Entity<InputState>, Rc<Subscription>)>,
    editing: Option<(String, Entity<InlineEdit>)>,
    /// The first input has had the keyboard: a later frame leaves it where the user put it.
    focused: bool,
}

impl VarPanel {
    pub(super) fn new(at: Point<Pixels>) -> Self {
        Self {
            at,
            target: None,
            fix: HashMap::new(),
            editing: None,
            focused: false,
        }
    }
}

pub(crate) struct Target {
    scope: VariableScope,
    id: String,
    name: String,
}

pub(crate) struct Row {
    name: String,
    source: &'static str,
    variable: Option<Variable>,
    overrides: bool,
}

/// What every row of the popover reads.
pub(crate) struct RowScope<'a> {
    target: &'a Target,
    environment_id: &'a str,
    collection_id: &'a str,
    collection_name: &'a str,
    environment: Option<&'a kira_wire::model::Environment>,
    readonly: bool,
}

/// The popover behind the variables button, on either request view.
pub(crate) trait VarPopover: RequestView {
    fn toggle_variables(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        *self.panel_mut() = match self.panel() {
            Some(_) => None,
            None => Some(VarPanel::new(at)),
        };
        cx.notify();
    }

    fn set_variable(&mut self, target: &Target, name: &str, value: String, cx: &mut Context<Self>) {
        let edit = VariableEdit {
            scope: target.scope.0.to_string(),
            owner_id: target.id.clone(),
            op: "set".to_owned(),
            name: name.to_owned(),
            value: Some(value),
            ..VariableEdit::default()
        };
        report(send_edits(vec![edit], cx), cx);
    }

    fn variable_rows(&self, collection_id: &str, environment_id: &str, cx: &App) -> Vec<Row> {
        let env = self.env().variables(environment_id, cx);
        let base: &[Variable] = if collection_id.is_empty() {
            &[]
        } else {
            self.env().variables(collection_id, cx)
        };
        let mut seen = HashSet::new();
        let mut rows: Vec<Row> = self
            .used_names()
            .into_iter()
            .filter(|name| !is_dynamic(name) && seen.insert(name.clone()))
            .map(|name| {
                let above = env.iter().find(|v| v.name == name);
                let below = base.iter().find(|v| v.name == name);
                let (source, variable) = match (above, below) {
                    (Some(v), _) => ("environment", Some(v.clone())),
                    (None, Some(v)) => ("collection", Some(v.clone())),
                    (None, None) => ("missing", None),
                };
                Row {
                    name,
                    source,
                    variable,
                    overrides: above.is_some() && below.is_some(),
                }
            })
            .collect();
        rows.sort_by_key(|r| r.source != "missing");
        rows
    }

    fn target_of(&self, environment_id: &str, collection_id: &str, cx: &App) -> Target {
        let picked = self
            .panel()
            .and_then(|p| p.target.clone())
            .unwrap_or_else(|| environment_id.to_owned());
        if let Some(env) = self.environments(cx).iter().find(|e| e.id == picked) {
            return Target {
                scope: VariableScope::ENVIRONMENT,
                id: env.id.clone(),
                name: env.name.clone(),
            };
        }
        Target {
            scope: VariableScope::COLLECTION,
            id: collection_id.to_owned(),
            name: self
                .collection(cx)
                .map(|c| c.name.clone())
                .unwrap_or_default(),
        }
    }

    fn target_menu(
        &self,
        collection_name: &str,
        picked: &str,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let view = cx.weak_entity();
        let option = |id: String, value: String, label: String, swatch: Option<String>| {
            let view = view.clone();
            let chosen = value.clone();
            MenuItem::Item {
                entry: Entry::plain(id, label)
                    .when(value == picked, |entry| entry.icon("check"))
                    .when_some(swatch, Entry::swatch),
                danger: false,
                shortcut: None,
                run: Rc::new(move |cx: &mut App| {
                    let chosen = chosen.clone();
                    view.update(cx, |view, cx| {
                        if let Some(panel) = view.panel_mut() {
                            panel.target = Some(chosen);
                            cx.notify();
                        }
                    })
                    .ok();
                }),
            }
        };
        let label = t(
            cx,
            studio::API_VARIABLES_REQUEST_TARGET_DEFAULT_OPTION,
            &[("name", collection_name.into())],
        );
        let mut items = vec![option(
            "target-collection".to_owned(),
            String::new(),
            label,
            None,
        )];
        items.extend(self.environments(cx).iter().map(|e| {
            option(
                format!("target-{}", e.id),
                e.id.clone(),
                e.name.clone(),
                Some(e.color.clone()),
            )
        }));
        items
    }

    fn begin_value(
        &mut self,
        name: String,
        start: String,
        target: (VariableScope, String),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = t(
            cx,
            studio::API_VARIABLES_REQUEST_FIX_ARIA,
            &[("name", name.as_str().into())],
        );
        let edited = name.clone();
        let field = applied_edit(
            ("request-var-input", label),
            &start,
            true,
            move |view: &mut Self, value, cx| {
                if let Some(panel) = view.panel_mut() {
                    panel.editing = None;
                }
                let target = Target {
                    scope: target.0.clone(),
                    id: target.1.clone(),
                    name: String::new(),
                };
                view.set_variable(&target, &edited, value, cx);
                cx.notify();
            },
            |view, _| {
                if let Some(panel) = view.panel_mut() {
                    panel.editing = None;
                }
            },
            window,
            cx,
        );
        if let Some(panel) = self.panel_mut() {
            panel.editing = Some((name, field));
        }
        cx.notify();
    }

    fn add_missing(&mut self, name: &str, target: &Target, cx: &mut Context<Self>) {
        let Some((input, _)) = self.panel().and_then(|p| p.fix.get(name)) else {
            return;
        };
        let value = input.read(cx).value().to_string();
        if value.is_empty() || target.id.is_empty() {
            return;
        }
        self.set_variable(target, name, value, cx);
        if let Some(panel) = self.panel_mut() {
            panel.fix.remove(name);
        }
        cx.notify();
    }

    fn fix_input(
        &mut self,
        name: &str,
        placeholder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<InputState>> {
        if let Some((input, _)) = self.panel()?.fix.get(name) {
            let input = input.clone();
            input.update(cx, |i, cx| i.set_placeholder(placeholder, window, cx));
            return Some(input);
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let added = name.to_owned();
        let subscription =
            cx.subscribe_in(&input, window, move |view, _, event, _, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let environment = view.display_environment(cx);
                    let collection = view.collection_id(cx);
                    let target = view.target_of(&environment, &collection, cx);
                    view.add_missing(&added, &target, cx);
                }
                _ => {}
            });
        self.panel_mut()
            .as_mut()?
            .fix
            .insert(name.to_owned(), (input.clone(), Rc::new(subscription)));
        Some(input)
    }

    fn variables_popover(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let at = self.panel()?.at;
        let collection_id = self.collection_id(cx);
        let environment_id = self.display_environment(cx);
        self.env_mut().ensure(&collection_id, cx);
        let collection_name = self
            .collection(cx)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let environment = self
            .environments(cx)
            .iter()
            .find(|e| e.id == environment_id)
            .cloned();
        let target = self.target_of(&environment_id, &collection_id, cx);
        let readonly = super::is_private(self.tab_id());
        let rows = self.variable_rows(&collection_id, &environment_id, cx);

        // One run of text with no environment, as the web's.
        let label = t(cx, studio::API_VARIABLES_REQUEST_RESOLVED_WITH_LABEL, &[]);
        let (label, chip) = match &environment {
            Some(e) => (
                label,
                Some(colour_chip(Hue::from_name(&e.color), e.name.clone())),
            ),
            None => (
                format!(
                    "{label} {}",
                    t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[])
                ),
                None,
            ),
        };
        let head = ruled_row(Side::Bottom, Space::S2, None)
            .pad_x(Space::S5)
            .pad_y(Space::S4)
            .child(div().flex_1().child(text(t(
                cx,
                studio::API_VARIABLES_REQUEST_TITLE_LABEL,
                &[],
            ))))
            .child(muted_sm_of(
                row(Space::S1).child(text(label)).children(chip),
            ));

        let mut list = div()
            .id("request-variables-rows")
            .flex()
            .flex_col()
            .max_h(px(LIST_MAX_H))
            .overflow_y_scroll()
            .pad_y(Space::S1);
        if rows.is_empty() {
            let note = t(cx, studio::API_VARIABLES_REQUEST_EMPTY_DESCRIPTION, &[]);
            list = list.child(mark(
                "request-variables-empty",
                inked(colours::FG_SUBTLE, note)
                    .pad_x(Space::S3)
                    .pad_y(Space::S2),
            ));
        }
        // A missing value leads the list: its input takes the keyboard on open, as the web's.
        // Every name reads as missing until the values have landed.
        let known = [&environment_id, &collection_id]
            .iter()
            .all(|id| id.is_empty() || self.env().loaded(id, cx));
        let first_fix = rows
            .first()
            .filter(|r| r.source == "missing" && !readonly && !target.id.is_empty())
            .map(|r| r.name.clone());
        for row in rows {
            let scope = RowScope {
                target: &target,
                environment_id: &environment_id,
                collection_id: &collection_id,
                collection_name: &collection_name,
                environment: environment.as_ref(),
                readonly,
            };
            list = list.child(self.variable_row(row, &scope, window, cx));
        }

        // The first fix input, once it is known to stay: the surface takes the focus until then.
        let first_input = first_fix.filter(|_| known).and_then(|name| {
            let (input, _) = self.panel()?.fix.get(&name)?;
            Some(input.read(cx).presentation().focus_handle().clone())
        });
        if let Some(focus) = first_input.clone()
            && let Some(panel) = self.panel_mut()
            && !panel.focused
        {
            panel.focused = true;
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
        let typed = self.panel().is_some_and(|panel| {
            panel
                .fix
                .values()
                .any(|(input, _)| !input.read(cx).value().is_empty())
        });
        let discard = cx.weak_entity();
        let dismissal = Draft::Asks {
            dirty: typed,
            on_discard: Rc::new(move |window, cx| {
                let discard = discard.clone();
                ask_discard(window, cx, move |cx| {
                    discard
                        .update(cx, |view, cx| {
                            *view.panel_mut() = None;
                            cx.notify();
                        })
                        .ok();
                });
            }),
        };

        let all = cx.weak_entity();
        let collection = collection_id.clone();
        let handle = self.window_of();
        let foot = ruled_row(Side::Top, Space::S2, None)
            .pad_x(Space::S5)
            .pad_y(Space::S3)
            .child(hint(t(cx, studio::API_VARIABLES_REQUEST_EDIT_HINT, &[])).flex_1())
            .child(
                action_button("request-variables-all")
                    .icon("variable-group")
                    .label(t(cx, studio::API_VARIABLES_REQUEST_ALL_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .shortcut(kira_core::shortcuts::chord(ShortcutId::AppEnvironments, cx))
                    .on_press(move |_, cx| {
                        all.update(cx, |view, cx| {
                            *view.panel_mut() = None;
                            cx.notify();
                        })
                        .ok();
                        let open = OpenEnvironments {
                            collection_id: Some(collection.clone()).filter(|c| !c.is_empty()),
                        };
                        Actions::run(open, handle, cx);
                    }),
            );

        let mut popover = point_popover("request-variables", at)
            .width(f32::from(Width::W120.px()))
            .align_end(true)
            .flush(true)
            .draft(dismissal)
            .toggle(self.core().popover_toggles[0].clone())
            .toggle(self.core().popover_toggles[1].clone())
            .child(head);
        if let Some(handle) = &first_input {
            popover = popover.initial_focus(handle);
        }
        let error = self.core().error.as_deref().map(str::to_owned);
        popover = error_alert("request-variables-error", error)
            .into_iter()
            .fold(popover, PointPopover::child);
        let close = cx.weak_entity();
        Some(
            popover
                .child(list.thumbs())
                .child(foot)
                .on_close(move |_, cx| {
                    close
                        .update(cx, |view, cx| {
                            *view.panel_mut() = None;
                            cx.notify();
                        })
                        .ok();
                })
                .into_any_element(),
        )
    }

    fn variable_row(
        &mut self,
        row: Row,
        scope: &RowScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let &RowScope {
            target,
            environment_id,
            collection_id,
            collection_name,
            environment,
            readonly,
        } = scope;
        let name = row.name.clone();
        let mut line = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .min_h(px(VARIABLE_ROW_MIN_H))
            .pad_x(Space::S5)
            .child(
                inked(
                    if row.variable.is_none() {
                        colours::WARN
                    } else {
                        colours::FG
                    },
                    name.clone(),
                )
                .wide(Width::W36)
                .font_data()
                .flex_none()
                .truncate(),
            );
        match &row.variable {
            None => {
                let args = [("name", target.name.as_str().into())];
                let placeholder = t(cx, common::FIELD_NEW_VARIABLE_VALUE_PLACEHOLDER, &args);
                let add_label = t(cx, studio::API_VARIABLES_REQUEST_FIX_LABEL, &args);
                let aria = t(
                    cx,
                    studio::API_VARIABLES_REQUEST_FIX_ARIA,
                    &[("name", name.as_str().into())],
                );
                let can = !readonly && !target.id.is_empty();
                if let Some(input) = self.fix_input(&name, placeholder, window, cx) {
                    let empty = input.read(cx).value().is_empty();
                    let add = cx.weak_entity();
                    let added = name.clone();
                    let menu = cx.weak_entity();
                    let collection = collection_name.to_owned();
                    let picked = match target.scope == VariableScope::COLLECTION {
                        true => String::new(),
                        false => target.id.clone(),
                    };
                    let (environment_id, collection_id) =
                        (environment_id.to_owned(), collection_id.to_owned());
                    line = line
                        .child(
                            data_of(
                                form_input("request-var-fix-input", &input)
                                    .size(InputSize::Kira)
                                    .label(aria)
                                    .disabled(!can),
                            )
                            .flex_1(),
                        )
                        .child(
                            action_button("request-var-fix-add")
                                .icon("add")
                                .label(add_label)
                                .variant(ButtonVariant::Toolbar)
                                .size(ButtonSize::Kira)
                                .disabled(!can || empty)
                                .on_press(move |_, cx| {
                                    add.update(cx, |view, cx| {
                                        let target =
                                            view.target_of(&environment_id, &collection_id, cx);
                                        view.add_missing(&added, &target, cx);
                                    })
                                    .ok();
                                }),
                        )
                        .child(
                            tool_button(
                                "request-var-fix-target",
                                "chevron-down",
                                t(cx, studio::API_VARIABLES_REQUEST_TARGET_ARIA, &[]),
                            )
                            .on_press_at(move |drawn, window, cx| {
                                let at = drawn.bottom_left();
                                let Ok(items) = menu.update(cx, |view, cx| {
                                    view.target_menu(&collection, &picked, cx)
                                }) else {
                                    return;
                                };
                                open_menu(window, at, items, cx);
                            }),
                        );
                }
            }
            Some(variable) if variable.is_secret => {
                line = line.child(
                    data_of(
                        mark("request-var-masked", div().child(text(MASK)))
                            .data("slot", "masked-value"),
                    )
                    .flex_1(),
                );
            }
            Some(variable) => {
                let editing = self
                    .panel()
                    .and_then(|p| p.editing.as_ref())
                    .filter(|(n, _)| *n == name)
                    .map(|(_, field)| field.clone());
                if let Some(field) = editing {
                    line = line.child(div().flex_1().min_w_0().child(field));
                } else {
                    let scope = if row.source == "environment" {
                        (VariableScope::ENVIRONMENT, environment_id.to_owned())
                    } else {
                        (VariableScope::COLLECTION, collection_id.to_owned())
                    };
                    let (value, begun) = (variable.value.clone(), name.clone());
                    let view = cx.weak_entity();
                    let mark_id = format!("request-var-value-{name}");
                    let focus = focus_for(&mark_id.clone().into(), window, cx);
                    let press: Press = Rc::new(move |window: &mut Window, cx: &mut App| {
                        let (begun, value) = (begun.clone(), value.clone());
                        let scope = scope.clone();
                        view.update(cx, |view, cx| {
                            view.begin_value(begun, value, scope, window, cx);
                        })
                        .ok();
                    });
                    let id = SharedString::from(mark_id.clone());
                    let value = variable.value.clone();
                    let cell = value_button(id, &focus, value, readonly, press);
                    line = line.child(mark(mark_id, cell).focus(&focus));
                }
            }
        }
        if row.variable.is_some() {
            let from_environment = row.source == "environment";
            let tip = if row.overrides {
                t(
                    cx,
                    studio::API_VARIABLES_REQUEST_OVERRIDES_TOOLTIP,
                    &[("collection", collection_name.into())],
                )
            } else if from_environment {
                t(
                    cx,
                    studio::API_VARIABLES_REQUEST_FROM_ENVIRONMENT_TOOLTIP,
                    &[("name", environment.map_or("", |e| e.name.as_str()).into())],
                )
            } else {
                t(
                    cx,
                    studio::API_VARIABLES_REQUEST_FROM_COLLECTION_TOOLTIP,
                    &[("name", collection_name.into())],
                )
            };
            let source = match environment.filter(|_| from_environment) {
                Some(e) => colour_chip(Hue::from_name(&e.color), e.name.clone()).into_any_element(),
                None => div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S1)
                    .child(kira_ui::icon("library").sized(IconSize::Xs))
                    .child(text(collection_name.to_owned()))
                    .into_any_element(),
            };
            line = line.child(
                hint_of(source)
                    .id(gpui::SharedString::from(format!(
                        "request-var-source-{name}"
                    )))
                    .flex_none()
                    .delayed_tooltip(tooltip_of(tooltip_card(tip))),
            );
        }
        mark(format!("request-var-{name}"), line)
            .data("source", row.source)
            .into_any_element()
    }
}

impl<V: RequestView> VarPopover for V {}
