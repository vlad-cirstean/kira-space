//! One commit's files as sections, each a diff read while open.

use gpui::px;
use gpui_component::v_flex;
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{Tone, toned};
use kira_ui::row;
use kira_ui::scale::HAIRLINE;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::colours;

use crate::diff_view::DiffPane;
use crate::model::base_name;

/// The diff of one path, built when its section opens.
pub type OpenPane = Rc<dyn Fn(&str, &mut Window, &mut App) -> Entity<DiffPane>>;

struct Section {
    path: SharedString,
    pane: Option<Entity<DiffPane>>,
    open: bool,
}

pub struct MultiDiff {
    sections: Vec<Section>,
    open_pane: OpenPane,
}

impl MultiDiff {
    pub fn new(
        files: Vec<String>,
        open_pane: OpenPane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sections = files
            .into_iter()
            .map(|path| Section {
                path: path.into(),
                pane: None,
                open: false,
            })
            .collect();
        let mut this = Self {
            sections,
            open_pane,
        };
        if !this.sections.is_empty() {
            this.toggle(0, window, cx);
        }
        this
    }

    /// A closed section drops its diff; opening reads it again.
    fn toggle(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(section) = self.sections.get_mut(at) else {
            return;
        };
        section.open = !section.open;
        section.pane = section
            .open
            .then(|| (self.open_pane)(&section.path, window, cx));
        cx.notify();
    }

    fn section(
        &self,
        at: usize,
        section: &Section,
        editor: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity();
        let label = if section.open {
            common::ACTION_COLLAPSE_LABEL
        } else {
            common::ACTION_EXPAND_LABEL
        };
        let toggle = action_button("repo-multi-diff-toggle")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .icon(if section.open {
                "chevron-down"
            } else {
                "chevron-right"
            })
            .tooltip(tooltip_card(t(cx, label, &[])))
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| this.toggle(at, window, cx));
            });
        let header = row(Space::S4)
            .flex_none()
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .border_b(px(HAIRLINE))
            .border_color(colours::BORDER.hsla())
            .child(toggle)
            .child(div().flex_none().child(text(SharedString::from(
                base_name(&section.path).to_owned(),
            ))))
            .child(mark(
                "multi-diff-path-dir",
                toned(Tone::Muted, section.path.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            ));
        v_flex()
            .id(("section", at))
            .flex_none()
            .child(header)
            .children(
                section
                    .pane
                    .clone()
                    .map(|pane| div().flex_none().h(editor).child(pane)),
            )
    }
}

impl Render for MultiDiff {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Each open editor takes the web's share of the window, whatever the list scrolls.
        let editor = window.viewport_size().height * 0.6;
        let mut body = v_flex()
            .id("repo-multi-diff")
            .size_full()
            .overflow_y_scroll();
        for (at, section) in self.sections.iter().enumerate() {
            body = body.child(self.section(at, section, editor, cx));
        }
        if self.sections.is_empty() {
            let title = t(cx, space::REPO_VIEW_NO_CHANGES_EMPTY, &[]);
            body = body.child(empty_state(title).icon("git-compare").fill(true));
        }
        mark("repo-multi-diff-view", body.thumbs())
    }
}
