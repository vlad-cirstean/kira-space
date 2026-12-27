//! The desktop's reduced-motion preference, followed live as the web's media query is. The twin of
//! `macos.rs::watch_reduce_motion`.

use ashpd::desktop::settings::{ReducedMotion, Settings};
use futures_util::StreamExt as _;
use gpui::{App, AsyncApp};
use kira_core::log;

/// GNOME's own switch, which WebKitGTK follows and older portals carry alone.
const INTERFACE: &str = "org.gnome.desktop.interface";
const ANIMATIONS: &str = "enable-animations";

pub(crate) fn watch(cx: &mut App) {
    cx.spawn(async move |cx| {
        if let Err(error) = follow(cx).await {
            log::warn(
                "motion",
                "cannot read the reduced-motion setting",
                Some(&error.to_string()),
            );
        }
    })
    .detach();
}

/// Sets GPUI's flag from the settings portal, at once and at every change of it.
async fn follow(cx: &mut AsyncApp) -> Result<(), ashpd::Error> {
    let settings = Settings::new().await?;
    // Subscribed before the first read, so no change falls between them.
    let mut changes = std::pin::pin!(settings.receive_setting_changed().await?);
    loop {
        // A desktop with neither key asks for nothing.
        let reduce = settings
            .reduced_motion()
            .await
            .is_ok_and(|motion| motion == ReducedMotion::ReducedMotion)
            || settings
                .read::<bool>(INTERFACE, ANIMATIONS)
                .await
                .is_ok_and(|animations| !animations);
        cx.update(|cx| cx.set_reduce_motion(reduce));
        loop {
            let Some(change) = changes.next().await else {
                return Ok(());
            };
            if matches!(change.key(), "reduced-motion" | ANIMATIONS) {
                break;
            }
        }
    }
}
