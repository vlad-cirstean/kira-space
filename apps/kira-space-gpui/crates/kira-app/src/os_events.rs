//! What the system tells the app, passed on to the backend, and what the app tells the system back.
//! The only place that sets these hooks; the UI specs' host sets none.

use std::sync::{Arc, Mutex, PoisonError};

use gpui::{App, Application, SystemNotification};
use kira_backend::Backend;
use kira_core::view::PRODUCT;
use kira_wire::hostcall::{Notification, OsEvent, OsEventKind, WindowEvent, WindowState};

use crate::{platform, shortcut, window};

/// The bundle's `CFBundleIdentifier`.
const IDENTIFIER: &str = "com.kirathecat.kira-space";

/// Where the system's reports go. What arrives before the backend does is kept for it.
#[derive(Clone, Default)]
pub(crate) struct Reports(Arc<Mutex<Target>>);

#[derive(Default)]
struct Target {
    backend: Option<Arc<dyn Backend>>,
    waiting: Vec<OsEvent>,
}

impl Reports {
    fn target(&self) -> std::sync::MutexGuard<'_, Target> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn report(&self, event: OsEvent) {
        let mut target = self.target();
        match &target.backend {
            Some(backend) => backend.report_os(event),
            None => target.waiting.push(event),
        }
    }

    pub(crate) fn bind(&self, backend: Arc<dyn Backend>) {
        let mut target = self.target();
        for event in target.waiting.drain(..) {
            backend.report_os(event);
        }
        target.backend = Some(backend);
    }
}

/// The hooks GPUI takes before `run`: the system sends both while the app launches.
pub(crate) fn hook_launch(application: &Application, reports: Reports) {
    let opened = reports.clone();
    application.on_open_urls(move |urls| {
        let paths = file_paths(&urls);
        if !paths.is_empty() {
            opened.report(OsEvent {
                event: OsEventKind::FILES_OPENED,
                paths,
                ..OsEvent::default()
            });
        }
    });
    application.on_reopen(move |cx| {
        if !window::reopen(cx) {
            reports.report(OsEvent {
                event: OsEventKind::REOPEN,
                ..OsEvent::default()
            });
        }
    });
}

/// The rest, from the running app: wake, notification clicks, reduced motion and the global
/// shortcut.
pub fn watch(backend: Arc<dyn Backend>, cx: &mut App) {
    cx.set_app_identity(IDENTIFIER, PRODUCT);
    platform::watch_reduce_motion(cx);
    let woke = backend.clone();
    cx.on_system_wake(move |_| {
        woke.report_os(OsEvent {
            event: OsEventKind::WAKE,
            ..OsEvent::default()
        });
    })
    .detach();
    let clicked = backend.clone();
    cx.on_system_notification_response(move |response, _| {
        clicked.report_os(OsEvent {
            event: OsEventKind::NOTIFICATION_CLICK,
            id: response.tag.to_string(),
            ..OsEvent::default()
        });
    });
    shortcut::install(
        move |accelerator, _| {
            backend.report_window(WindowState {
                event: WindowEvent::SHORTCUT,
                accelerator: accelerator.to_owned(),
                ..WindowState::default()
            });
        },
        cx,
    );
}

/// Posts a note whose click comes back with its id. False where the system would drop it unseen.
/// GPUI has no field for the thread, so notes are not grouped.
pub fn show_notification(note: Notification, cx: &mut App) -> bool {
    if !platform::notifies() {
        return false;
    }
    cx.show_system_notification(SystemNotification {
        tag: note.id.into(),
        title: note.title.into(),
        body: note.body.into(),
        actions: Vec::new(),
    });
    true
}

/// Whether `exe` is the program of an app bundle, `<name>.app/Contents/MacOS/<exe>`.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn in_app_bundle(exe: &std::path::Path) -> bool {
    exe.parent().is_some_and(|dir| {
        let bundle = dir.ancestors().nth(2);
        dir.ends_with("Contents/MacOS")
            && bundle
                .and_then(|b| b.extension())
                .is_some_and(|e| e == "app")
    })
}

/// The paths of the `file://` URLs; other URLs name nothing to open.
fn file_paths(urls: &[String]) -> Vec<String> {
    urls.iter()
        .filter_map(|url| url::Url::parse(url).ok())
        .filter(|url| url.scheme() == "file")
        .filter_map(|url| url.to_file_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bundled_program_is_in_an_app_bundle() {
        let bundled = |exe: &str| in_app_bundle(exe.as_ref());
        assert!(bundled(
            "/Applications/Kira Space.app/Contents/MacOS/kira-space"
        ));
        assert!(!bundled("/work/target/release/kira-space"));
        assert!(!bundled("/work/Contents/MacOS/kira-space"));
        assert!(!bundled(
            "/Applications/Kira Space.app/Contents/Resources/kira-space"
        ));
    }

    #[test]
    fn only_file_urls_become_paths() {
        let urls = [
            "file:///work/a%20b/c%23.go",
            "https://example.com/x",
            "file://elsewhere/share",
            "not a url",
            "file:///tmp/%C3%A9",
        ]
        .map(String::from);
        assert_eq!(file_paths(&urls), ["/work/a b/c#.go", "/tmp/é"]);
    }
}
