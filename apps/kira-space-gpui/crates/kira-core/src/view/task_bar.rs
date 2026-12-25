//! The title bar of a task window: identity (icon, kind, title), facts that clip first when
//! narrow, and actions on the right. A hue paints the task's band behind it.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_ui::controls::skeleton;
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::scale::IconSize;
use kira_ui::scale::TITLE_SHARE;
use kira_ui::scale::TITLE_SKELETON_H;
use kira_ui::scale::TITLE_SKELETON_W;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};

use super::hue::band;
use super::window_drag::window_drag;

#[derive(IntoElement)]
pub struct TaskBar {
    testid: &'static str,
    title_testid: &'static str,
    kind: SharedString,
    glyph: &'static str,
    title: SharedString,
    hue: Option<&'static str>,
    loading: bool,
    meta: Vec<AnyElement>,
    actions: Vec<AnyElement>,
}

/// A bar marked `testid`, its title `title_testid`.
pub fn task_bar(
    testid: &'static str,
    title_testid: &'static str,
    kind: impl Into<SharedString>,
    glyph: &'static str,
    title: impl Into<SharedString>,
) -> TaskBar {
    TaskBar {
        testid,
        title_testid,
        kind: kind.into(),
        glyph,
        title: title.into(),
        hue: None,
        loading: false,
        meta: Vec::new(),
        actions: Vec::new(),
    }
}

impl TaskBar {
    /// A stored colour name; its band lies behind the bar.
    #[must_use]
    pub fn hue(mut self, hue: Option<&'static str>) -> Self {
        self.hue = hue;
        self
    }

    /// The title is not known yet.
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    #[must_use]
    pub fn meta(mut self, el: impl IntoElement) -> Self {
        self.meta.push(el.into_any_element());
        self
    }

    #[must_use]
    pub fn action(mut self, el: impl IntoElement) -> Self {
        self.actions.push(el.into_any_element());
        self
    }
}

impl RenderOnce for TaskBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let has_meta = !self.meta.is_empty();
        let mut identity = div()
            .flex()
            .flex_none()
            .min_w_0()
            .items_center()
            .gap(px(lengths::S_3))
            .child(
                div()
                    .flex_none()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(icon(self.glyph).sized(IconSize::Md)),
            )
            .child(
                mark(
                    "window-kind",
                    div()
                        .flex_none()
                        .text_scale(TextSize::Sm)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(self.kind)),
                )
                .data("slot", "window-kind"),
            );
        if self.loading {
            identity = identity.child(skeleton(px(TITLE_SKELETON_W), px(TITLE_SKELETON_H)));
        } else if !self.title.is_empty() {
            let title = mark(self.title_testid, div().min_w_0().child(text(self.title)));
            let weighted = div().min_w_0().truncate().medium();
            identity = identity.child(mark("window-title", weighted.child(title)));
        }
        let identity = if has_meta {
            identity.max_w(gpui::relative(TITLE_SHARE))
        } else {
            identity
        };
        let mut row = div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap(px(lengths::S_5))
            .child(mark("window-identity", identity).data("slot", "window-identity"));
        if has_meta {
            let meta = div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(lengths::S_3))
                .overflow_hidden()
                .children(self.meta);
            row = row.child(mark("window-meta", meta).data("slot", "window-meta"));
        }
        if !self.actions.is_empty() {
            let actions = div()
                .id("window-actions")
                .flex()
                .flex_none()
                .ml_auto()
                .items_center()
                .gap(px(lengths::S_2))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(self.actions);
            row = row.child(mark("window-actions", actions).data("slot", "window-actions"));
        }
        let scroll = window
            .use_keyed_state(ElementId::Name(self.testid.into()), cx, |_, _| {
                ScrollHandle::new()
            })
            .read(cx)
            .clone();
        let mut bar: Stateful<gpui::Div> = div()
            .id("task-bar")
            .flex()
            .items_center()
            .h(px(lengths::TITLEBAR_H))
            .w_full()
            .pl(px(lengths::TITLEBAR_INSET_LEFT))
            .pr(px(lengths::S_3))
            .overflow_x_hidden()
            .track_scroll(&scroll);
        if self.hue.is_none() {
            bar = bar.bg(colours::BG_CHROME.hsla());
        }
        let bar = window_drag(bar, self.testid, window, cx)
            .child(mark(self.testid, row).data("slot", "task-window-title-bar"));
        let mut bar = mark("title-drag", bar).padded().scroll(&scroll);
        // A banded bar fills nothing: the band behind it, on the same box, does.
        if self.hue.is_some() {
            bar = bar.data("ground", "parent");
        }
        match self.hue.and_then(band) {
            Some((rest, _)) => mark(
                "ade-task-band",
                div().flex_none().bg(rest.hsla()).child(bar),
            )
            .into_any_element(),
            None => div().flex_none().child(bar).into_any_element(),
        }
    }
}
