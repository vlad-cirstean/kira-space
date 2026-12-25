//! The script an agent prepared, above its terminal. Text only: Copy and Insert hand it to the
//! user; Insert pastes at the prompt without Enter, and only when the shell took bracketed paste.

use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use kira_core::slices::SliceWindow;
use kira_core::tabs::kinds::TERMINAL;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_i18n::messages::catalog::{common, workbench};
use kira_terminal::TerminalView;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::log::op_log_code_block;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::tokens::{colours, lengths};

/// How long the Copy button says it copied.
const COPIED_FOR: Duration = Duration::from_millis(1500);

pub(crate) struct PreparedTerminal {
    tab_id: String,
    tabs: Entity<TabsStore>,
    view: Entity<TerminalView>,
    copied: bool,
    reset: Debounce<Self>,
    _subscriptions: [Subscription; 3],
}

impl PreparedTerminal {
    pub(crate) fn new(
        tab_id: String,
        win: &SliceWindow,
        view: Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tabs = win.stores.tabs.clone();
        // The shell sets bracketed paste once its prompt is up, so each look draws again.
        let subscriptions = [
            cx.observe(&tabs, |_, _, cx| cx.notify()),
            cx.observe(&view, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        ];
        Self {
            tab_id,
            tabs,
            view,
            copied: false,
            reset: Debounce::new(COPIED_FOR),
            _subscriptions: subscriptions,
        }
    }

    fn script(&self, cx: &App) -> Option<SharedString> {
        let tabs = self.tabs.read(cx);
        let tab = tabs.tabs().iter().find(|t| t.id == self.tab_id)?;
        let script = tab.state.get("prepared")?.as_str()?;
        (!script.is_empty()).then(|| script.to_owned().into())
    }

    fn bar(&mut self, script: SharedString, cx: &mut Context<Self>) -> impl IntoElement {
        let takes = self.view.read(cx).takes_paste(cx);
        let button = |id: &'static str, label: String| {
            action_button(id)
                .label(label)
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::Kira)
        };
        let copied = if self.copied {
            t(cx, common::COPY_COPIED_ANNOUNCE, &[])
        } else {
            t(cx, common::ACTION_COPY_LABEL, &[])
        };
        let me = cx.weak_entity();
        let value = script.clone();
        let copy = button("prepared-script-copy", copied).on_press(move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(value.to_string()));
            me.update(cx, |this, cx| {
                this.copied = true;
                this.reset.call(cx, |this, cx| {
                    this.copied = false;
                    cx.notify();
                });
                cx.notify();
            })
            .ok();
        });
        let (view, value) = (self.view.clone(), script.clone());
        let mut insert = button(
            "prepared-script-insert",
            t(cx, workbench::TERMINAL_PREPARED_INSERT_LABEL, &[]),
        )
        .disabled(!takes)
        .on_press(move |_, cx| {
            view.update(cx, |view, cx| view.insert(&value, cx));
        });
        if !takes {
            insert = insert.tooltip(tooltip_card(t(
                cx,
                workbench::TERMINAL_PREPARED_INSERT_UNAVAILABLE_TOOLTIP,
                &[],
            )));
        }
        let (tabs, id) = (self.tabs.clone(), self.tab_id.clone());
        let dismiss = button(
            "prepared-script-dismiss",
            t(cx, common::ACTION_DISMISS_LABEL, &[]),
        )
        .on_press(move |_, cx| {
            tabs.update(cx, |tabs, cx| {
                let patch = serde_json::json!({ "prepared": "" });
                tabs.patch_tab_state(&id, TERMINAL, &patch, false, cx);
            });
        });
        let heading = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(colours::FG_MUTED.hsla())
            .child(text(t(cx, workbench::TERMINAL_PREPARED_HEADING_LABEL, &[])));
        let head = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .child(heading)
            .child(copy)
            .child(insert)
            .child(dismiss);
        let bar = div()
            .id("prepared-script-bar")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(lengths::S_1))
            .px(px(lengths::S_1))
            .pb(px(lengths::S_1))
            .border_b_1()
            .border_color(colours::BORDER.hsla())
            .bg(colours::BG_CHROME.hsla())
            // The pointer reaching the bar looks again, as the shell may have its prompt now.
            .on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            .child(head)
            .child(op_log_code_block("prepared-script-text", script));
        mark("prepared-script-bar", bar)
    }
}

impl Render for PreparedTerminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = self.script(cx).map(|script| self.bar(script, cx));
        div()
            .flex()
            .flex_col()
            .size_full()
            .children(bar)
            .child(div().flex_1().min_h_0().child(self.view.clone()))
    }
}
