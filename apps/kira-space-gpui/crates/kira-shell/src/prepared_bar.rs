//! The script an agent prepared, above its terminal. Text only: Copy and Insert hand it to the
//! user; Insert pastes at the prompt without Enter, and only when the shell took bracketed paste.

use kira_ui::column;
use kira_ui::controls::muted;
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Side, ruled};

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use kira_core::announce;
use kira_core::slices::SliceWindow;
use kira_core::tabs::kinds::TERMINAL;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, workbench};
use kira_terminal::TerminalView;
use kira_ui::controls::{ButtonSize, ButtonVariant, Copied, action_button};
use kira_ui::log::op_log_code_block;
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::tokens::colours;

pub(crate) struct PreparedTerminal {
    tab_id: String,
    tabs: Entity<TabsStore>,
    view: Entity<TerminalView>,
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
            _subscriptions: subscriptions,
        }
    }

    fn script(&self, cx: &App) -> Option<SharedString> {
        let tabs = self.tabs.read(cx);
        let tab = tabs.tabs().iter().find(|t| t.id == self.tab_id)?;
        let script = tab.state.get("prepared")?.as_str()?;
        (!script.is_empty()).then(|| script.to_owned().into())
    }

    fn bar(
        &mut self,
        script: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let takes = self.view.read(cx).takes_paste(cx);
        let button = |id: &'static str, label: String| {
            action_button(id)
                .label(label)
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::Kira)
        };
        let state = Copied::keyed(format!("prepared-script:{}", self.tab_id), window, cx);
        let words = if state.read(cx).on() {
            common::COPY_COPIED_ANNOUNCE
        } else {
            common::ACTION_COPY_LABEL
        };
        let value = script.clone();
        let copy = button("prepared-script-copy", t(cx, words, &[])).on_press(move |_, cx| {
            let said = t(cx, common::COPY_COPIED_ANNOUNCE, &[]);
            announce::copy(value.to_string(), said, cx);
            state.update(cx, Copied::show);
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
        let heading = muted(t(cx, workbench::TERMINAL_PREPARED_HEADING_LABEL, &[]))
            .flex_1()
            .min_w_0()
            .truncate();
        let head = row(Space::S1)
            .child(heading)
            .child(copy)
            .child(insert)
            .child(dismiss);
        let bar = ruled(Side::Bottom, Space::S1, colours::BG_CHROME.hsla())
            .id("prepared-script-bar")
            .flex_none()
            .pad_x(Space::S1)
            .pb(Space::S1.px())
            // The pointer reaching the bar looks again, as the shell may have its prompt now.
            .on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            .child(head)
            .child(op_log_code_block("prepared-script-text", script));
        mark("prepared-script-bar", bar)
    }
}

impl Render for PreparedTerminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = self.script(cx).map(|script| self.bar(script, window, cx));
        column(Space::S0)
            .size_full()
            .children(bar)
            .child(div().flex_1().min_h_0().child(self.view.clone()))
    }
}
