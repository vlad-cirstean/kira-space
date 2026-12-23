//! The icon mark: `icon` with `data-icon` and, while it turns, `data-spinning`.
//!
//! Callers pass the codicon name the web twin uses (`packages/theme/src/icons.ts`); `glyph` maps it
//! to the Lucide file of `gpui-kit-assets`. A name without an entry is taken as a Lucide name.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, div, px, radians,
};
use gpui_component::Icon;

use crate::mark::mark;
use crate::tokens::lengths;

/// Test id of every icon, so a spec finds one by `codicon(name)`.
pub const ICON_TESTID: &str = "icon";

/// One turn of a spinning icon.
const TURN: Duration = Duration::from_millis(1000);

/// Codicon name to Lucide file name.
const GLYPHS: &[(&str, &str)] = &[
    ("add", "plus"),
    ("arrow-left", "arrow-left"),
    ("beaker", "flask-conical"),
    ("check", "check"),
    ("chevron-down", "chevron-down"),
    ("chevron-left", "chevron-left"),
    ("chevron-right", "chevron-right"),
    ("chevron-up", "chevron-up"),
    ("circle-filled", "circle"),
    ("clear-all", "x"),
    ("close", "x"),
    ("coffee", "coffee"),
    ("copy", "copy"),
    ("database", "database"),
    ("debug-continue", "play"),
    ("debug-restart", "rotate-ccw"),
    ("debug-stop", "square"),
    ("discard", "undo-2"),
    ("edit", "pencil"),
    ("ellipsis", "ellipsis"),
    ("empty-window", "app-window"),
    ("error", "circle-x"),
    ("eye", "eye"),
    ("eye-closed", "eye-off"),
    ("files", "files"),
    ("filter", "funnel"),
    ("folder", "folder"),
    ("git-branch", "git-branch"),
    ("git-compare", "git-compare"),
    ("globe", "globe"),
    ("history", "rotate-ccw-clock"),
    ("info", "info"),
    ("layout-panel", "panel-bottom"),
    ("layout-panel-off", "panel-bottom-dashed"),
    ("layout-sidebar-left", "panel-left"),
    ("layout-sidebar-left-off", "panel-left-dashed"),
    ("list-tree", "list-tree"),
    ("loading", "loader-circle"),
    ("new-folder", "folder-plus"),
    ("play", "play"),
    ("pulse", "activity"),
    ("refresh", "refresh-cw"),
    ("robot", "bot"),
    ("run-all", "list-video"),
    ("search", "search"),
    ("server-environment", "server"),
    ("settings-gear", "settings"),
    ("source-control", "git-fork"),
    ("sync", "refresh-cw"),
    ("terminal", "terminal"),
    ("trash", "trash"),
    ("unfold", "unfold-vertical"),
    ("variable-group", "braces"),
    ("vm", "monitor"),
    ("warning", "triangle-alert"),
];

/// The Lucide file name drawn for a codicon name.
pub fn glyph(name: &str) -> &str {
    GLYPHS
        .iter()
        .find(|(codicon, _)| *codicon == name)
        .map_or(name, |(_, lucide)| lucide)
}

#[derive(IntoElement)]
pub struct KiraIcon {
    name: SharedString,
    spinning: bool,
    size: f32,
}

/// An icon box of the icon size, drawing the asset of `name`.
pub fn icon(name: impl Into<SharedString>) -> KiraIcon {
    KiraIcon {
        name: name.into(),
        spinning: false,
        size: lengths::ICON_BOX,
    }
}

impl KiraIcon {
    #[must_use]
    pub fn spinning(mut self, spinning: bool) -> Self {
        self.spinning = spinning;
        self
    }

    /// The box edge in pixels; the web twin draws 12, 13, 16 or 24.
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for KiraIcon {
    fn render(self, _: &mut gpui::Window, _: &mut gpui::App) -> impl IntoElement {
        let path = format!("icons/{}.svg", glyph(&self.name));
        let glyph = Icon::empty().path(path).size(px(self.size));
        let drawn = if self.spinning {
            glyph
                .with_animation(
                    SharedString::from(format!("spin-{}", self.name)),
                    Animation::new(TURN).repeat(),
                    |icon, t| icon.rotate(radians(t * std::f32::consts::TAU)),
                )
                .into_any_element()
        } else {
            glyph.into_any_element()
        };
        let marked = mark(
            ICON_TESTID,
            div().size(px(self.size)).flex_none().child(drawn),
        )
        .data("icon", self.name);
        if self.spinning {
            marked.spinning(true)
        } else {
            marked
        }
    }
}
