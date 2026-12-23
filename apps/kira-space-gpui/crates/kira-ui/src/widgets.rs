//! Widgets of `gpui-component` with their mark. One field drives the widget and what a spec reads.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Entity, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Window, div,
};
use gpui_component::Disableable as _;
use gpui_component::input::{Input, InputState};

use crate::mark::{Widget, mark, text};
use crate::overlay::TooltipCard;
use crate::overlay::tooltip::tooltip_of;

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    testid: SharedString,
    label: SharedString,
    disabled: bool,
    data: Vec<(SharedString, SharedString)>,
    on_click: Option<OnClick>,
    tip: Option<TooltipCard>,
}

/// A button whose test id is also its element id.
pub fn button(testid: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    Button {
        testid: testid.into(),
        label: label.into(),
        disabled: false,
        data: Vec::new(),
        on_click: None,
        tip: None,
    }
}

impl Button {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn data(mut self, name: &str, value: impl Into<SharedString>) -> Self {
        self.data.push((name.to_owned().into(), value.into()));
        self
    }

    /// The card shown when the pointer rests on the button.
    #[must_use]
    pub fn tooltip(mut self, card: TooltipCard) -> Self {
        self.tip = Some(card);
        self
    }

    #[must_use]
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state(self.testid.clone(), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let mut button = gpui_component::button::Button::new(self.testid.clone())
            .child(text(self.label.clone()))
            .disabled(self.disabled)
            .track_focus(&focus);
        if let Some(on_click) = self.on_click {
            let focus = focus.clone();
            // A click focuses the button, so what it opens can hand the focus back.
            button = button.on_click(move |event, window, cx| {
                window.focus(&focus, cx);
                on_click(event, window, cx);
            });
        }
        let tip_id = SharedString::from(format!("{}-tip", self.testid));
        let mut marked = mark(self.testid, button).focus(&focus).widget(Widget {
            disabled: self.disabled,
            role: Some(Role::Button),
            label: Some(self.label),
            ..Widget::default()
        });
        for (name, value) in self.data {
            marked = marked.data(&name, value);
        }
        div()
            .id(tip_id)
            .when_some(self.tip, |el, card| el.tooltip(tooltip_of(card)))
            .child(marked)
    }
}

#[derive(IntoElement)]
pub struct TextInput {
    testid: SharedString,
    state: Entity<InputState>,
    label: Option<SharedString>,
    disabled: bool,
}

pub fn text_input(testid: impl Into<SharedString>, state: &Entity<InputState>) -> TextInput {
    TextInput {
        testid: testid.into(),
        state: state.clone(),
        label: None,
        disabled: false,
    }
}

impl TextInput {
    /// The name a spec finds the input by.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for TextInput {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state.read(cx);
        let presentation = state.presentation();
        let widget = Widget {
            disabled: self.disabled,
            role: Some(Role::TextInput),
            label: self.label,
            value: Some(state.value()),
            placeholder: Some(presentation.placeholder().clone()).filter(|text| !text.is_empty()),
            checked: None,
            level: None,
        };
        let focus = presentation.focus_handle().clone();
        mark(self.testid, Input::new(&self.state).disabled(self.disabled))
            .focus(&focus)
            .widget(widget)
    }
}
