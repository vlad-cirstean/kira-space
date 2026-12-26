//! The rows the panes share: a switch with its text and reset, a labelled group with a reset, a
//! number field that blocks Save while its text is wrong, and a row of choices.

use crate::field_error;
use kira_core::view::choice::framed_pick;
use kira_ui::column;
use kira_ui::controls::field_help;
use kira_ui::controls::muted_label;
use kira_ui::row;
use kira_ui::scale::{Space, Width};
use kira_ui::style::KiraStyle as _;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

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
use kira_ui::forms::{field, form_switch, number_stepper};
use kira_ui::mark::mark;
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

/// One on/off setting: its words, its leaf and how it writes. `S` is the section `get` reads.
#[derive(Clone, Copy)]
pub(crate) struct Switch<S> {
    pub(crate) testid: &'static str,
    pub(crate) reset_testid: &'static str,
    pub(crate) label: Message,
    pub(crate) description: Option<Message>,
    pub(crate) get: fn(&S) -> bool,
    pub(crate) set: fn(&mut SettingsPatch, bool),
}

/// What one drawing of a [`Switch`] adds to its words.
#[derive(Default)]
pub(crate) struct SwitchLook<'a> {
    /// The placeholders of the label and the description.
    pub(crate) params: &'a [(&'a str, Arg)],
    pub(crate) disabled: bool,
    /// Under the label's column, indented with it.
    pub(crate) below: Option<AnyElement>,
}

impl<S> Switch<S> {
    /// The switch with its label and description, then the button that resets it.
    pub(crate) fn render(
        &self,
        draft: &Entity<SettingsDraft>,
        current: &S,
        default: &S,
        look: SwitchLook<'_>,
        cx: &App,
    ) -> AnyElement {
        let (on, initial, set) = ((self.get)(current), (self.get)(default), self.set);
        let writes = |draft: Entity<SettingsDraft>| {
            move |on: bool, cx: &mut App| edit(&draft, cx, |p| set(p, on))
        };
        let change = writes(draft.clone());
        let back = writes(draft.clone());
        let label = t(cx, self.label, look.params);
        let mut body = column(Space::S1)
            .flex_1()
            .min_w_0()
            .child(mark("field-label", muted_label(label.clone())).data("slot", "field-label"));
        if let Some(description) = self.description {
            body = body.child(field_help(t(cx, description, look.params)));
        }
        if let Some(below) = look.below {
            body = body.child(div().flex().pad_y(Space::S2).child(below));
        }
        let pair = row(Space::S3)
            .flex_1()
            .min_w_0()
            .items_start()
            .child(
                form_switch(self.testid, label)
                    .checked(on)
                    .disabled(look.disabled)
                    .on_change(move |on, _, cx| change(on, cx)),
            )
            .child(body);
        row(Space::S3)
            .items_start()
            .child(
                mark("field", pair)
                    .data("slot", "field")
                    .data("orientation", "horizontal"),
            )
            .child(reset_button(
                self.reset_testid.to_owned(),
                on == initial,
                cx,
                move |_, cx| back(initial, cx),
            ))
            .into_any_element()
    }
}

/// The web's field set: its legend over `body`.
pub(crate) fn field_set(legend: impl IntoElement, body: gpui::Div) -> gpui::Div {
    column(Space::S0).child(legend).child(body)
}

/// A `field` whose label row ends in the reset button.
pub(crate) fn headed(
    label: String,
    reset_testid: &str,
    at_default: bool,
    cx: &App,
    reset: impl Fn(&mut Window, &mut App) + 'static,
    body: impl IntoElement,
) -> AnyElement {
    field(label)
        .action(reset_button(reset_testid.to_owned(), at_default, cx, reset))
        .child(body.into_any_element())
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
    row(Space::S0).child(framed_pick(
        testid,
        items,
        selected.to_owned(),
        move |chosen, _, cx| {
            if let Some(value) = values.iter().find(|v| chosen == **v) {
                pick(value, cx);
            }
        },
    ))
}

