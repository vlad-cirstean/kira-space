//! Parts both halves of the edit form draw with.

use std::rc::Rc;

use gpui::InteractiveElement as _;
use kira_ui::controls::{ButtonVariant, Tone, action_button, status_dot};
use kira_ui::forms::{Orientation, ToggleItem, field, form_input, form_textarea, toggle_group};
use kira_ui::mark::text;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;

use self::prelude::*;
use super::common::icon_button;
use super::edit_store::Draft;

/// What every file of the edit form imports.
pub(super) mod prelude {
    pub(in crate::docker) use gpui::{
        AnyElement, Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
        div, px,
    };
    pub(in crate::docker) use kira_core::text::t;
    pub(in crate::docker) use kira_i18n::messages::catalog::{common, docker};
    pub(in crate::docker) use kira_ui::mark::mark;
    pub(in crate::docker) use kira_ui::tokens::lengths;

    pub(in crate::docker) use super::super::edit_form::FieldId;
    pub(in crate::docker) use super::super::edit_view::{Ctx, EditView};
}

/// What one labelled group of the form says about itself.
pub(super) struct Group {
    key: &'static str,
    label: String,
    changed: bool,
    error: Option<String>,
    hint: Option<String>,
    /// The change needs a new container, said in the in-place half only.
    pub(super) needs_recreate: bool,
}

impl Group {
    pub(super) fn new(key: &'static str, label: String, changed: bool) -> Self {
        Self {
            key,
            label,
            changed,
            error: None,
            hint: None,
            needs_recreate: false,
        }
    }

    pub(super) fn error(mut self, ctx: Ctx, path: &str) -> Self {
        self.error = ctx.errors.get(path).cloned();
        self
    }

    pub(super) fn hint(mut self, hint: String) -> Self {
        self.hint = Some(hint).filter(|h| !h.is_empty());
        self
    }

    pub(super) fn draw(self, control: impl IntoElement, cx: &gpui::App) -> AnyElement {
        let mut body = div().flex().items_center().gap(px(lengths::S_2));
        if self.changed {
            body = body.child(status_dot(
                Tone::Warn,
                false,
                Some(t(cx, common::CHANGED_STATUS, &[]).into()),
            ));
        }
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(body.child(div().flex_1().min_w_0().child(control)));
        let note = |testid, colour: gpui::Hsla, line: String| {
            mark(
                testid,
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colour)
                    .child(text(line)),
            )
        };
        if let Some(error) = self.error {
            column = column.child(note(
                "docker-edit-field-error",
                colours::ERROR.hsla(),
                error,
            ));
        } else if self.needs_recreate {
            column = column.child(note(
                "docker-edit-field-recreate-hint",
                colours::FG_SUBTLE.hsla(),
                t(cx, docker::EDIT_NEEDS_RECREATE_HINT, &[]),
            ));
        } else if let Some(hint) = self.hint {
            column = column.child(
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(hint)),
            );
        }
        let element = field(self.label)
            .orientation(Orientation::Responsive)
            .child(column);
        mark(
            SharedString::from(format!("docker-edit-field-{}", self.key)),
            div().child(element),
        )
        .data("changed", if self.changed { "true" } else { "false" })
        .data("orientation", "responsive")
        .into_any_element()
    }
}

/// A row of a list field, with its remove button.
pub(super) fn row(
    testid: &str,
    index: usize,
    content: gpui::Div,
    disabled: bool,
    remove: impl Fn(&mut Draft) + 'static,
    cx: &mut Context<EditView>,
) -> AnyElement {
    let remove = Rc::new(remove);
    let weak = cx.weak_entity();
    let button = icon_button(
        "docker-edit-row-remove",
        "close",
        t(cx, common::ACTION_REMOVE_LABEL, &[]),
    )
    .focus_key(format!("{testid}-remove-{index}"))
    .disabled(disabled)
    .on_press(move |_, cx| {
        let remove = remove.clone();
        weak.update(cx, |this, cx| this.change_draft(|d| remove(d), cx))
            .ok();
    });
    // The id keeps the buttons and inputs of one row apart from the same ones of the next.
    mark(
        "docker-edit-row",
        div()
            .id(SharedString::from(format!("{testid}-{index}")))
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(content.flex_1().min_w_0())
            .child(button),
    )
    .into_any_element()
}

