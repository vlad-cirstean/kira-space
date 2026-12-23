//! The app update: the polled status, the dialog, the one popup per new target, and app info.

use gpui::{App, Context};
use kira_backend::CallError;
use kira_query::client;
use kira_wire::bridge::{
    APP_SERVICE_INFO, AppInfo, PROMPTS_SERVICE_DISMISS, PROMPTS_SERVICE_RAISE,
    UPDATE_SERVICE_CANCEL_INSTALL, UPDATE_SERVICE_CHECK, UPDATE_SERVICE_INSTALL_UPDATE,
    UpdateStatus,
};
use kira_wire::prompts::{IdArgs, Kind, RaiseArgs};

use crate::behaviour::action::AsyncAction;
use crate::log;
use crate::persisted::Persisted;

/// Shared by every window through the stored value: Later in one silences all.
pub const DISMISSED_KEY: &str = "kira.appUpdate.dismissedVersion";

/// What the status or dismissal change asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Popup {
    None,
    /// Raise the routed update popup for this target version.
    Raise(String),
    /// The target is dismissed: close the dialog.
    CloseDialog,
}

#[derive(Default)]
pub struct AppUpdate {
    /// The last good status; a failed poll keeps it.
    status: Option<UpdateStatus>,
    pub dialog_open: bool,
    pub check_requested: bool,
    dismissed: String,
    install: AsyncAction,
    check: AsyncAction,
}

impl AppUpdate {
    pub fn load_dismissed(&mut self, cx: &App) {
        self.dismissed = Persisted::read(DISMISSED_KEY, cx).unwrap_or_default();
    }

    pub fn set_status(&mut self, status: UpdateStatus) {
        self.status = Some(status);
    }

    pub fn available(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.update_available)
    }

    pub fn current_version(&self) -> &str {
        self.status.as_ref().map_or("", |s| &s.current_version)
    }

    pub fn target_version(&self) -> &str {
        self.status.as_ref().map_or("", |s| &s.target_version)
    }

    pub fn newest_version(&self) -> &str {
        self.status.as_ref().map_or("", |s| &s.newest_version)
    }

    pub fn install_log_path(&self) -> &str {
        self.status.as_ref().map_or("", |s| &s.install_log_path)
    }

    /// The update steps through a minor before the newest one.
    pub fn stepped(&self) -> bool {
        self.available()
            && !self.newest_version().is_empty()
            && self.newest_version() != self.target_version()
    }

    pub fn installing(&self) -> bool {
        self.install.pending()
    }

    /// A cancelled install is no error.
    pub fn install_error(&self) -> Option<&str> {
        match self.install.cause() {
            Some(CallError::Remote(wire)) if wire.code == "E_CANCELLED" => None,
            _ => self.install.error(),
        }
    }

    pub fn checking(&self) -> bool {
        self.check.pending()
    }

    pub fn check_error(&self) -> Option<&str> {
        self.check.error()
    }

    /// One popup per new target, in one window; skipped while installing so the dialog stays.
    /// Call when the status or the dismissal changes.
    pub fn popup(&self) -> Popup {
        if self.installing() {
            return Popup::None;
        }
        let target = self.target_version();
        if self.available() && target != self.dismissed && !self.dialog_open {
            Popup::Raise(target.to_owned())
        } else if self.dismissed == target {
            Popup::CloseDialog
        } else {
            Popup::None
        }
    }

    /// Applies [`AppUpdate::popup`] and raises the routed popup. Best effort: the status bar item
    /// still opens the dialog.
    pub fn apply_popup(&mut self, cx: &mut Context<Self>) {
        match self.popup() {
            Popup::None => {}
            Popup::CloseDialog => {
                self.dialog_open = false;
                cx.notify();
            }
            Popup::Raise(target) => fire(
                PROMPTS_SERVICE_RAISE,
                (RaiseArgs {
                    kind: Kind::UPDATE,
                    r#ref: target,
                },),
                cx,
            ),
        }
    }

    /// Reads the status once; the caller polls hourly.
    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let call = client::call(kira_wire::bridge::UPDATE_SERVICE_STATUS, [], cx);
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(status) => {
                this.update(cx, |this, cx| {
                    this.set_status(status);
                    this.apply_popup(cx);
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn("appUpdate", "status poll failed", Some(&error)),
        })
        .detach();
    }

    pub fn open_dialog(&mut self, cx: &mut Context<Self>) {
        self.check.reset();
        self.dialog_open = true;
        cx.notify();
    }

    /// Asks for a fresh check and shows its outcome in the dialog.
    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.installing() {
            return;
        }
        self.check_requested = true;
        self.dialog_open = true;
        let call = client::call(UPDATE_SERVICE_CHECK, [], cx);
        self.check.run(
            cx,
            |this: &mut Self| &mut this.check,
            async move { call.wait().await },
            |status, this, _| this.set_status(status),
        );
    }

    /// Closes the dialog; with an update pending, silences this target everywhere.
    pub fn later(&mut self, cx: &mut Context<Self>) {
        if self.installing() {
            return;
        }
        self.check.reset();
        if !self.available() {
            self.dialog_open = false;
            self.check_requested = false;
            cx.notify();
            return;
        }
        let target = self.target_version().to_owned();
        self.dismissed.clone_from(&target);
        self.dialog_open = false;
        if let Err(error) = Persisted::write(DISMISSED_KEY, &self.dismissed, cx) {
            log::warn("appUpdate", "cannot save dismissal", Some(&error));
        }
        // A stale popup in another window closes with its own Later.
        fire(
            PROMPTS_SERVICE_DISMISS,
            (IdArgs {
                id: format!("update:{target}"),
            },),
            cx,
        );
        cx.notify();
    }

    /// A successful install quits this process shortly after it replies.
    pub fn install(&mut self, cx: &mut Context<Self>) {
        let call = client::call(UPDATE_SERVICE_INSTALL_UPDATE, [], cx);
        self.install.run(
            cx,
            |this: &mut Self| &mut this.install,
            async move { call.wait().await },
            |(), _, _| {},
        );
    }

    pub fn cancel_install(&self, cx: &App) {
        fire(UPDATE_SERVICE_CANCEL_INSTALL, [], cx);
    }
}

