//! The Run script a repo file leaf names: the picker, what would refuse it at run time, and its
//! parameters.

use std::borrow::Cow;
use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::IndexPath;
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::scripts::CustomScripts;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{Listed, Pick, SelectSize, form_select};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;
use kira_wire::Json;
use kira_wire::scripts::{CustomScript, Param};

use super::RepoFile;
use crate::automations::{Changed, ParamsForm, error_line, hint, one_or_many};

/// Where a picked script runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Worktree,
    Repo,
    Service,
}

/// The reference a leaf holds, and where a change of it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Prepare,
    Env(usize),
    Service(usize),
}

/// A picker row: value, label and whether it cannot be picked.
type Item = (SharedString, SharedString, bool);

/// The script list as every picker of the form reads it.
#[derive(Default)]
pub(super) struct Choices {
    scripts: Vec<CustomScript>,
    /// "None", then the runnable scripts.
    items: Vec<Item>,
    picks: Vec<Pick>,
    groups: Vec<SharedString>,
}

impl Choices {
    pub(super) fn read(cx: &App) -> Self {
        let scripts: Vec<CustomScript> = Shared::<CustomScripts>::try_get(cx)
            .map_or_else(Vec::new, |s| s.read(cx).scripts().to_vec());
        let (ordered, groups) = grouped(&scripts);
        let none = SharedString::from(t(cx, common::STATE_NONE_OPTION, &[]));
        let items: Vec<Item> = std::iter::once((SharedString::default(), none, false))
            .chain(
                ordered
                    .iter()
                    .map(|s| (s.name.clone().into(), s.name.clone().into(), false)),
            )
            .collect();
        Self {
            picks: picks_of(&items),
            items,
            groups: groups.into_iter().map(Into::into).collect(),
            scripts,
        }
    }
}

pub(super) struct Picker {
    state: Entity<SelectState<Vec<Pick>>>,
    items: Vec<Item>,
    picked: SharedString,
    _subscription: Subscription,
}

pub(super) struct Params {
    form: Entity<ParamsForm>,
    script: String,
    shape: Vec<Param>,
    _subscription: Subscription,
}

fn normal(scripts: &[CustomScript]) -> impl Iterator<Item = &CustomScript> {
    scripts.iter().filter(|s| s.kind == "script")
}

/// Ungrouped scripts first, then one group per collection in first-seen order.
fn grouped(scripts: &[CustomScript]) -> (Vec<&CustomScript>, Vec<String>) {
    let mut out: Vec<&CustomScript> = normal(scripts)
        .filter(|s| s.collection.is_empty())
        .collect();
    let mut groups: Vec<String> = Vec::new();
    for s in normal(scripts).filter(|s| !s.collection.is_empty()) {
        if !groups.contains(&s.collection) {
            groups.push(s.collection.clone());
        }
    }
    for group in &groups {
        out.extend(normal(scripts).filter(|s| &s.collection == group));
    }
    (out, groups)
}

/// The script a name runs, or why a run would refuse it.
enum Status<'a> {
    Ok {
        script: &'a CustomScript,
        unknown: Vec<String>,
        secret_given: Vec<String>,
    },
    Smart,
    Missing,
    Duplicate(usize),
}

/// Mirrors the run-time refusals, so they show before a run fails.
fn status<'a>(scripts: &'a [CustomScript], name: &str, given: &[String]) -> Status<'a> {
    let named: Vec<&CustomScript> = scripts.iter().filter(|s| s.name == name).collect();
    let runnable: Vec<&CustomScript> = named
        .iter()
        .copied()
        .filter(|s| s.kind == "script")
        .collect();
    match runnable.as_slice() {
        [script] => Status::Ok {
            script,
            unknown: given
                .iter()
                .filter(|n| !script.params.iter().any(|p| &&p.name == n))
                .cloned()
                .collect(),
            secret_given: given
                .iter()
                .filter(|n| script.params.iter().any(|p| &&p.name == n && p.secret))
                .cloned()
                .collect(),
        },
        [] if named.is_empty() => Status::Missing,
        [] => Status::Smart,
        many => Status::Duplicate(many.len()),
    }
}

