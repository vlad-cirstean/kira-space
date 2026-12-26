//! Adding or editing one exec rule of one tool; Save writes the whole rule list.

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, WeakEntity, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::dialogs::confirm::Tone;
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::dialog_host::run_later;
use kira_core::view::dialog_host::{
    DialogHost, DialogView, discard_and_close, framed, primary_button, submits,
};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::error_alert;
use kira_ui::controls::hint as hint_line;
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleVariant, field, form_checkbox, form_input, tags_input,
    toggle_group,
};
use kira_ui::mark::mark;
use kira_ui::overlay::DialogSize;
use kira_wire::bridge::{ExecTool, SETTINGS_SERVICE_SET, SettingsSetArgs};
use kira_wire::execcmd::Action;
use kira_wire::execrules::Rule;
use kira_wire::model::{DbMcpPatch, SettingsPatch};

use super::exec::{action_items, repositories_or};
use super::exec_rules::target_ok;
use crate::file_form::failure;

const MAX_TARGETS: usize = 50;

/// The verbs or the effects of a rule: the listed ones, or any.
#[derive(Clone, Default, PartialEq)]
struct Pick {
    any: bool,
    chosen: Vec<String>,
}

impl Pick {
    fn of(values: &[String]) -> Self {
        let any = values.iter().any(|v| v == "*");
        let chosen = if any { Vec::new() } else { values.to_vec() };
        Self { any, chosen }
    }

    fn toggle(&mut self, value: &str, on: bool) {
        self.chosen.retain(|v| v != value);
        if on {
            self.chosen.push(value.to_owned());
        }
    }

    fn valid(&self) -> bool {
        self.any || !self.chosen.is_empty()
    }

    /// What the rule holds, in the tool's own order.
    fn value(&self, order: &[String]) -> Vec<String> {
        if self.any {
            return vec!["*".into()];
        }
        order
            .iter()
            .filter(|v| self.chosen.contains(v))
            .cloned()
            .collect()
    }
}

#[derive(Clone, Default, PartialEq)]
struct Draft {
    action: String,
    targets: Vec<String>,
    verbs: Pick,
    effects: Pick,
}

pub(super) struct RuleDialog {
    owner: WeakEntity<DialogHost<Self>>,
    tool: ExecTool,
    /// The rule being edited, by its place in the whole list.
    index: Option<usize>,
    /// The rule as it was opened.
    opened: Option<Rule>,
    initial: Draft,
    draft: Draft,
    input: Entity<InputState>,
    saving: AsyncAction,
    top: bool,
    _subscription: Subscription,
}

impl DialogView for RuleDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

/// The wording of a target list, per CLI; a CLI without its own falls back on its target kind.
fn target_words(tool: &ExecTool, cx: &App) -> (String, Message, Message) {
    let kind = if tool.target == "host" {
        "curl"
    } else {
        tool.binary.as_str()
    };
    let words = |label: Message, example, hint| (t(cx, label, &[]), example, hint);
    match kind {
        "docker" => words(
            studio::SETTINGS_EXEC_RULE_DOCKER_TARGETS_LABEL,
            studio::SETTINGS_EXEC_RULE_DOCKER_TARGETS_EXAMPLE,
            studio::SETTINGS_EXEC_RULE_DOCKER_TARGETS_HINT,
        ),
        "gh" => (
            repositories_or(cx),
            studio::SETTINGS_EXEC_RULE_GH_TARGETS_EXAMPLE,
            studio::SETTINGS_EXEC_RULE_GH_TARGETS_HINT,
        ),
        "git" => (
            repositories_or(cx),
            studio::SETTINGS_EXEC_RULE_GIT_TARGETS_EXAMPLE,
            studio::SETTINGS_EXEC_RULE_GIT_TARGETS_HINT,
        ),
        "curl" => words(
            studio::SETTINGS_EXEC_RULE_CURL_TARGETS_LABEL,
            studio::SETTINGS_EXEC_RULE_CURL_TARGETS_EXAMPLE,
            studio::SETTINGS_EXEC_RULE_CURL_TARGETS_HINT,
        ),
        _ => words(
            studio::SETTINGS_EXEC_RULE_KUBECTL_TARGETS_LABEL,
            studio::SETTINGS_EXEC_RULE_KUBECTL_TARGETS_EXAMPLE,
            studio::SETTINGS_EXEC_RULE_KUBECTL_TARGETS_HINT,
        ),
    }
}