fn fire<A: serde::Serialize, R: serde::de::DeserializeOwned + 'static>(
    method: kira_wire::Method<A, R>,
    args: A,
    cx: &App,
) {
    let call = client::call(method, args, cx);
    cx.spawn(async move |_| {
        if let Err(error) = call.wait().await {
            log::warn("appUpdate", "call failed", Some(&error));
        }
    })
    .detach();
}

/// Build and runtime info for About.
#[derive(Default)]
pub struct AppInfoState {
    pub info: Option<AppInfo>,
}

impl AppInfoState {
    pub fn load(&mut self, cx: &mut Context<Self>) {
        let call = client::call(APP_SERVICE_INFO, [], cx);
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(info) => {
                this.update(cx, |this, cx| {
                    this.info = Some(info);
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn("appInfo", "cannot load app info", Some(&error)),
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(available: bool, target: &str, dismissed: &str) -> AppUpdate {
        let mut update = AppUpdate::default();
        update.set_status(UpdateStatus {
            update_available: available,
            target_version: target.into(),
            newest_version: "9.9.9".into(),
            ..UpdateStatus::default()
        });
        update.dismissed = dismissed.into();
        update
    }

    #[test]
    fn popup_raises_once_per_undismissed_target_and_closes_a_dismissed_one() {
        assert_eq!(
            with(true, "1.2.0", "").popup(),
            Popup::Raise("1.2.0".into())
        );
        assert_eq!(
            with(true, "1.2.0", "1.1.0").popup(),
            Popup::Raise("1.2.0".into())
        );
        assert_eq!(with(true, "1.2.0", "1.2.0").popup(), Popup::CloseDialog);
        assert_eq!(with(false, "1.2.0", "1.0.0").popup(), Popup::None);
        let mut open = with(true, "1.2.0", "");
        open.dialog_open = true;
        assert_eq!(open.popup(), Popup::None);
    }

    #[test]
    fn stepped_only_when_the_newest_differs_from_the_target() {
        assert!(with(true, "1.2.0", "").stepped());
        assert!(!with(false, "1.2.0", "").stepped());
    }
}
