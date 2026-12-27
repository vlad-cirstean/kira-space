//! The only Objective-C calls of the app: what GPUI has no call for.

use std::ptr::NonNull;

use block2::RcBlock;
use core_foundation_sys::base::CFRelease;
use core_foundation_sys::preferences::{
    CFPreferencesCopyAppValue, kCFPreferencesCurrentApplication,
};
use gpui::{App, DisplayId, Pixels, Point, Window, point, px};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSView, NSWindow, NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_core_graphics::CGDisplayBounds;
use objc2_foundation::{NSDictionary, NSNotification, NSNumber, NSString, NSUserDefaults};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use kira_core::log;

use crate::os_events::in_app_bundle;

/// Turns macOS stem thickening off for this app: GPUI thickens glyphs by luminance unless
/// `AppleFontSmoothing` reads as 0, which leaves light text on dark heavy. A registered default is
/// searched last and never saved, so a value the user set wins. Call before the first glyph.
pub(crate) fn plain_text_weight() {
    let key = NSString::from_str("AppleFontSmoothing");
    let off = NSNumber::new_isize(0);
    let off: &AnyObject = &off;
    let defaults = NSDictionary::from_slices(&[&*key], &[off]);
    // SAFETY: the value is a number, a property list type as registration takes.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
    // Read back through GPUI's own call: nothing documents that it sees a registered default.
    // SAFETY: `NSString` is toll-free bridged to `CFString`, and a value returned is owned here.
    unsafe {
        let name = Retained::as_ptr(&key).cast();
        let value = CFPreferencesCopyAppValue(name, kCFPreferencesCurrentApplication);
        if value.is_null() {
            log::warn(
                "window",
                "AppleFontSmoothing is not set, text stays thickened",
                None,
            );
        } else {
            CFRelease(value);
        }
    }
}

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

/// Sets GPUI's flag from the accessibility display options, at once and at every change of them.
pub(crate) fn watch_reduce_motion(cx: &mut App) {
    fn reduce() -> bool {
        NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
    let (sent, received) = async_channel::unbounded::<()>();
    let changed = RcBlock::new(move |_: NonNull<NSNotification>| {
        sent.try_send(()).ok();
    });
    // SAFETY: the block takes the notification it is declared with and captures only a sender; the
    // centre keeps it for the life of the process.
    unsafe {
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                None,
                &changed,
            );
    }
    cx.set_reduce_motion(reduce());
    cx.spawn(async move |cx| {
        while received.recv().await.is_ok() {
            cx.update(|cx| cx.set_reduce_motion(reduce()));
        }
    })
    .detach();
}
