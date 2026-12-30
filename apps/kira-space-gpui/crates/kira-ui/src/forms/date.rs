//! The box that holds one date and opens a calendar on a press: gpui-component's `DatePicker`,
//! with its words recorded for the look compare.

use gpui::{App, Entity, IntoElement, RenderOnce, Styled as _, Window, px};
use gpui_base::DeferredPopover;
use gpui_component::date_picker::{DatePicker, DatePickerState};
use gpui_component::{Sizable as _, Size};

use crate::mark::painted;
use crate::overlay::popup_token;
use crate::tokens::lengths;

#[derive(IntoElement)]
pub struct DateField {
    state: Entity<DatePickerState>,
    format: &'static str,
    placeholder: &'static str,
}

/// `format` is the state's own date format.
pub fn date_field(
    state: &Entity<DatePickerState>,
    format: &'static str,
    placeholder: &'static str,
) -> DateField {
    DateField {
        state: state.clone(),
        format,
        placeholder,
    }
}

impl RenderOnce for DateField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The picker registers no popup, so the field holds its place while the calendar shows.
        let key = ("calendar-popup", self.state.entity_id());
        let token = window.use_keyed_state(key, cx, |_, _| None::<DeferredPopover>);
        let open = self.state.read(cx).is_open();
        if open != token.read(cx).is_some() {
            let held = open.then(|| popup_token(cx));
            token.update(cx, |token, _| *token = held);
        }
        painted(self.placeholder);
        if let Some(picked) = self.state.read(cx).date().format(self.format) {
            painted(&picked);
        }
        DatePicker::new(&self.state)
            .placeholder(self.placeholder)
            .with_size(Size::Small)
            .h(px(lengths::CONTROL_H_LG))
    }
}
