//! What Automations shows while it has no tab: a plain terminal at the home folder.

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use kira_core::slices::SliceWindow;
use kira_core::tabs::repo::OpenTerminal;
use kira_core::terminals::TerminalStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, module_start};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip_card;

use super::flow::Win;

pub(crate) struct StartView {
    win: Win,
    _watch: Subscription,
}

impl StartView {
    pub(crate) fn new(win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let terminals = TerminalStore::shared(cx);
        Self {
            win: Win::of(win),
            _watch: cx.observe(&terminals, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for StartView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cwd = TerminalStore::shared(cx)
            .read(cx)
            .terminals
            .default_cwd
            .clone();
        let tabs = self.win.tabs.clone();
        let mut new = action_button("automations-start-new")
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .icon("terminal-bash")
            .label(t(cx, common::NEW_TERMINAL_LABEL, &[]))
            .disabled(cwd.is_empty());
        if cwd.is_empty() {
            new = new.tooltip(tooltip_card(t(
                cx,
                msg::START_HOME_UNAVAILABLE_TOOLTIP,
                &[],
            )));
        }
        let new = new.on_press(move |_, cx| {
            let open = OpenTerminal {
                workspace_id: "automations".into(),
                cwd: cwd.clone(),
                ..OpenTerminal::default()
            };
            tabs.update(cx, |tabs, cx| tabs.open_terminal(open, cx));
        });
        let state = module_start(t(cx, msg::START_NONE_EMPTY, &[]))
            .description(t(cx, msg::START_NONE_EMPTY_HINT, &[]))
            .icon("terminal-bash")
            .fill(true)
            .child(new);
        mark("automations-start", div().size_full().child(state)).data("slot", "module-start")
    }
}
