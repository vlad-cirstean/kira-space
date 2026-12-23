//! The window's chrome, settings, approvals, restore and operations.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_backend as _;
use kira_studio as _;
use kira_terminal as _;
use qrcode as _;
use serde as _;

// Window.
mod notify;
mod window;

// Settings, approvals, restore, operations.
mod settings;

pub use settings::settings_dialog;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Window};
use kira_core::slices::{SettingsPane, Slice, SliceWindow, ViewFactory};

pub struct ShellSlice;

impl Slice for ShellSlice {
    fn name(&self) -> &'static str {
        "shell"
    }

    fn title_bar(&self) -> Option<ViewFactory> {
        Some(Rc::new(|win, window, cx| {
            let win = win.clone();
            cx.new(|cx| window::TitleBar::new(&win, window, cx)).into()
        }))
    }

    fn settings_panes(&self) -> Vec<SettingsPane> {
        settings::panes()
    }

    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        let settings = cx.new(|cx| settings::SettingsHost::new(&win.key, window, cx));
        let notify = cx.new(|cx| notify::AgentNotifyHost::new(win, window, cx));
        vec![settings.into(), notify.into()]
    }
}