fn param_values(reference: Option<&Json>) -> BTreeMap<String, Vec<String>> {
    reference
        .and_then(|r| r.get("params"))
        .and_then(Json::as_object)
        .map(|map| {
            map.iter()
                .map(|(k, v)| (k.clone(), one_or_many(Some(v))))
                .collect()
        })
        .unwrap_or_default()
}

/// `{script, params?}`: the non-secret params holding a value, one value as a string.
fn reference_of(script: &str, params: &[Param], values: &BTreeMap<String, Vec<String>>) -> Json {
    let mut out = serde_json::Map::new();
    for p in params.iter().filter(|p| !p.secret) {
        let held: Vec<&String> = values
            .get(&p.name)
            .map(|v| v.iter().filter(|x| !x.is_empty()).collect())
            .unwrap_or_default();
        match held.as_slice() {
            [] => {}
            [one] => {
                out.insert(p.name.clone(), Json::from(one.as_str()));
            }
            many => {
                out.insert(
                    p.name.clone(),
                    Json::Array(many.iter().map(|v| Json::from(v.as_str())).collect()),
                );
            }
        }
    }
    let mut reference = serde_json::Map::new();
    reference.insert("script".into(), Json::from(script));
    if !out.is_empty() {
        reference.insert("params".into(), Json::Object(out));
    }
    Json::Object(reference)
}