impl RuleDialog {
    pub(super) fn new(
        owner: WeakEntity<DialogHost<Self>>,
        tool: ExecTool,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let rules = SettingsStore::get(cx).db_mcp.exec_rules;
        let rule = index.and_then(|at| rules.get(at));
        let initial = match rule {
            Some(rule) => Draft {
                action: rule.action.0.to_string(),
                targets: rule.targets.clone(),
                verbs: Pick::of(&rule.verbs),
                effects: Pick::of(&rule.effects),
            },
            None => Draft {
                action: "allow".into(),
                ..Draft::default()
            },
        };
        let opened = rule.cloned();
        let example = t(cx, target_words(&tool, cx).1, &[]);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(example));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.add_target(window, cx);
            }
        });
        Self {
            owner,
            tool,
            index,
            opened,
            draft: initial.clone(),
            initial,
            input,
            saving: AsyncAction::default(),
            top: true,
            _subscription: subscription,
        }
    }

    fn add_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        if !self.draft.targets.contains(&typed) {
            self.draft.targets.push(typed);
        }
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn bad_target(&self) -> Option<&String> {
        self.draft
            .targets
            .iter()
            .find(|entry| !target_ok(&self.tool, entry))
    }

    fn valid(&self) -> bool {
        (1..=MAX_TARGETS).contains(&self.draft.targets.len())
            && self.bad_target().is_none()
            && self.draft.verbs.valid()
            && self.draft.effects.valid()
    }

    /// Where the rule this dialog opened over is now: another window may have moved or removed
    /// it, and its old place then holds a different one.
    fn edited(&self, rules: &[Rule]) -> Option<usize> {
        let opened = self.opened.as_ref()?;
        if let Some(at) = self.index
            && rules.get(at) == Some(opened)
        {
            return Some(at);
        }
        rules.iter().position(|rule| rule == opened)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.valid() {
            return;
        }
        let mut rules = SettingsStore::get(cx).db_mcp.exec_rules;
        let rule = Rule {
            action: Action(self.draft.action.clone().into()),
            tool: self.tool.binary.clone(),
            verbs: self.draft.verbs.value(&self.tool.verbs),
            targets: self.draft.targets.clone(),
            effects: self.draft.effects.value(&self.tool.effects),
        };
        match self.edited(&rules) {
            Some(at) => rules[at] = rule,
            None => rules.push(rule),
        }
        let patch = SettingsPatch {
            db_mcp: Some(DbMcpPatch {
                exec_rules: Some(rules),
                ..DbMcpPatch::default()
            }),
            ..SettingsPatch::default()
        };
        let owner = self.owner.clone();
        let handle = window.window_handle();
        self.saving.run(
            cx,
            |this: &mut Self| &mut this.saving,
            move |cx| {
                let call = client::call(SETTINGS_SERVICE_SET, (SettingsSetArgs { patch },), cx);
                held(cx, call.wait(), |result, cx| {
                    if let Ok(settings) = result {
                        SettingsStore::apply(settings.clone(), cx);
                    }
                })
            },
            move |_, _, cx| {
                run_later(owner, handle, cx, |host, window, cx| host.close(window, cx));
            },
        );
    }

    fn targets(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (label, _, hint) = target_words(&self.tool, cx);
        let aria = t(cx, studio::SETTINGS_EXEC_RULE_TARGETS_ARIA, &[]);
        let input = form_input("exec-rule-target-input", &self.input)
            .label(aria)
            .unboxed()
            .font_data();
        let remove = t(cx, common::ACTION_DELETE_LABEL, &[]);
        let dialog = cx.weak_entity();
        let bad = self.bad_target();
        let tags = tags_input(
            "exec-rule-targets",
            self.draft.targets.clone(),
            input,
            remove,
        )
        .invalid(bad.is_some())
        .on_remove(move |at, _, cx| {
            dialog
                .update(cx, |this, cx| {
                    if at < this.draft.targets.len() {
                        this.draft.targets.remove(at);
                        cx.notify();
                    }
                })
                .ok();
        });
        let mut block = field(label).child(tags);
        if let Some(target) = bad {
            let target = [("target", target.clone().into())];
            let words = t(cx, studio::SETTINGS_EXEC_RULE_TARGET_INVALID_ERROR, &target);
            block = block.child(failure("exec-rule-target-error", words));
        }
        block.child(mark(
            "exec-rule-target-forms",
            hint_line(t(cx, hint, &[])).min_w_0(),
        ))
    }

    /// The check boxes of the verbs or the effects, then "any".
    fn picks(
        &self,
        kind: &'static str,
        any_label: Message,
        values: &[String],
        of: fn(&mut Draft) -> &mut Pick,
        pick: &Pick,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let check = |testid: String, label: String, checked: bool, disabled: bool| {
            form_checkbox(testid, label)
                .checked(checked)
                .disabled(disabled)
        };
        let mut row = div().flex().flex_wrap().gap_by(Space::S4);
        for value in values {
            let dialog = cx.weak_entity();
            let held = value.clone();
            let checked = pick.chosen.contains(value);
            let testid = format!("exec-rule-{kind}-{value}");
            row = row.child(check(testid, value.clone(), checked, pick.any).on_change(
                move |on, _, cx| {
                    dialog
                        .update(cx, |this, cx| {
                            of(&mut this.draft).toggle(&held, on);
                            cx.notify();
                        })
                        .ok();
                },
            ));
        }
        let dialog = cx.weak_entity();
        let any = check(
            format!("exec-rule-any-{kind}"),
            t(cx, any_label, &[]),
            pick.any,
            false,
        )
        .on_change(move |on, _, cx| {
            dialog
                .update(cx, |this, cx| {
                    of(&mut this.draft).any = on;
                    cx.notify();
                })
                .ok();
        });
        div()
            .flex()
            .flex_col()
            .gap_by(Space::S2)
            .child(row)
            .child(any)
    }
}

