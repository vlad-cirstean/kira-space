//! The only Objective-C calls of the app: what GPUI has no call for.

use std::sync::OnceLock;

use gpui::{App, Bounds, DisplayId, Pixels, Window, point, px, size};
use objc2::MainThreadMarker;
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_app_kit::{NSScreen, NSView, NSWindow};
use objc2_foundation::{NSRect, ns_string};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use kira_core::log;

use crate::geometry::Screen;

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

/// The panel with the app's name and version, as the bundle states them.
pub(crate) fn about(cx: &mut App) {
    cx.foreground_executor()
        .spawn(async move {
            // SAFETY: both messages take what is passed, on the main thread.
            unsafe {
                let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![&app, orderFrontStandardAboutPanel: None::<&AnyObject>];
            }
        })
        .detach();
}

/// Whether notifications reach the user: macOS drops those of a process outside an app bundle.
pub(crate) fn notifies() -> bool {
    // SAFETY: both messages take no argument, and either result may be kept.
    unsafe {
        let bundle: Retained<AnyObject> = msg_send![class!(NSBundle), mainBundle];
        let id: Option<Retained<AnyObject>> = msg_send![&bundle, bundleIdentifier];
        id.is_some()
    }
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

/// The height of the primary screen, which AppKit's bottom-left coordinates count from.
fn primary_height(screens: &[Retained<NSScreen>]) -> f64 {
    screens
        .first()
        .map_or(0., |screen| screen.frame().size.height)
}

fn flipped(rect: NSRect, primary_height: f64) -> Bounds<Pixels> {
    Bounds::new(
        point(
            px(rect.origin.x as f32),
            px((primary_height - rect.origin.y - rect.size.height) as f32),
        ),
        size(px(rect.size.width as f32), px(rect.size.height as f32)),
    )
}

fn all_screens() -> Vec<Retained<NSScreen>> {
    MainThreadMarker::new()
        .map(|marker| NSScreen::screens(marker).to_vec())
        .unwrap_or_default()
}

/// GPUI measures a screen's windows from that screen's own corner and names no screen origin, so
/// the screens come from AppKit, the primary one first.
pub(crate) fn screens(_: &App) -> Vec<Screen> {
    let screens = all_screens();
    let height = primary_height(&screens);
    screens
        .iter()
        .filter_map(|screen| {
            let number = screen
                .deviceDescription()
                .objectForKey(ns_string!("NSScreenNumber"))?;
            // SAFETY: the value of `NSScreenNumber` is an `NSNumber`.
            let id: u32 = unsafe { msg_send![&*number, unsignedIntValue] };
            Some(Screen {
                id: DisplayId::new(u64::from(id)),
                origin: flipped(screen.frame(), height).origin,
                visible: flipped(screen.visibleFrame(), height),
            })
        })
        .collect()
}

/// The window's rectangle from the primary screen's top left, as the backend stores it.
pub(crate) fn bounds(window: &Window) -> Bounds<Pixels> {
    match native(window) {
        Some(native) => flipped(native.frame(), primary_height(&all_screens())),
        None => window.bounds(),
    }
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