impl RepoFile {
    fn picker(
        &mut self,
        testid: &str,
        target: Target,
        items: &[Item],
        picked: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SelectState<Vec<Pick>>> {
        let key = format!("{testid}:{}", row_of(target));
        let held = self.pickers.entry(key).or_insert_with(|| {
            let state = cx.new(|cx| SelectState::new(Vec::<Pick>::new(), None, window, cx));
            let subscription = cx.subscribe(
                &state,
                move |this: &mut Self, _, event: &SelectEvent<Vec<Pick>>, cx| {
                    let SelectEvent::Confirm(value) = event;
                    if let Some(value) = value {
                        let script = value.to_string();
                        let next = (!script.is_empty())
                            .then(|| reference_of(&script, &[], &BTreeMap::new()));
                        this.set_reference(target, next, cx);
                    }
                },
            );
            Picker {
                state,
                items: Vec::new(),
                picked: SharedString::default(),
                _subscription: subscription,
            }
        });
        if held.items != items || held.picked != picked {
            let picks = picks_of(items);
            let at = items.iter().position(|(value, ..)| *value == picked);
            held.state.update(cx, |state, cx| {
                state.set_items(picks, window, cx);
                state.set_selected_index(at.map(|at| IndexPath::default().row(at)), window, cx);
            });
            held.items = items.to_vec();
            held.picked = picked;
        }
        held.state.clone()
    }

    /// The parameter inputs of `script`, showing what the reference holds.
    fn params(
        &mut self,
        testid: &str,
        target: Target,
        script: &CustomScript,
        reference: &Json,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ParamsForm> {
        let key = format!("{testid}:{}", row_of(target));
        let plain: Vec<Param> = script
            .params
            .iter()
            .filter(|p| !p.secret)
            .cloned()
            .collect();
        let values = param_values(Some(reference));
        let fresh = self.params.get(&key).is_none_or(|held| {
            let shown = held.form.read(cx).values();
            held.script != script.name
                || held.shape != plain
                || reference_of(&script.name, &plain, shown)
                    != reference_of(&script.name, &plain, &values)
        });
        if fresh {
            let form = cx.new(|_| ParamsForm::new(plain.clone(), Vec::new(), values));
            let subscription = cx.subscribe_in(
                &form,
                window,
                move |this: &mut Self, form, _: &Changed, _, cx| {
                    let Some((name, shape)) = this
                        .params
                        .values()
                        .find(|p| p.form == *form)
                        .map(|p| (p.script.clone(), p.shape.clone()))
                    else {
                        return;
                    };
                    let next = reference_of(&name, &shape, form.read(cx).values());
                    this.set_reference(target, Some(next), cx);
                },
            );
            self.params.insert(
                key.clone(),
                Params {
                    form,
                    script: script.name.clone(),
                    shape: plain,
                    _subscription: subscription,
                },
            );
        }
        self.params[&key].form.clone()
    }

    /// Picks the Run script of `target`; status lines never block Save.
    pub(super) fn script_ref(
        &mut self,
        testid: &'static str,
        target: Target,
        place: Place,
        reference: Option<&Json>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = self.choices.clone();
        let named = reference
            .and_then(|r| r.get("script"))
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        // The first item is "None".
        if choices.items.len() == 1 && reference.is_none() {
            return mark(
                format!("{testid}-run-empty"),
                div().child(hint(t(cx, space::REPO_CONFIG_SCRIPT_REF_EMPTY, &[]))),
            )
            .into_any_element();
        }
        let mut items = Cow::Borrowed(choices.items.as_slice());
        let mut picks = Cow::Borrowed(choices.picks.as_slice());
        if !named.is_empty() && !items.iter().skip(1).any(|(value, ..)| *value == named) {
            items
                .to_mut()
                .insert(1, (named.clone().into(), named.clone().into(), true));
            picks = Cow::Owned(picks_of(&items));
        }
        let picked = SharedString::from(named.clone());
        let at = items.iter().position(|(value, ..)| *value == picked);
        let state = self.picker(testid, target, &items, picked, window, cx);
        let label = t(cx, space::REPO_CONFIG_SCRIPT_REF_SCRIPT_LABEL, &[]);
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(text(label.clone()))
            .child(form_select(
                format!("{testid}-run-script"),
                &state,
                label,
                SelectSize::KiraLg,
                false,
                self.disabled(),
                Listed {
                    picks: &picks,
                    picked: at,
                    groups: &choices.groups,
                    ..Listed::default()
                },
            ));
        let Some(reference) = reference else {
            return column.into_any_element();
        };
        let given: Vec<String> = param_values(Some(reference)).into_keys().collect();
        let error = |words: String| error_line(format!("{testid}-run-error"), words);
        match status(&choices.scripts, &named, &given) {
            Status::Smart => {
                column = column.child(error(t(
                    cx,
                    space::REPO_CONFIG_SCRIPT_REF_SMART_ERROR,
                    &[("script", named.clone().into())],
                )));
            }
            Status::Missing => {
                column = column.child(error(t(
                    cx,
                    space::REPO_CONFIG_SCRIPT_REF_MISSING_ERROR,
                    &[("script", named.clone().into())],
                )));
            }
            Status::Duplicate(count) => {
                column = column.child(error(t(
                    cx,
                    space::REPO_CONFIG_SCRIPT_REF_DUPLICATE_ERROR,
                    &[
                        ("count", i64::try_from(count).unwrap_or(i64::MAX).into()),
                        ("script", named.clone().into()),
                    ],
                )));
            }
            Status::Ok {
                script,
                unknown,
                secret_given,
            } => {
                if !unknown.is_empty() {
                    column = column.child(error(t(
                        cx,
                        space::REPO_CONFIG_SCRIPT_REF_UNKNOWN_PARAMS_ERROR,
                        &[
                            ("script", named.clone().into()),
                            ("names", unknown.join(", ").into()),
                        ],
                    )));
                }
                if !secret_given.is_empty() {
                    column = column.child(error(t(
                        cx,
                        space::REPO_CONFIG_SCRIPT_REF_SECRET_GIVEN_ERROR,
                        &[("names", secret_given.join(", ").into())],
                    )));
                }
                if !unknown.is_empty() || !secret_given.is_empty() {
                    let weak = cx.weak_entity();
                    let next = reference_of(&named, &script.params, &param_values(Some(reference)));
                    column = column.child(
                        div().flex().child(
                            action_button(format!("{testid}-run-unknown-remove"))
                                .label(t(cx, common::ACTION_REMOVE_LABEL, &[]))
                                .variant(ButtonVariant::Link)
                                .size(ButtonSize::Inline)
                                .disabled(self.disabled())
                                .on_press(move |_, cx| {
                                    let next = next.clone();
                                    weak.update(cx, |this, cx| {
                                        this.set_reference(target, Some(next), cx);
                                    })
                                    .ok();
                                }),
                        ),
                    );
                }
                if script.params.iter().any(|p| !p.secret) {
                    let form = self.params(testid, target, script, reference, window, cx);
                    let disabled = self.disabled();
                    form.update(cx, |form, cx| form.set_disabled(disabled, cx));
                    column = column.child(mark(
                        format!("{testid}-run-params"),
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(lengths::S_1))
                            .child(form)
                            .child(hint(t(
                                cx,
                                space::REPO_CONFIG_SCRIPT_REF_DEFAULTS_HINT,
                                &[],
                            ))),
                    ));
                }
                column = column.children(secret_hint(testid, script, cx)).child(mark(
                    format!("{testid}-run-dir"),
                    div().child(hint(dir_hint(place, script, cx))),
                ));
            }
        }
        column.into_any_element()
    }
}

fn row_of(target: Target) -> usize {
    match target {
        Target::Prepare => 0,
        Target::Env(row) | Target::Service(row) => row,
    }
}

fn secret_hint(
    testid: &str,
    script: &CustomScript,
    cx: &mut Context<RepoFile>,
) -> Option<AnyElement> {
    let secrets: Vec<&Param> = script.params.iter().filter(|p| p.secret).collect();
    if secrets.is_empty() {
        return None;
    }
    let names = |list: &[&Param]| {
        list.iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut words = t(
        cx,
        space::REPO_CONFIG_SCRIPT_REF_SECRET_PARAMS_HINT,
        &[("names", names(&secrets).into())],
    );
    let unsaved: Vec<&Param> = secrets
        .iter()
        .copied()
        .filter(|p| p.required && !script.saved_secrets.contains(&p.name))
        .collect();
    if !unsaved.is_empty() {
        words.push(' ');
        words.push_str(&t(
            cx,
            space::REPO_CONFIG_SCRIPT_REF_SECRET_UNSAVED_HINT,
            &[("names", names(&unsaved).into())],
        ));
    }
    Some(mark(format!("{testid}-run-secret"), div().child(hint(words))).into_any_element())
}

fn dir_hint(place: Place, script: &CustomScript, cx: &mut Context<RepoFile>) -> String {
    let key = match (place, script.use_ade_dir) {
        (Place::Service, true) => space::REPO_CONFIG_SCRIPT_REF_DIR_SERVICE_HINT,
        (Place::Service, false) => space::REPO_CONFIG_SCRIPT_REF_DIR_SERVICE_OWN_HINT,
        (_, false) => {
            return t(
                cx,
                space::REPO_CONFIG_SCRIPT_REF_DIR_OWN_HINT,
                &[("variable", "KIRA_WORKTREE_PATH".into())],
            );
        }
        (Place::Worktree, true) => space::REPO_CONFIG_SCRIPT_REF_DIR_WORKTREE_HINT,
        (Place::Repo, true) => space::REPO_CONFIG_SCRIPT_REF_DIR_REPO_HINT,
    };
    t(cx, key, &[])
}

fn picks_of(items: &[Item]) -> Vec<Pick> {
    items
        .iter()
        .map(|(value, label, disabled)| Pick {
            value: value.clone(),
            label: label.clone(),
            disabled: *disabled,
        })
        .collect()
}