impl Render for RuleDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tool = [("tool", self.tool.label.clone().into())];
        let title = t(cx, studio::SETTINGS_EXEC_RULE_DIALOG_TITLE, &tool);
        let owner = self.owner.clone();
        let weak = cx.weak_entity();
        let items: Vec<ToggleItem> = action_items(cx);
        let actions = toggle_group(
            "exec-rule-action",
            items,
            vec![self.draft.action.clone().into()],
        )
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::KiraLg)
        .on_change(move |chosen, _, cx| {
            if let Some(value) = chosen.first() {
                weak.update(cx, |this, cx| {
                    this.draft.action = value.to_string();
                    cx.notify();
                })
                .ok();
            }
        });
        let verbs = self.tool.verbs.clone();
        let effects = self.tool.effects.clone();
        let (verb_pick, effect_pick) = (self.draft.verbs.clone(), self.draft.effects.clone());
        let verbs = self.picks(
            "verb",
            studio::SETTINGS_EXEC_RULE_ANY_VERB_LABEL,
            &verbs,
            |d| &mut d.verbs,
            &verb_pick,
            cx,
        );
        let effects = self.picks(
            "effect",
            studio::SETTINGS_EXEC_RULE_ANY_EFFECT_LABEL,
            &effects,
            |d| &mut d.effects,
            &effect_pick,
            cx,
        );
        let targets = self.targets(cx);
        let label = |message: Message| t(cx, message, &[]);
        let weak = cx.weak_entity();
        let mut view = framed("exec-rule-dialog", title, cx)
            .close_testid("exec-rule-close")
            .size(DialogSize::Lg)
            .top(self.top)
            .dirty(self.draft != self.initial)
            .on_close(move |window, cx| {
                owner.update(cx, |host, cx| host.close(window, cx)).ok();
            })
            .on_discard(discard_and_close(self.owner.clone()))
            .body(
                field(label(studio::SETTINGS_EXEC_RULE_ACTION_LABEL))
                    .child(div().flex().child(actions))
                    .child(mark(
                        "exec-rule-action-hint",
                        hint_line(label(studio::SETTINGS_EXEC_RULE_ACTION_HINT)).min_w_0(),
                    )),
            )
            .body(targets)
            .body(field(label(studio::SETTINGS_EXEC_RULE_VERBS_LABEL)).child(verbs))
            .body(field(label(studio::SETTINGS_EXEC_RULE_EFFECTS_LABEL)).child(effects));
        for error in error_alert("exec-rule-error", self.saving.error().map(str::to_owned)) {
            view = view.body(error);
        }
        let view = view.footer(
            primary_button(
                "exec-rule-save",
                label(studio::SETTINGS_EXEC_RULE_SAVE_LABEL),
                Tone::Primary,
            )
            .pending(self.saving.pending())
            .disabled(!self.valid())
            .on_press(move |window, cx| {
                weak.update(cx, |this, cx| this.save(window, cx)).ok();
            }),
        );
        submits(
            view,
            |this: &mut Self, window, cx| this.save(window, cx),
            cx,
        )
    }
}
