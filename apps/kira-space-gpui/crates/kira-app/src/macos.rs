//! The only Objective-C calls of the app: what GPUI has no call for.

use std::sync::OnceLock;

use gpui::{App, DisplayId, Pixels, Point, Window, point, px};
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use objc2_app_kit::{NSView, NSWindow};
use objc2_core_graphics::CGDisplayBounds;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use kira_core::log;

use crate::os_events::in_app_bundle;

/// The `NSWindow` of a GPUI window.
fn native(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: the handle holds the window's live `NSView`, and this runs on the main thread.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

/// Whether notifications reach the user: macOS drops those of a process outside an app bundle.
pub(crate) fn notifies() -> bool {
    std::env::current_exe().is_ok_and(|exe| in_app_bundle(&exe))
}

/// Takes the window off the screen and out of the Dock; activating it brings it back.
pub(crate) fn hide(window: &mut Window, cx: &mut App) {
    let Some(native) = native(window) else {
        log::error("window", "no native window to hide", None);
        return;
    };
    // AppKit calls its delegate from inside `orderOut:`, which would borrow the app again.
    cx.foreground_executor()
        .spawn(async move { native.orderOut(None) })
        .detach();
}

/// Where `display`'s top left is, from the primary screen's top left: GPUI measures a screen's
/// windows and its visible part from that screen's own corner.
pub(crate) fn display_origin(display: DisplayId) -> Point<Pixels> {
    // The id GPUI gives a display is its `CGDirectDisplayID`.
    let origin = CGDisplayBounds(u64::from(display) as u32).origin;
    point(px(origin.x as f32), px(origin.y as f32))
}

/// Answers AppKit's question whether the app may end now; a `false` must have asked the backend.
type Terminate = Box<dyn Fn() -> bool + Send + Sync>;

static TERMINATE: OnceLock<Terminate> = OnceLock::new();

const TERMINATE_CANCEL: usize = 0;
const TERMINATE_NOW: usize = 1;

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    if TERMINATE.get().is_none_or(|may| may()) {
        TERMINATE_NOW
    } else {
        TERMINATE_CANCEL
    }
}

/// Holds Dock Quit and logout while `may` says no: GPUI's delegate has no
/// `applicationShouldTerminate:`. Call before the app runs. A GPUI change that breaks this is
/// logged and leaves the app running without the hold.
pub(crate) fn hold_terminate(may: Terminate) {
    let Some(class) = AnyClass::get(c"GPUIApplicationDelegate") else {
        log::error(
            "quit",
            "no GPUI application delegate, Dock Quit is not held",
            None,
        );
        return;
    };
    let selector = sel!(applicationShouldTerminate:);
    if class.instance_method(selector).is_some() {
        log::error(
            "quit",
            "GPUI answers applicationShouldTerminate: itself",
            None,
        );
        return;
    }
    if TERMINATE.set(may).is_err() {
        return;
    }
    // SAFETY: the function matches the selector's signature, `NSUInteger (id, SEL, id)`, which is
    // what the type string says, and the class has no method of that name.
    let added = unsafe {
        class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            selector,
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize,
                Imp,
            >(should_terminate),
            c"Q@:@".as_ptr(),
        )
    };
    if !added.as_bool() {
        log::error("quit", "cannot add applicationShouldTerminate:", None);
    }
}
