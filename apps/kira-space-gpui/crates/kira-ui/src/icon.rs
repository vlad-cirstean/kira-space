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
    ("array", "brackets"),
    ("arrow-both", "arrow-left-right"),
    ("arrow-left", "arrow-left"),
    ("arrow-small-right", "arrow-right"),
    ("arrow-swap", "arrow-up-down"),
    ("beaker", "flask-conical"),
    ("broadcast", "radio-tower"),
    ("check", "check"),
    ("check-all", "check-check"),
    ("checklist", "list-checks"),
    ("chevron-down", "chevron-down"),
    ("chevron-left", "chevron-left"),
    ("chevron-left-double", "chevrons-left"),
    ("chevron-right", "chevron-right"),
    ("chevron-right-double", "chevrons-right"),
    ("chevron-up", "chevron-up"),
    ("circle-filled", "circle"),
    ("circle-large-outline", "circle"),
    ("circle-outline", "circle"),
    ("clear-all", "x"),
    ("clippy", "clipboard"),
    ("close", "x"),
    ("coffee", "coffee"),
    ("collapse-all", "copy-minus"),
    ("collection", "library"),
    ("comment", "message-square"),
    ("comment-discussion", "messages-square"),
    ("copy", "copy"),
    ("dashboard", "layout-dashboard"),
    ("database", "database"),
    ("debug-continue", "play"),
    ("debug-disconnect", "unplug"),
    ("debug-pause", "pause"),
    ("debug-restart", "rotate-ccw"),
    ("debug-start", "play"),
    ("debug-step-over", "redo-dot"),
    ("debug-stop", "square"),
    ("device-desktop", "monitor"),
    ("device-mobile", "smartphone"),
    ("diff-multiple", "files"),
    ("diff-single", "file-diff"),
    ("discard", "undo-2"),
    ("edit", "pencil"),
    ("ellipsis", "ellipsis"),
    ("empty-window", "app-window"),
    ("error", "circle-x"),
    ("expand-all", "copy-plus"),
    ("export", "upload"),
    ("eye", "eye"),
    ("eye-closed", "eye-off"),
    ("file-binary", "file-digit"),
    ("file-symlink-directory", "folder-symlink"),
    ("files", "files"),
    ("filter", "funnel"),
    ("fold", "fold-vertical"),
    ("fold-down", "arrow-down-to-line"),
    ("folder", "folder"),
    ("folder-library", "folder-bookmark"),
    ("folder-opened", "folder-open"),
    ("git-branch", "git-branch"),
    ("git-commit", "git-commit-horizontal"),
    ("git-compare", "git-compare"),
    ("git-stash", "archive"),
    ("github-action", "workflow"),
    ("globe", "globe"),
    ("go-to-file", "file-output"),
    ("graph", "chart-column"),
    ("gripper", "grip-vertical"),
    ("history", "rotate-ccw-clock"),
    ("home", "house"),
    ("hubot", "bot"),
    ("indent", "list-indent-increase"),
    ("info", "info"),
    ("insert", "text-cursor-input"),
    ("issue-reopened", "circle-dot-dashed"),
    ("issues", "circle-dot"),
    ("json", "braces"),
    ("layout-panel", "panel-bottom"),
    ("layout-panel-off", "panel-bottom-dashed"),
    ("layout-sidebar-left", "panel-left"),
    ("layout-sidebar-left-off", "panel-left-dashed"),
    ("link-external", "external-link"),
    ("list-flat", "list"),
    ("list-selection", "list-checks"),
    ("list-tree", "list-tree"),
    ("list-unordered", "list"),
    ("loading", "loader-circle"),
    ("multiple-windows", "app-window"),
    ("new-collection", "folder-plus"),
    ("new-folder", "folder-plus"),
    ("note", "sticky-note"),
    ("organization", "users"),
    ("output", "scroll-text"),
    ("pass", "circle-check"),
    ("pass-filled", "circle-check"),
    ("person", "user"),
    ("person-add", "user-plus"),
    ("pie-chart", "chart-pie"),
    ("play", "play"),
    ("play-circle", "circle-play"),
    ("pulse", "activity"),
    ("question", "circle-question-mark"),
    ("references", "link"),
    ("refresh", "refresh-cw"),
    ("remote-explorer", "monitor-dot"),
    ("rename", "text-cursor-input"),
    ("repo", "folder-git-2"),
    ("repo-force-push", "arrow-up-to-line"),
    ("repo-pull", "arrow-down-to-line"),
    ("repo-push", "arrow-up-from-line"),
    ("repo-sync", "refresh-cw"),
    ("request-changes", "file-diff"),
    ("robot", "bot"),
    ("run-all", "list-video"),
    ("screen-full", "maximize"),
    ("search", "search"),
    ("server-environment", "server"),
    ("settings-gear", "settings"),
    ("skip", "skip-forward"),
    ("sort-precedence", "arrow-down-wide-narrow"),
    ("source-control", "git-fork"),
    ("split-horizontal", "columns-2"),
    ("star-empty", "star"),
    ("star-full", "star-fill"),
    ("symbol-array", "brackets"),
    ("symbol-boolean", "toggle-left"),
    ("symbol-class", "shapes"),
    ("symbol-color", "palette"),
    ("symbol-constant", "pi"),
    ("symbol-constructor", "wrench"),
    ("symbol-enum", "list-ordered"),
    ("symbol-field", "columns-3"),
    ("symbol-interface", "plug"),
    ("symbol-key", "key"),
    ("symbol-keyword", "type"),
    ("symbol-method", "square-function"),
    ("symbol-misc", "shapes"),
    ("symbol-namespace", "braces"),
    ("symbol-number", "hash"),
    ("symbol-numeric", "hash"),
    ("symbol-object", "box"),
    ("symbol-operator", "diff"),
    ("symbol-ruler", "ruler"),
    ("symbol-string", "type"),
    ("symbol-structure", "layers"),
    ("symbol-value", "text-cursor"),
    ("symbol-variable", "variable"),
    ("sync", "refresh-cw"),
    ("tasklist", "list-todo"),
    ("terminal", "terminal"),
    ("terminal-bash", "square-terminal"),
    ("text-size", "type"),
    ("tools", "wrench"),
    ("trash", "trash"),
    ("type-hierarchy", "network"),
    ("unfold", "unfold-vertical"),
    ("unlock", "lock-open"),
    ("unverified", "shield-question-mark"),
    ("variable-group", "braces"),
    ("vm", "monitor"),
    ("warning", "triangle-alert"),
    ("window", "app-window"),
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
