//! The rows the panes share: a switch with its text and reset, a labelled group with a reset, a
//! number field that blocks Save while its text is wrong, and a row of choices.

use kira_ui::column;
use kira_ui::controls::Tone;
use kira_ui::controls::field_help;
use kira_ui::controls::muted;
use kira_ui::controls::toned;
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::collections::{BTreeSet, HashMap};

use gpui::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, Context, Entity, EntityId, Global,
    IntoElement, ParentElement as _, SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::slices::SettingsDraft;
use kira_core::text::{t, toggle_items};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_ui::forms::{ToggleSize, ToggleVariant, form_switch, number_stepper, toggle_group};
use kira_ui::mark::{mark, text};
use kira_wire::agentsvc::Info;
use kira_wire::model::SettingsPatch;

use super::reset_button;

/// The fields whose text the draft cannot hold, by dialog draft. Save waits while one is listed.
#[derive(Default)]
pub(crate) struct FieldErrors(HashMap<EntityId, BTreeSet<&'static str>>);

impl Global for FieldErrors {}

impl FieldErrors {
    pub(crate) fn any(draft: &Entity<SettingsDraft>, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|all| all.0.get(&draft.entity_id()))
            .is_some_and(|keys| !keys.is_empty())
    }

    pub(crate) fn set(draft: &Entity<SettingsDraft>, key: &'static str, wrong: bool, cx: &mut App) {
        let id = draft.entity_id();
        let listed = cx
            .try_global::<Self>()
            .and_then(|all| all.0.get(&id))
            .is_some_and(|keys| keys.contains(key));
        if listed == wrong {
            return;
        }
        cx.default_global::<Self>();
        cx.update_global(|all: &mut Self, _| {
            let keys = all.0.entry(id).or_default();
            if wrong {
                keys.insert(key);
            } else {
                keys.remove(key);
            }
        });
        draft.update(cx, |_, cx| cx.notify());
    }

    pub(crate) fn clear(draft: &Entity<SettingsDraft>, cx: &mut App) {
        cx.default_global::<Self>();
        let id = draft.entity_id();
        cx.update_global(|all: &mut Self, _| {
            all.0.remove(&id);
        });
    }
}

/// The names a catalog message takes as `{agent}`, `{product}`, `{headless}` and `{command}`.
pub(crate) fn agent_names(info: Option<&Info>, cx: &App) -> [(&'static str, Arg); 4] {
    let fallback = t(cx, common::ORIGIN_AGENT_LABEL, &[]);
    let name =
        |pick: fn(&Info) -> &str| info.map_or_else(|| fallback.clone(), |i| pick(i).to_owned());
    [
        ("agent", name(|i| &i.label).into()),
        ("product", name(|i| &i.product_label).into()),
        ("headless", name(|i| &i.headless_label).into()),
        ("command", name(|i| &i.command).into()),
    ]
}

/// Writes into the dialog's pending patch.
pub(crate) fn edit(
    draft: &Entity<SettingsDraft>,
    cx: &mut App,
    change: impl FnOnce(&mut SettingsPatch),
) {
    draft.update(cx, |draft, cx| {
        change(&mut draft.patch);
        cx.notify();
    });
}

/// The change handler of a control that writes through its pane.
pub(crate) fn writer<V: 'static, A: 'static>(
    cx: &mut Context<V>,
    write: impl Fn(&mut V, A, &mut Context<V>) + 'static,
) -> impl Fn(A, &mut Window, &mut App) + 'static {
    let pane = cx.weak_entity();
    move |value, _, cx| {
        pane.update(cx, |pane, cx| write(pane, value, cx)).ok();
    }
}

