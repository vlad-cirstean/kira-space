//! A button and the chevron that lists its variants.

use gpui::{
    App, Bounds, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, Styled as _,
    Window, div,
};

use super::button::{ActionButton, ButtonSize, action_button};

#[derive(IntoElement)]
pub struct SplitButton {
    main: ActionButton,
    chevron: ActionButton,
}

/// `main` with a chevron of its variant and matching size beside it, off while `main` is off or
/// pending. `name` is what a reader hears for the chevron, `on_menu` opens its list.
pub fn split_button(
    main: ActionButton,
    testid: impl Into<SharedString>,
    name: impl Into<SharedString>,
    on_menu: impl Fn(&mut Window, &mut App) + 'static,
) -> SplitButton {
    let (variant, size, off) = main.shape();
    let square = match size {
        ButtonSize::TitleLabelled => ButtonSize::Title,
        ButtonSize::KiraLg => ButtonSize::KiraLg,
        _ => ButtonSize::KiraIcon,
    };
    let chevron = action_button(testid)
        .variant(variant)
        .size(square)
        .icon("chevron-down")
        .name(name)
        .disabled(off)
        .on_press(on_menu);
    SplitButton { main, chevron }
}

/// [`split_button`] whose `on_menu` is handed the chevron's bounds, so the list hangs under it.
pub fn split_button_at(
    main: ActionButton,
    testid: impl Into<SharedString>,
    name: impl Into<SharedString>,
    on_menu: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> SplitButton {
    let mut split = split_button(main, testid, name, |_, _| {});
    split.chevron = split.chevron.on_press_at(on_menu);
    split
}

impl RenderOnce for SplitButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(self.main)
            .child(self.chevron)
    }
}
