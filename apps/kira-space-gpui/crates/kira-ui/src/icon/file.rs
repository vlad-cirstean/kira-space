//! The seti-ui glyph and tone of a file name, the rules of the web's `setiFileIcon.ts`.

use gpui::{
    App, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
    px,
};
use gpui_component::Icon;

use super::ICON_TESTID;
use crate::mark::mark;
use crate::tokens::{colours, lengths};

include!(concat!(env!("OUT_DIR"), "/seti.rs"));

/// VS Code's colour of a test file, which `seti-icons` 0.0.4 lacks for these suffixes.
const TEST_ORANGE: u32 = 0x00e3_7933;
const TEST_SUFFIXES: &[&str] = &[
    ".test.ts",
    ".spec.ts",
    ".test.tsx",
    ".spec.tsx",
    ".test.cjs",
    ".spec.cjs",
    ".test.mjs",
    ".spec.mjs",
];

/// `seti-icons` looks for `.mod`, never `.go`, so these fall to the default icon.
const GO_TOOLING: &[&str] = &["go.mod", "go.sum", "go.work", "go.work.sum"];

fn row(table: &'static [(&str, &str, &str)], name: &str) -> Option<(&'static str, &'static str)> {
    table
        .binary_search_by_key(&name, |(name, ..)| name)
        .ok()
        .map(|at| (table[at].1, table[at].2))
}

fn details(name: &str) -> (&'static str, &'static str) {
    if let Some(found) = row(SETI_FILES, name) {
        return found;
    }
    // Every suffix from a dot on, longest first.
    for (at, _) in name.match_indices('.') {
        if let Some(found) = row(SETI_EXTENSIONS, &name[at..]) {
            return found;
        }
    }
    SETI_PARTIALS
        .iter()
        .find(|(part, ..)| name.contains(part))
        .map_or(SETI_DEFAULT, |(_, icon, colour)| (icon, colour))
}

/// The theme colour of a seti colour name; `None` is the muted foreground.
fn rgb(colour: &str) -> Option<u32> {
    Some(match colour {
        "blue" => 0x0051_9aba,
        "green" => 0x008d_c149,
        "orange" => TEST_ORANGE,
        "pink" => 0x00f5_5385,
        "purple" => 0x00a0_74c4,
        "red" => 0x00cc_3e44,
        "yellow" => 0x00cb_cb41,
        "grey" => 0x004d_5a5e,
        "grey-light" => 0x006d_8086,
        "ignore" => 0x0041_535b,
        _ => return None,
    })
}

fn svg(name: &str) -> Option<&'static str> {
    SETI_SVGS
        .binary_search_by_key(&name, |(name, _)| name)
        .ok()
        .map(|at| SETI_SVGS[at].1)
}

/// The icon name and colour of the file at `path`.
fn lookup(path: &str) -> (&'static str, Option<u32>) {
    let base = path.rsplit('/').next().unwrap_or(path);
    let looked = if GO_TOOLING.contains(&base) {
        "main.go"
    } else {
        base
    };
    let (mut icon, colour) = details(looked);
    // The package names an icon or two it ships no SVG for.
    if svg(icon).is_none() {
        icon = SETI_DEFAULT.0;
    }
    let lower = base.to_ascii_lowercase();
    if TEST_SUFFIXES.iter().any(|suffix| lower.ends_with(suffix)) {
        (icon, Some(TEST_ORANGE))
    } else {
        (icon, rgb(colour))
    }
}

#[derive(IntoElement)]
pub struct FileIcon {
    path: SharedString,
    size: f32,
}

/// An icon box of the icon size drawing the glyph of the file at `path`. Its mark is a codicon's,
/// with `data-file-icon` for the glyph.
pub fn file_icon(path: impl Into<SharedString>) -> FileIcon {
    FileIcon {
        path: path.into(),
        size: lengths::ICON_BOX,
    }
}

impl FileIcon {
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for FileIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (name, colour) = lookup(&self.path);
        let colour = colour.map_or_else(
            || colours::FG_MUTED.hsla(),
            |rgb| Hsla::from(gpui::rgb(rgb)),
        );
        let glyph = svg(name).map_or_else(Icon::empty, |svg| Icon::empty().data(svg.as_bytes()));
        mark(
            ICON_TESTID,
            div()
                .size(px(self.size))
                .flex_none()
                .text_color(colour)
                .child(glyph.size(px(self.size)).text_color(colour)),
        )
        .data("file-icon", name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_vectors() {
        let go = lookup("main.go");
        assert_ne!(go.1, None);
        for name in ["go.mod", "go.sum", "go.work", "backend/service/go.work.sum"] {
            assert_eq!(lookup(name), go, "{name}");
        }
        assert_ne!(lookup("checksum").0, go.0);
        for name in [
            "foo.spec.ts",
            "a/Widget.spec.tsx",
            "foo.test.cjs",
            "foo.spec.mjs",
        ] {
            assert_eq!(lookup(name).1, Some(TEST_ORANGE), "{name}");
        }
        assert_eq!(lookup("foo.spec.ts").0, lookup("foo.ts").0);
        assert_eq!(lookup("foo.ts").1, rgb("blue"));
        assert_eq!(lookup("foo.test.js").1, Some(TEST_ORANGE));
        assert_ne!(lookup(".gitignore").1, rgb("grey-light"));
        for (extension, ..) in SETI_EXTENSIONS {
            assert!(
                svg(lookup(&format!("a{extension}")).0).is_some(),
                "{extension}"
            );
        }
    }
}
