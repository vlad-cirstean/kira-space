//! The icon mark: `icon` with `data-icon` and, while it turns, `data-spinning`.

use gpui::{IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, div, px};
use gpui_component::Icon;

use crate::mark::mark;
use crate::tokens::lengths;

/// Test id of every icon, so a spec finds one by `codicon(name)`.
pub const ICON_TESTID: &str = "icon";

#[derive(IntoElement)]
pub struct KiraIcon {
    name: SharedString,
    spinning: bool,
}

/// An icon box of the icon size, drawing the asset of `name`.
pub fn icon(name: impl Into<SharedString>) -> KiraIcon {
    KiraIcon {
        name: name.into(),
        spinning: false,
    }
}

impl KiraIcon {
    #[must_use]
    pub fn spinning(mut self, spinning: bool) -> Self {
        self.spinning = spinning;
        self
    }
}

impl RenderOnce for KiraIcon {
    fn render(self, _: &mut gpui::Window, _: &mut gpui::App) -> impl IntoElement {
        let glyph = Icon::empty().path(format!("icons/{}.svg", self.name));
        let marked = mark(
            ICON_TESTID,
            div()
                .size(px(lengths::ICON_BOX))
                .flex_none()
                .child(glyph.size(px(lengths::ICON_BOX))),
        )
        .data("icon", self.name);
        if self.spinning {
            marked.spinning(true)
        } else {
            marked
        }
    }
}
