//! The icon mark: `icon` with `data-icon` and, while it turns, `data-spinning`.
//!
//! Callers pass the codicon name the web twin uses (`packages/theme/src/icons.ts`); the SVGs are
//! those of the `@vscode/codicons` version the web pins (`build.rs`).

mod engine;
mod file;

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, ElementId, Global, Hsla, Image, Img, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div, img, px, radians,
};
use gpui_component::Icon;

pub use engine::{EngineIcon, engine_icon};
pub use file::{FileIcon, file_icon};

use crate::mark::mark;
use crate::scale::{APP_ICON, APP_ICON_CORNER, IconSize};
use crate::tokens::lengths;

/// Test id of every icon, so a spec finds one by `codicon(name)`.
pub const ICON_TESTID: &str = "icon";

/// One turn of a spinning icon.
const TURN: Duration = Duration::from_millis(1000);

struct Still;

impl Global for Still {}

/// Draws every spinning icon at rest, for a host that waits for the last frame.
pub fn hold_spinners(cx: &mut App) {
    cx.set_global(Still);
}

/// A spinner's glyph. Turned frame by frame, not by `with_animation`: reduced motion stops every
/// GPUI animation, and the web keeps its spinners turning then.
#[derive(IntoElement)]
struct Turning {
    glyph: Icon,
    id: ElementId,
}

impl RenderOnce for Turning {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if cx.has_global::<Still>() {
            return self.glyph;
        }
        let since = window.use_keyed_state(self.id, cx, |_, cx| cx.background_executor().now());
        let turns = (cx.background_executor().now() - *since.read(cx)).div_duration_f32(TURN);
        window.request_animation_frame();
        self.glyph
            .rotate(radians(turns.fract() * std::f32::consts::TAU))
    }
}

/// Name and SVG of every codicon, sorted by name.
static CODICONS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/codicons.rs"));

/// The SVG of a codicon name.
pub fn codicon(name: &str) -> Option<&'static [u8]> {
    CODICONS
        .binary_search_by_key(&name, |(name, _)| name)
        .ok()
        .map(|found| CODICONS[found].1)
}

#[derive(IntoElement)]
pub struct KiraIcon {
    name: SharedString,
    spinning: bool,
    marked: bool,
    size: f32,
    ink: Option<Hsla>,
}

/// The app's own icon: a rounded square of the header's size.
pub fn app_icon(image: Arc<Image>) -> Img {
    img(image)
        .size(px(APP_ICON))
        .rounded(px(APP_ICON * APP_ICON_CORNER))
}

/// An icon box of the icon size, drawing the codicon `name`.
pub fn icon(name: impl Into<SharedString>) -> KiraIcon {
    KiraIcon {
        name: name.into(),
        spinning: false,
        marked: true,
        size: lengths::ICON_BOX,
        ink: None,
    }
}

impl KiraIcon {
    #[must_use]
    pub fn spinning(mut self, spinning: bool) -> Self {
        self.spinning = spinning;
        self
    }

    /// Draws the glyph with no icon mark, where the web twin's SVG is not a codicon.
    pub(crate) fn unmarked(mut self) -> Self {
        self.marked = false;
        self
    }

    /// Draws the glyph in a colour of its own, not the text's around it.
    #[must_use]
    pub fn ink(mut self, ink: impl Into<Hsla>) -> Self {
        self.ink = Some(ink.into());
        self
    }

    /// The box edge, as one of the web's sizes.
    #[must_use]
    pub fn sized(mut self, size: IconSize) -> Self {
        self.size = f32::from(size.px());
        self
    }

    /// The box edge in pixels, where no [`IconSize`] fits.
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for KiraIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let glyph = match codicon(&self.name) {
            Some(svg) => Icon::empty().data(svg),
            None => {
                // The box stays empty; a UI spec fails on the logged error.
                log::error!("no codicon named `{}`", self.name);
                Icon::empty()
            }
        }
        .size(px(self.size));
        let drawn = if self.spinning {
            let id = SharedString::from(format!("spin-{}", self.name)).into();
            Turning { glyph, id }.into_any_element()
        } else {
            glyph.into_any_element()
        };
        let boxed = div().size(px(self.size)).flex_none().child(drawn);
        let drawn = if !self.marked {
            boxed.into_any_element()
        } else {
            let marked = mark(ICON_TESTID, boxed).data("icon", self.name);
            marked.spinning(self.spinning).into_any_element()
        };
        // Around the mark, so the mark records the ink as the icon's colour.
        match self.ink {
            Some(ink) => div()
                .flex_none()
                .text_color(ink)
                .child(drawn)
                .into_any_element(),
            None => drawn,
        }
    }
}

#[cfg(test)]
mod tests;
