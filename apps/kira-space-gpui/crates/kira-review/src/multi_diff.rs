//! One commit's files as sections, each a diff read while open.

use gpui_component::v_flex;
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{Tone, toned};
use kira_ui::controls::{clipped_tip, toned_of};
use kira_ui::panel::toolbar;
use kira_ui::scale::DIFF_EDITOR_SHARE;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{empty_state, tool_button};
use kira_ui::mark::{mark, text};

use crate::diff_view::DiffPane;
use crate::model::base_name;

/// The diff of one path, built when its section opens.
pub type OpenPane = Rc<dyn Fn(&str, &mut Window, &mut App) -> Entity<DiffPane>>;

struct Section {
    path: SharedString,
    /// With the watch that redraws the header when the pane's read answers.
    pane: Option<(Entity<DiffPane>, Subscription)>,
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
        section.pane = section.open.then(|| {
            let pane = (self.open_pane)(&section.path, window, cx);
            let drawn = cx.observe(&pane, |_, _, cx| cx.notify());
            (pane, drawn)
        });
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
        let chevron = if section.open {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let toggle = tool_button("repo-multi-diff-toggle", chevron, t(cx, label, &[])).on_press(
            move |window, cx| {
                view.update(cx, |this, cx| this.toggle(at, window, cx));
            },
        );
        let header = toolbar()
            .child(toggle)
            .child(div().flex_none().child(text(SharedString::from(
                base_name(&section.path).to_owned(),
            ))))
            .child(mark(
                "multi-diff-path-dir",
                toned_of(
                    Tone::Muted,
                    clipped_tip(
                        format!("multi-diff-dir-{}", section.path),
                        section.path.clone(),
                    ),
                )
                .flex_1()
                .min_w_0(),
            ))
            .children(
                section
                    .pane
                    .as_ref()
                    .and_then(|(pane, _)| pane.read(cx).go_button(cx)),
            );
        v_flex()
            .id(("section", at))
            .flex_none()
            .child(header)
            .children(
                section
                    .pane
                    .as_ref()
                    .map(|(pane, _)| div().flex_none().h(editor).child(pane.clone())),
            )
    }
}

impl Render for MultiDiff {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Each open editor takes the web's share of the window, whatever the list scrolls.
        let editor = window.viewport_size().height * DIFF_EDITOR_SHARE;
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