/// A stepper over one whole number of the draft. Text that is no number never reaches the patch.
pub(crate) struct NumberField {
    draft: Entity<SettingsDraft>,
    input: Entity<InputState>,
    testid: &'static str,
    range: (i64, i64),
    /// The message of a number outside `range`, which takes `min` and `max`.
    outside: Message,
    /// Draws the input again, when a reset wrote the draft.
    reshow: Rc<dyn Fn(&mut App)>,
    width: Option<Width>,
    write: fn(&mut SettingsPatch, i64),
    /// The draft value the input shows.
    shown: Option<i64>,
    disabled: bool,
    /// What an emptied field writes, when it means a value.
    empty: Option<i64>,
    _subscription: Subscription,
}

impl NumberField {
    pub(crate) fn ranged<V: 'static>(
        draft: &Entity<SettingsDraft>,
        testid: &'static str,
        // The bounds, and the message of a number outside them, which takes `min` and `max`.
        (range, outside): ((i64, i64), Message),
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
        let pane = cx.weak_entity();
        let reshow = Rc::new(move |cx: &mut App| {
            pane.update(cx, |pane, cx| {
                pick(pane).shown = None;
                cx.notify();
            })
            .ok();
        });
        Self {
            draft: draft.clone(),
            input,
            testid,
            range,
            outside,
            reshow,
            width: None,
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

    /// The stepper takes `width` instead of the row.
    pub(crate) fn width(mut self, width: Width) -> Self {
        self.width = Some(width);
        self
    }

    /// Why `value` cannot be saved; `None` is text that is no whole number. What an emptied
    /// field means is always allowed.
    fn check(&self, value: Option<i64>, cx: &App) -> Option<String> {
        if value.is_some() && value == self.empty {
            return None;
        }
        let (min, max) = self.range;
        let params = [("min", min.into()), ("max", max.into())];
        range_error(value, (min, max), self.outside, &params, cx)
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
            self.check(number, cx).is_some(),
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
            self.check(Some(value), cx).is_some(),
            cx,
        );
    }

    pub(crate) fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    pub(crate) fn error(&self, cx: &App) -> Option<String> {
        let typed = self.input.read(cx).value();
        self.check(self.parse(&typed), cx)
    }

    /// The stepper under its `label`, with the button that writes `default` back.
    pub(crate) fn headed(
        &self,
        label: String,
        reset_testid: &str,
        (current, default): (i64, i64),
        help: Option<String>,
        cx: &App,
    ) -> AnyElement {
        let (draft, write, reshow) = (self.draft.clone(), self.write, self.reshow.clone());
        let reset = move |_: &mut Window, cx: &mut App| {
            reshow(cx);
            edit(&draft, cx, |p| write(p, default));
        };
        let stepper = self.render(label.clone(), help, cx);
        let body = match self.width {
            Some(width) => div().wide(width).child(stepper).into_any_element(),
            None => stepper,
        };
        headed(label, reset_testid, current == default, cx, reset, body)
    }

    /// The stepper, then the error or `help`. `label` names the input to a screen reader, as the
    /// web's `FieldLabel` does.
    fn render(&self, label: impl Into<SharedString>, help: Option<String>, cx: &App) -> AnyElement {
        let error = self.error(cx);
        let mut body = column(Space::S2).child(
            number_stepper(self.testid, &self.input)
                .label(label)
                .disabled(self.disabled)
                .invalid(error.is_some()),
        );
        match error {
            Some(error) => {
                body = body.child(field_error(format!("{}-error", self.testid), error));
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
    (min, max): (i64, i64),
    outside: Message,
    params: &[(&str, Arg)],
    cx: &App,
) -> Option<String> {
    match value {
        None => Some(t(cx, common::ENTER_WHOLE_NUMBER_ERROR, &[])),
        Some(value) if value < min || value > max => Some(t(cx, outside, params)),
        Some(_) => None,
    }
}