/// The press of a reset button: `reset` gets the default of the settings section it writes.
pub(crate) fn resetter<V: 'static, D: 'static>(
    cx: &mut Context<V>,
    default: fn() -> D,
    reset: impl Fn(&mut V, D, &mut Context<V>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let pane = cx.weak_entity();
    move |_, cx| {
        pane.update(cx, |pane, cx| reset(pane, default(), cx)).ok();
    }
}

/// A switch with its label and description, then the button that resets it.
pub(crate) struct SwitchRow {
    pub(crate) testid: &'static str,
    pub(crate) reset_testid: String,
    pub(crate) label: String,
    pub(crate) description: Option<String>,
    pub(crate) on: bool,
    pub(crate) disabled: bool,
    pub(crate) at_default: bool,
}

impl SwitchRow {
    pub(crate) fn render(
        self,
        cx: &App,
        change: impl Fn(bool, &mut Window, &mut App) + 'static,
        reset: impl Fn(&mut Window, &mut App) + 'static,
    ) -> AnyElement {
        self.render_over(None, cx, change, reset)
    }

    /// [`SwitchRow::render`] with `below` under the label's column, indented with it.
    pub(crate) fn render_over(
        self,
        below: Option<AnyElement>,
        cx: &App,
        change: impl Fn(bool, &mut Window, &mut App) + 'static,
        reset: impl Fn(&mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let mut body = column(Space::S0)
            .flex_1()
            .min_w_0()
            .child(mark("field-label", text(self.label.clone())).data("slot", "field-label"));
        if let Some(description) = self.description {
            body = body.child(field_help(description));
        }
        if let Some(below) = below {
            body = body.child(div().flex().pad_y(Space::S2).child(below));
        }
        let pair = row(Space::S3)
            .flex_1()
            .min_w_0()
            .items_start()
            .child(
                form_switch(self.testid, self.label)
                    .checked(self.on)
                    .disabled(self.disabled)
                    .on_change(change),
            )
            .child(body);
        row(Space::S3)
            .items_start()
            .child(
                mark("field", pair)
                    .data("slot", "field")
                    .data("orientation", "horizontal"),
            )
            .child(reset_button(self.reset_testid, self.at_default, cx, reset))
            .into_any_element()
    }
}

/// The web's field set: its legend over `body`.
pub(crate) fn field_set(legend: impl IntoElement, body: gpui::Div) -> gpui::Div {
    column(Space::S0).child(legend).child(body)
}

/// A field label beside its reset button, over the control.
pub(crate) fn headed(
    label: String,
    reset_testid: &str,
    at_default: bool,
    cx: &App,
    reset: impl Fn(&mut Window, &mut App) + 'static,
    body: impl IntoElement,
) -> AnyElement {
    column(Space::S1)
        .child(
            row(Space::S0)
                .justify_between()
                .child(muted(label))
                .child(reset_button(reset_testid.to_owned(), at_default, cx, reset)),
        )
        .child(body)
        .into_any_element()
}

/// One value of several, as a row of toggles; `testid-value` names each.
pub(crate) fn choice(
    testid: &'static str,
    values: &[(&'static str, Message)],
    selected: &str,
    cx: &App,
    pick: impl Fn(&'static str, &mut App) + 'static,
) -> gpui::Div {
    let items = toggle_items(values, cx);
    let values: Vec<&'static str> = values.iter().map(|(value, _)| *value).collect();
    row(Space::S0).child(
        toggle_group(testid, items, vec![SharedString::from(selected.to_owned())])
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::KiraLg)
            .on_change(move |chosen, _, cx| {
                // Pressing the pressed one keeps it.
                if let Some(value) = chosen
                    .first()
                    .and_then(|c| values.iter().find(|v| **v == c.as_ref()))
                {
                    pick(value, cx);
                }
            }),
    )
}

/// Why a whole-number field's text cannot be saved, `None` when it can.
pub(crate) type Check = fn(Option<i64>, &App) -> Option<String>;

/// A stepper over one whole number of the draft. Text that is no number never reaches the patch.
pub(crate) struct NumberField {
    draft: Entity<SettingsDraft>,
    input: Entity<InputState>,
    testid: &'static str,
    check: Check,
    write: fn(&mut SettingsPatch, i64),
    /// The draft value the input shows.
    shown: Option<i64>,
    disabled: bool,
    /// What an emptied field writes, when it means a value.
    empty: Option<i64>,
    _subscription: Subscription,
}

impl NumberField {
    pub(crate) fn new<V: 'static>(
        draft: &Entity<SettingsDraft>,
        testid: &'static str,
        check: Check,
        write: fn(&mut SettingsPatch, i64),
        pick: fn(&mut V) -> &mut NumberField,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = input.read(cx).value();
                pick(this).typed(&typed, cx);
            }
        });
        Self {
            draft: draft.clone(),
            input,
            testid,
            check,
            write,
            shown: None,
            disabled: false,
            empty: None,
            _subscription: subscription,
        }
    }

    pub(crate) fn empty_means(mut self, value: i64) -> Self {
        self.empty = Some(value);
        self
    }

    fn parse(&self, typed: &str) -> Option<i64> {
        match typed.trim() {
            "" => self.empty,
            typed => typed.parse().ok(),
        }
    }

    fn typed(&mut self, typed: &str, cx: &mut App) {
        let number = self.parse(typed);
        FieldErrors::set(
            &self.draft,
            self.testid,
            (self.check)(number, cx).is_some(),
            cx,
        );
        if let Some(number) = number {
            self.shown = Some(number);
            edit(&self.draft, cx, |p| (self.write)(p, number));
        }
    }

    /// Puts the draft's value in the input when it came from elsewhere.
    pub(crate) fn show<V: 'static>(
        &mut self,
        value: i64,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        if self.shown == Some(value) {
            return;
        }
        self.shown = Some(value);
        self.input.update(cx, |input, cx| {
            input.set_value(value.to_string(), window, cx);
        });
        FieldErrors::set(
            &self.draft,
            self.testid,
            (self.check)(Some(value), cx).is_some(),
            cx,
        );
    }

    pub(crate) fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    /// The draft's value again, when a reset wrote it.
    pub(crate) fn reshow(&mut self) {
        self.shown = None;
    }

    pub(crate) fn error(&self, cx: &App) -> Option<String> {
        let typed = self.input.read(cx).value();
        (self.check)(self.parse(&typed), cx)
    }

    /// The stepper, then the error or `help`.
    pub(crate) fn render(&self, help: Option<String>, cx: &App) -> AnyElement {
        let error = self.error(cx);
        let mut body = column(Space::S1).child(
            number_stepper(self.testid, &self.input)
                .disabled(self.disabled)
                .invalid(error.is_some()),
        );
        match error {
            Some(error) => {
                body = body.child(mark(
                    format!("{}-error", self.testid),
                    toned(Tone::Error, error),
                ));
            }
            None => {
                if let Some(words) = help {
                    let testid = format!("{}-description", self.testid);
                    body = body.child(mark(testid, field_help(words)));
                }
            }
        }
        body.into_any_element()
    }
}

/// The message of a value outside `min..=max`, or of text that is no whole number.
pub(crate) fn range_error(
    value: Option<i64>,
    min: i64,
    max: i64,
    outside: Message,
    params: [(&'static str, Arg); 2],
    cx: &App,
) -> Option<String> {
    match value {
        None => Some(t(cx, common::ENTER_WHOLE_NUMBER_ERROR, &[])),
        Some(value) if value < min || value > max => Some(t(cx, outside, &params)),
        Some(_) => None,
    }
}
