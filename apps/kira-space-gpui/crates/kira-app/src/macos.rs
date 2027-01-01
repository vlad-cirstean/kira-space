//! The only Objective-C calls of the app: what GPUI has no call for.

use std::path::PathBuf;
use std::ptr::NonNull;

use block2::RcBlock;
use core_foundation_sys::base::CFRelease;
use core_foundation_sys::preferences::{
    CFPreferencesCopyAppValue, kCFPreferencesCurrentApplication,
};
use gpui::{App, ClipboardItem, DisplayId, Image, ImageFormat, Pixels, Point, Window, point, px};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypePNG,
    NSPasteboardWriting, NSView, NSWindow, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_core_graphics::CGDisplayBounds;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSNotification, NSNumber, NSString, NSURL, NSUserDefaults,
};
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

/// Puts `images` on the clipboard. One goes through GPUI; several, which are PNG screenshots, take
/// one pasteboard item each.
pub(crate) fn copy_images(
    format: ImageFormat,
    mut images: Vec<(PathBuf, Vec<u8>)>,
    cx: &mut App,
) -> bool {
    if images.len() > 1 {
        return write_images(&NSPasteboard::generalPasteboard(), &images);
    }
    if let Some((_, bytes)) = images.pop() {
        cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(format, bytes)));
    }
    true
}

/// One item per PNG, in order: the image and its file's address. The items are built before the
/// pasteboard is cleared.
fn write_images(pasteboard: &NSPasteboard, images: &[(PathBuf, Vec<u8>)]) -> bool {
    let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = images
        .iter()
        .filter_map(|(path, png)| {
            let url =
                NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?)).absoluteString()?;
            let item = NSPasteboardItem::new();
            // SAFETY: both are constants of AppKit.
            let (image_type, url_type) = unsafe { (NSPasteboardTypePNG, NSPasteboardTypeFileURL) };
            let set = item.setData_forType(&NSData::with_bytes(png), image_type)
                && item.setString_forType(&url, url_type);
            set.then(|| ProtocolObject::from_retained(item))
        })
        .collect();
    if items.len() != images.len() {
        return false;
    }
    pasteboard.clearContents();
    pasteboard.writeObjects(&NSArray::from_retained_slice(&items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_images_keep_their_order_on_a_private_pasteboard() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        let images = [
            (PathBuf::from("/tmp/one.png"), vec![1_u8, 2]),
            (PathBuf::from("/tmp/two.png"), vec![3_u8]),
        ];
        assert!(write_images(&pasteboard, &images));
        let items = pasteboard.pasteboardItems().expect("items");
        let found: Vec<(Vec<u8>, String)> = items
            .iter()
            .map(|item| {
                // SAFETY: both are constants of AppKit.
                let (image_type, url_type) =
                    unsafe { (NSPasteboardTypePNG, NSPasteboardTypeFileURL) };
                let png = item.dataForType(image_type).expect("image").to_vec();
                (
                    png,
                    item.stringForType(url_type).expect("address").to_string(),
                )
            })
            .collect();
        let want = [(vec![1, 2], "one.png"), (vec![3], "two.png")];
        assert_eq!(found.len(), want.len());
        for ((png, url), (bytes, name)) in found.iter().zip(want) {
            assert_eq!(png, &bytes);
            assert!(url.starts_with("file://") && url.ends_with(name), "{url}");
        }
    }
}
