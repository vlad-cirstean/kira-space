//! The widget gallery: one page per family of `kira-ui`, each drawing every widget in every state.
//! The standalone window (`gallery` feature) and the test host open the same views.

use gpui::{
    AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_ui::gallery::controls::ControlsGallery;
use kira_ui::gallery::forms::FormsGallery;
use kira_ui::gallery::lists::Lists;
use kira_ui::gallery::overlay::OverlayGallery;
use kira_ui::gallery::panels::Panels;

#[cfg(test)]
mod coverage;

/// A gallery page: the family of widgets it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Controls,
    Forms,
    Overlay,
    Lists,
    Panels,
}

impl Page {
    pub const ALL: [Page; 5] = [
        Page::Controls,
        Page::Forms,
        Page::Overlay,
        Page::Lists,
        Page::Panels,
    ];

    /// The name the test host's view and the binary's argument carry.
    pub fn name(self) -> &'static str {
        match self {
            Page::Controls => "controls",
            Page::Forms => "forms",
            Page::Overlay => "overlay",
            Page::Lists => "lists",
            Page::Panels => "panels",
        }
    }

    pub fn parse(name: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.name() == name)
    }
}

/// Scrolls a page taller than the window.
struct Scroll(AnyView);

impl Render for Scroll {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("gallery-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(self.0.clone())
    }
}

/// A page with no state of its own.
struct Stateless(Page);

impl Render for Stateless {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match self.0 {
            Page::Lists => Lists.into_any_element(),
            _ => Panels.into_any_element(),
        }
    }
}

/// The page's view, scrollable. Call inside a window, after the theme and fonts are installed.
pub fn build(page: Page, window: &mut Window, cx: &mut App) -> AnyView {
    let body: AnyView = match page {
        Page::Controls => cx.new(|_| ControlsGallery::new()).into(),
        Page::Forms => cx.new(|cx| FormsGallery::new(window, cx)).into(),
        Page::Overlay => OverlayGallery::new(window, cx).into(),
        Page::Lists | Page::Panels => cx.new(|_| Stateless(page)).into(),
    };
    cx.new(|_| Scroll(body)).into()
}
