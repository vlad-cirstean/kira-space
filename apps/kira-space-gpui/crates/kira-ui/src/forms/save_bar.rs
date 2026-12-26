//! The form save bar: Discard and Save around a free slot.

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};

use crate::controls::{ButtonSize, ButtonVariant, Chord, Press, action_button};
use crate::mark::mark;
use crate::overlay::tooltip::tooltip_card;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

#[derive(IntoElement)]
pub struct SaveBar {
    prefix: SharedString,
    dirty: bool,
    saving: bool,
    can_save: Option<bool>,
    discard_label: SharedString,
    save_label: SharedString,
    shortcut: Option<Chord>,
    on_save: Option<Press>,
    on_discard: Option<Press>,
    start: Vec<AnyElement>,
}

/// Test ids are `<prefix>-savebar`, `<prefix>-discard` and `<prefix>-save`.
pub fn save_bar(
    prefix: impl Into<SharedString>,
    discard_label: impl Into<SharedString>,
    save_label: impl Into<SharedString>,
) -> SaveBar {
    SaveBar {
        prefix: prefix.into(),
        dirty: false,
        saving: false,
        can_save: None,
        discard_label: discard_label.into(),
        save_label: save_label.into(),
        shortcut: None,
        on_save: None,
        on_discard: None,
        start: Vec::new(),
    }
}

impl SaveBar {
    #[must_use]
    pub fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    #[must_use]
    pub fn saving(mut self, saving: bool) -> Self {
        self.saving = saving;
        self
    }

    /// Save enabled; defaults to `dirty`.
    #[must_use]
    pub fn can_save(mut self, can_save: bool) -> Self {
        self.can_save = Some(can_save);
        self
    }

    /// The chord that saves this form, shown in the Save button's tooltip.
    #[must_use]
    pub fn shortcut(mut self, chord: impl Into<Chord>) -> Self {
        self.shortcut = Some(chord.into());
        self
    }

    #[must_use]
    pub fn on_save(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_save = Some(std::rc::Rc::new(press));
        self
    }

    #[must_use]
    pub fn on_discard(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_discard = Some(std::rc::Rc::new(press));
        self
    }
}

impl gpui::ParentElement for SaveBar {
    /// The start slot: a hint or helper action.
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.start.extend(elements);
    }
}

impl RenderOnce for SaveBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let discard_off = !self.dirty || self.saving;
        let can_save = self.can_save.unwrap_or(self.dirty);
        let mut discard = action_button(format!("{}-discard", self.prefix))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .label(self.discard_label)
            .disabled(discard_off);
        if let Some(press) = self.on_discard {
            discard = discard.on_press(move |w, c| press(w, c));
        }
        let mut save = action_button(format!("{}-save", self.prefix))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .label(self.save_label)
            .disabled(!can_save)
            .pending(self.saving);
        if let Some(chord) = self.shortcut {
            save = save.tooltip(tooltip_card(String::new()).shortcut(chord));
        }
        if let Some(press) = self.on_save {
            save = save.on_press(move |w, c| press(w, c));
        }
        mark(
            format!("{}-savebar", self.prefix),
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(lengths::S_3))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(lengths::S_3))
                        .mr_auto()
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_SUBTLE.hsla())
                        .children(self.start),
                )
                .child(discard)
                .child(save),
        )
    }
}
