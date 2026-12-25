//! The window's chrome, settings, approvals, restore and operations.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_studio as _;

// Window.
mod agent_usage;
mod approvals;
mod capture_window;
mod config_sync;
mod host_indicator;
mod notify;
mod operations;
mod status;
mod tabs;
mod window;

// Settings, approvals, restore, operations.
mod prepared_bar;
mod prompts;
mod restore;
mod running_ops;
mod settings;

pub use notify::AgentTasks;
pub use settings::settings_dialog;
pub use window::open_window;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Div, ParentElement as _, SharedString, Window, div};
use kira_core::approvals::ApprovalKind;
use kira_core::slices::{
    PreparedOpener, SettingsPane, Slice, SliceWindow, StatusItem, StatusSide, ViewFactory,
};
use kira_core::tabs::TabKind;
use kira_core::tabs::kinds::SpaceKind;
use kira_core::windows::WindowRole;
use kira_ui::forms::error_text;
use kira_ui::mark::{Mark, mark};
use kira_wire::model::TabRecord;
use kira_wire::prepared;

/// The web's `FieldError` under its own test id: `error_text` takes none.
fn field_error(testid: impl Into<SharedString>, message: String) -> Mark<Div> {
    mark(testid, div().children(error_text([message])))
}

pub struct ShellSlice;

impl Slice for ShellSlice {
    fn name(&self) -> &'static str {
        "shell"
    }

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        SpaceKind::all(tabs::hooks())
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        tabs::terminal_view(tab, win, window, cx)
    }

    fn prepared_openers(&self) -> Vec<(prepared::Kind, PreparedOpener)> {
        vec![(
            prepared::Kind::SCRIPT,
            Rc::new(prompts::open_prepared_script),
        )]
    }

    fn title_bar(&self) -> Option<ViewFactory> {
        Some(Rc::new(|win, window, cx| {
            let win = win.clone();
            cx.new(|cx| window::TitleBar::new(&win, window, cx)).into()
        }))
    }

    fn status_items(&self) -> Vec<StatusItem> {
        vec![
            // App-wide first on the left, so a module's items never shift it.
            StatusItem {
                side: StatusSide::Left,
                order: 0,
                view: Rc::new(|_, _, cx| cx.new(status::UpdateItem::new).into()),
            },
            StatusItem {
                side: StatusSide::Left,
                order: 20,
                view: Rc::new(|win, window, cx| {
                    let win = win.clone();
                    cx.new(|cx| agent_usage::AgentUsageItem::new(&win, window, cx))
                        .into()
                }),
            },
            StatusItem {
                side: StatusSide::Right,
                order: 90,
                view: Rc::new(|win, _, cx| {
                    let win = win.clone();
                    cx.new(|cx| running_ops::RunningOps::new(&win, cx)).into()
                }),
            },
            StatusItem {
                side: StatusSide::Right,
                order: 100,
                view: Rc::new(|_, _, cx| cx.new(status::MetricsItem::new).into()),
            },
        ]
    }

    fn settings_panes(&self) -> Vec<SettingsPane> {
        settings::panes()
    }

    fn approval_kinds(&self) -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
        approvals::kinds()
    }

    fn bottom_panel(&self) -> Option<ViewFactory> {
        Some(Rc::new(|win, window, cx| {
            cx.new(|cx| operations::OpsPanel::new(win, window, cx))
                .into()
        }))
    }

    fn window_content(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        match win.role(cx) {
            WindowRole::ConfigSyncReview => Some(
                cx.new(|cx| config_sync::ReviewWindow::new(window, cx))
                    .into(),
            ),
            WindowRole::Capture => Some(
                cx.new(|cx| capture_window::CaptureWindow::new(win, window, cx))
                    .into(),
            ),
            _ => None,
        }
    }

    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        kira_terminal::watch_sessions(cx);
        let settings = cx.new(|cx| settings::SettingsHost::new(&win.key, window, cx));
        let prompts = cx.new(|cx| prompts::PromptHost::new(win, window, cx));
        let notify = cx.new(|cx| notify::AgentNotifyHost::new(win, window, cx));
        let restore = cx.new(|cx| restore::RestoreHost::new(win, window, cx));
        vec![
            restore.into(),
            settings.into(),
            prompts.into(),
            notify.into(),
        ]
    }
}
