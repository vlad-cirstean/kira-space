//! The title bar's host item, shown while a host exists: the worst state on a dot, and the list.

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_core::hosts::{HostList, state_dot, state_label, worst_state};
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{point_popover, tooltip_card};
use kira_ui::tokens::{colours, lengths};

use crate::settings_dialog;

pub(crate) struct HostIndicator {
    key: String,
    list: Entity<HostList>,
    open: Option<Point<Pixels>>,
    _subscription: Subscription,
}

impl HostIndicator {
    pub(crate) fn new(key: String, cx: &mut Context<Self>) -> Self {
        let list = HostList::shared(cx);
        let _subscription = cx.observe(&list, |_, _, cx| cx.notify());
        Self {
            key,
            list,
            open: None,
            _subscription,
        }
    }

    fn show(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.open = at;
        cx.notify();
    }

    fn popover(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = self
            .list
            .read(cx)
            .all(cx)
            .iter()
            .map(|host| {
                let line = div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .px(px(lengths::S_3))
                    .py(px(lengths::S_1))
                    .child(state_dot(&host.state, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(text(host.name.clone())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(t(cx, state_label(&host.state), &[]))),
                    );
                mark(format!("host-indicator-row-{}", host.id), line)
            })
            .collect();
        let (close, settings) = (cx.entity(), cx.entity());
        let footer = action_button("host-indicator-settings")
            .icon("settings-gear")
            .label(t(cx, space::HOSTS_INDICATOR_OPEN_SETTINGS_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| {
                settings.update(cx, |this, cx| {
                    this.show(None, cx);
                    settings_dialog(&this.key, cx)
                        .update(cx, |model, cx| model.open_at("Hosts", cx));
                });
            });
        point_popover("host-indicator-menu", at)
            .flush(true)
            .on_close(move |_, cx| close.update(cx, |this, cx| this.show(None, cx)))
            .child(
                div()
                    .id("host-indicator-list")
                    .flex()
                    .flex_col()
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .children(rows)
                    .thumbs(),
            )
            .child(
                div()
                    .px(px(lengths::S_3))
                    .py(px(lengths::S_2))
                    .child(footer),
            )
    }
}

impl Render for HostIndicator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hosts = self.list.read(cx).all(cx);
        if hosts.is_empty() {
            self.open = None;
            return gpui::Empty.into_any_element();
        }
        let worst = worst_state(hosts);
        let label = gpui::SharedString::from(t(cx, space::HOSTS_INDICATOR_TOOLTIP, &[]));
        let entity = cx.entity();
        let button = action_button("host-indicator")
            .name(label.clone())
            .icon("vm")
            .variant(ButtonVariant::Title)
            .size(ButtonSize::Title)
            .data("host-state", worst)
            .tooltip(tooltip_card(label))
            .on_press(move |window: &mut Window, cx: &mut App| {
                let at = window.mouse_position();
                entity.update(cx, |this, cx| {
                    let next = this.open.is_none().then_some(at);
                    this.show(next, cx);
                });
            });
        let dot = div()
            .absolute()
            .right_0()
            .bottom_0()
            .child(state_dot(worst, cx));
        let popover = self.open.map(|at| self.popover(at, cx));
        div()
            .relative()
            .child(button)
            .child(dot)
            .children(popover)
            .into_any_element()
    }
}