/// The rows of a list field and the button that adds one.
pub(super) fn rows(
    testid: &'static str,
    items: Vec<AnyElement>,
    add_label: String,
    disabled: bool,
    add: impl Fn(&mut Draft) + 'static,
    cx: &mut Context<EditView>,
) -> AnyElement {
    let add = Rc::new(add);
    let weak = cx.weak_entity();
    let button = action_button("docker-edit-row-add")
        .focus_key(format!("{testid}-add"))
        .icon("add")
        .label(add_label)
        .variant(ButtonVariant::Toolbar)
        .disabled(disabled)
        .on_press(move |_, cx| {
            let add = add.clone();
            weak.update(cx, |this, cx| this.change_draft(|d| add(d), cx))
                .ok();
        });
    mark(
        testid,
        div()
            .id(testid)
            .flex()
            .flex_col()
            .items_start()
            .gap(px(lengths::S_2))
            .children(items.into_iter().map(|i| div().w_full().child(i)))
            .child(button),
    )
    .into_any_element()
}

/// One of a few fixed words.
pub(super) fn choice(
    testid: impl Into<SharedString>,
    words: &'static [&'static str],
    picked: &str,
    disabled: bool,
    pick: impl Fn(&mut Draft, &str) + 'static,
    cx: &mut Context<EditView>,
) -> AnyElement {
    let items = words
        .iter()
        .map(|&word| ToggleItem {
            value: SharedString::new_static(word),
            label: SharedString::new_static(word),
            icon: None,
        })
        .collect();
    let group = toggle_group(testid, items, vec![picked.to_owned().into()]);
    if disabled {
        return group.into_any_element();
    }
    let weak = cx.weak_entity();
    group
        .on_change(move |values, _, cx| {
            let Some(value) = values.first() else { return };
            weak.update(cx, |this, cx| {
                this.change_draft(|draft| pick(draft, value), cx)
            })
            .ok();
        })
        .into_any_element()
}

/// One text control of the form.
pub(super) struct Control {
    pub(super) testid: SharedString,
    pub(super) id: FieldId,
    pub(super) placeholder: String,
    pub(super) label: String,
    pub(super) disabled: bool,
    pub(super) invalid: bool,
}

impl Control {
    pub(super) fn new(
        testid: impl Into<SharedString>,
        id: FieldId,
        label: String,
        ctx: Ctx,
    ) -> Self {
        Self {
            testid: testid.into(),
            id,
            placeholder: String::new(),
            label,
            disabled: ctx.disabled,
            invalid: false,
        }
    }

    pub(super) fn placeholder(mut self, placeholder: String) -> Self {
        self.placeholder = placeholder;
        self
    }

    pub(super) fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}

impl EditView {
    fn value(&self, id: &FieldId, cx: &gpui::App) -> String {
        let gib = self.in_gib(id);
        self.store
            .read(cx)
            .edits
            .drafts
            .get(&self.id)
            .map_or_else(String::new, |draft| id.text(draft, gib))
    }

    pub(super) fn input(
        &mut self,
        spec: Control,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = self.value(&spec.id, cx);
        if spec.id.is_multiline() {
            let Some(state) = self.inputs.area(&spec.id, value, window, cx) else {
                return div().into_any_element();
            };
            return form_textarea(spec.testid, &state)
                .label(spec.label)
                .disabled(spec.disabled)
                .invalid(spec.invalid)
                .into_any_element();
        }
        let line = self
            .inputs
            .line(&spec.id, value, &spec.placeholder, window, cx);
        let Some(state) = line else {
            return div().into_any_element();
        };
        form_input(spec.testid, &state)
            .label(spec.label)
            .disabled(spec.disabled)
            .invalid(spec.invalid)
            .into_any_element()
    }
}
