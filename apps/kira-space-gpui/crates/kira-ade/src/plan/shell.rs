//! The board's top bar: the Later and Plan tabs around the capture box.

use kira_ui::controls::muted;
use kira_ui::layout::backed;
use kira_ui::row;
use kira_ui::scale::{Height, Radius, Space, Width};
use kira_ui::style::KiraStyle as _;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div,
    prelude::FluentBuilder as _,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::{behaviour::action::AsyncAction, text::t};
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::overlay::tooltip_card;
use kira_ui::{
    controls::{ButtonVariant, action_button},
    forms::form_input,
    mark, text,
    timer::Debounce,
    tokens::colours,
};
use kira_wire::adewire::CaptureTaskArgs;
use kira_wire::bridge;

use super::PlanView;

/// How long the "added" note stays.
const NOTE: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Later,
    Plan,
    Repos,
    Agents,
    Workflows,
}

pub(super) struct Capture {
    input: Option<(Entity<InputState>, Subscription)>,
    write: AsyncAction,
    added: bool,
    hide: Debounce<PlanView>,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            input: None,
            write: AsyncAction::default(),
            added: false,
            hide: Debounce::new(NOTE),
        }
    }
}

impl PlanView {
    /// The box needs a window, so the first draw builds it.
    pub(super) fn ensure_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.capture.input.is_some() {
            return;
        }
        let hint = t(cx, space::ADE_LATER_ADD_PLACEHOLDER, &[]);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.capture_task(window, cx);
            }
        });
        self.capture.input = Some((input, subscription));
    }

    fn capture_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = &self.capture.input else {
            return;
        };
        let input = input.clone();
        let title = input.read(cx).value().trim().to_string();
        if title.is_empty() || self.capture.write.pending() {
            return;
        }
        self.capture.added = false;
        let args = CaptureTaskArgs {
            title,
            link: String::new(),
            day: None,
        };
        let window = window.window_handle();
        self.capture.write.run(
            cx,
            |this: &mut Self| &mut this.capture.write,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_CAPTURE_TASK, (args,), cx);
                async move { call.await }
            },
            move |_, this, cx| {
                this.capture.added = true;
                window
                    .update(cx, |_, window, cx| {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                    })
                    .ok();
                this.hide_capture_note(cx);
            },
        );
    }

    fn hide_capture_note(&mut self, cx: &mut Context<Self>) {
        self.capture.hide.call(cx, |this, cx| {
            this.capture.added = false;
            this.capture.write.reset();
            cx.notify();
        });
    }

    fn view_tab(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (testid, label) = match tab {
            Tab::Later => ("ade-tab-later", t(cx, common::LATER_LABEL, &[])),
            Tab::Plan => ("ade-tab-plan", t(cx, space::COMMON_PLAN_LABEL, &[])),
            Tab::Repos => (
                "ade-tab-repos",
                t(cx, common::MODULE_REPOSITORIES_LABEL, &[]),
            ),
            Tab::Agents => ("ade-tab-agents", t(cx, space::ADE_AGENTS_TAB_LABEL, &[])),
            Tab::Workflows => (
                "ade-tab-workflows",
                t(cx, space::COMMON_WORKFLOWS_LABEL, &[]),
            ),
        };
        tab_button(
            testid,
            label,
            self.tab == tab,
            cx,
            move |this, window, cx| {
                this.switch_tab(tab, window, cx);
            },
        )
    }

    pub(super) fn shell_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let note = match self.capture.write.error() {
            Some(error) => Some(error.to_string()),
            None => self
                .capture
                .added
                .then(|| t(cx, space::ADE_LATER_ADDED_ANNOUNCE, &[])),
        };
        let note = note.map(|note| {
            let body = muted(note)
                .absolute()
                .top_0()
                .bottom_0()
                .right_full()
                .mr(Space::S4.px())
                .flex()
                .items_center()
                .whitespace_nowrap();
            mark("ade-capture-note", body)
        });
        let capture = self.capture.input.as_ref().map(|(input, _)| {
            div()
                .relative()
                .wide(Width::W72)
                .max_w_full()
                .child(form_input("ade-capture", input))
                .children(note)
        });
        let bar = row(Space::S1)
            .flex_wrap()
            .justify_between()
            .items_center()
            .min_h(Height::TabBar.px())
            .pad_x(Space::S2)
            .pad_y(Space::S1)
            // Equal side columns keep the capture box in the middle, as the web's grid does.
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .child(self.view_tab(Tab::Later, cx))
                    .child(self.view_tab(Tab::Plan, cx)),
            )
            .child(
                kira_ui::row(Space::S4)
                    .flex_none()
                    .mx(Space::S4.px())
                    .children(capture)
                    .child(self.add_button(cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .justify_end()
                    .child(self.view_tab(Tab::Repos, cx))
                    .child(self.view_tab(Tab::Agents, cx))
                    .child(self.view_tab(Tab::Workflows, cx)),
            );
        mark("ade-shell-bar", backed(colours::BG_CHROME, bar))
    }

    fn add_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let label = t(cx, space::ADE_ADD_TRIGGER_LABEL, &[]);
        let card = tooltip_card(label.clone()).shortcut(chord(ShortcutId::AppNew, cx));
        let anchor = self.add_anchor.clone();
        let button = action_button("ade-add")
            .label(label)
            .tooltip(card)
            .icon("add")
            .variant(ButtonVariant::Toolbar)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                view.update(cx, |this, cx| this.open_add(at, None, window, cx));
            });
        // The popover hangs from this button, whatever asked for it.
        let spot = canvas(
            move |bounds, _, _| anchor.set(Some(bounds.bottom_right())),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div().relative().child(button).child(spot)
    }
}

/// One tab of a row of tabs, the chosen one marked.
pub(crate) fn tab_button<V: 'static, F>(
    testid: &'static str,
    label: String,
    on: bool,
    cx: &mut Context<V>,
    pick: F,
) -> impl IntoElement + use<V, F>
where
    F: Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
{
    let body = div()
        .id(testid)
        .role(Role::Tab)
        .aria_selected(on)
        .focusable()
        .tab_stop(true)
        .pad_x(Space::S5)
        .pad_y(Space::S2)
        .round(Radius::Sm)
        .cursor_pointer()
        .text_color(if on {
            colours::FG.hsla()
        } else {
            colours::FG_MUTED.hsla()
        })
        .when(on, |tab| tab.bg(colours::SELECT.hsla()))
        .on_click(cx.listener(move |this, _, window, cx| pick(this, window, cx)))
        .child(text(label.clone()));
    mark(testid, body).role(Role::Tab, label).selected(on)
}
