//! The window: a row of buttons and a text block with every result. No secret is ever put in it.

use std::cell::OnceCell;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSButton, NSModalResponseOK,
    NSOpenPanel, NSScrollView, NSTextView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSPoint, NSRect, NSSize, NSString};

use trial_mac::{
    APP_ACCOUNT, APP_SERVICE, KEY_LEN, Key, TRIAL_ACCOUNT, TRIAL_SERVICE, keychain, touchid, vault,
};

thread_local! {
    static LOG: OnceCell<Retained<NSTextView>> = const { OnceCell::new() };
}

/// The app's key once read, so choosing a file does not prompt again.
static KEY: Mutex<Option<Arc<Key>>> = Mutex::new(None);

/// Appends a line to the text block, from any thread.
fn say(line: String) {
    DispatchQueue::main().exec_async(move || {
        LOG.with(|log| {
            if let Some(view) = log.get() {
                let text = view.string().to_string();
                view.setString(&NSString::from_str(&format!("{text}{line}\n")));
            }
        });
    });
}

/// A prompt may stay open for long, so no action runs on the main thread.
fn work(action: impl FnOnce() + Send + 'static) {
    std::thread::spawn(action);
}

fn sibling(name: &str) -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(name);
    path.is_file().then_some(path)
}

/// Runs a program of the bundle and shows what it printed.
fn run_sibling(label: &str, name: &str, args: &[&str]) -> bool {
    let Some(path) = sibling(name) else {
        say(format!("{label}: not built"));
        return false;
    };
    let start = Instant::now();
    match Command::new(path).args(args).output() {
        Ok(out) => {
            let text = [out.stdout, out.stderr].concat();
            say(format!(
                "{label}: {} in {:?}\n{}",
                out.status,
                start.elapsed(),
                String::from_utf8_lossy(&text).trim_end()
            ));
            out.status.success()
        }
        Err(e) => {
            say(format!("{label}: {e}"));
            false
        }
    }
}

fn read_app_key() -> Option<Arc<Key>> {
    let start = Instant::now();
    let read = keychain::read(APP_SERVICE, APP_ACCOUNT);
    let took = start.elapsed();
    let key = match read {
        Ok(key) => {
            say(format!("app key: found, {KEY_LEN} bytes, {took:?}"));
            Some(Arc::new(key))
        }
        Err(e) => {
            say(format!("app key: {e}, {took:?}"));
            None
        }
    };
    KEY.lock().expect("lock").clone_from(&key);
    key
}

fn count(path: PathBuf) {
    let held = KEY.lock().expect("lock").clone();
    let Some(key) = held.or_else(read_app_key) else {
        return;
    };
    match vault::count(&path, &key) {
        Ok(count) => say(count.to_string()),
        Err(e) => say(format!("database: {e}")),
    }
}

define_class!(
    // SAFETY: `NSObject` has no subclassing rules and the class holds no state.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Actions;

    impl Actions {
        #[unsafe(method(readKey:))]
        fn read_key(&self, _: Option<&AnyObject>) {
            work(|| {
                read_app_key();
            });
        }

        #[unsafe(method(chooseCopy:))]
        fn choose_copy(&self, _: Option<&AnyObject>) {
            let panel = NSOpenPanel::openPanel(self.mtm());
            if panel.runModal() != NSModalResponseOK {
                return;
            }
            if let Some(path) = panel.URL().and_then(|url| url.path()) {
                let path = PathBuf::from(path.to_string());
                work(move || count(path));
            }
        }

        #[unsafe(method(testItem:))]
        fn test_item(&self, _: Option<&AnyObject>) {
            // The Go program makes the item, so this app is not on its access list.
            work(|| {
                if !run_sibling("make test item", "trial-keymaker", &["make"]) {
                    return;
                }
                let start = Instant::now();
                match keychain::read(TRIAL_SERVICE, TRIAL_ACCOUNT) {
                    Ok(_) => say(format!("test item: read, {:?}", start.elapsed())),
                    Err(e) => say(format!("test item: {e}, {:?}", start.elapsed())),
                }
            });
        }

        #[unsafe(method(readThroughGo:))]
        fn read_through_go(&self, _: Option<&AnyObject>) {
            // The test item, made by one Go program and read by another.
            work(|| {
                if run_sibling("make test item", "trial-keymaker", &["make"]) {
                    run_sibling("read through Go", "trial-keyreader", &["read"]);
                }
            });
        }

        #[unsafe(method(removeTestItem:))]
        fn remove_test_item(&self, _: Option<&AnyObject>) {
            work(|| {
                run_sibling("remove test item", "trial-keymaker", &["remove"]);
            });
        }

        #[unsafe(method(touchId:))]
        fn touch_id(&self, _: Option<&AnyObject>) {
            work(|| {
                let start = Instant::now();
                let outcome = touchid::evaluate("try Touch ID from Rust");
                say(format!("touch id: {outcome:?} after {:?}", start.elapsed()));
            });
        }

        #[unsafe(method(shell:))]
        fn shell(&self, _: Option<&AnyObject>) {
            work(|| {
                run_sibling("shell", "trial-shell", &[]);
            });
        }
    }
);

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let style =
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
    // SAFETY: the window is kept in `window` for the life of the app.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect(0.0, 0.0, 980.0, 480.0),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: closing must not free what `window` still owns.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("Kira Trial"));
    let content = window.contentView().expect("content view");

    // SAFETY: `init` of a plain `NSObject` subclass.
    let actions: Retained<Actions> = unsafe { msg_send![Actions::alloc(mtm), init] };
    let buttons: [(&str, Sel); 7] = [
        ("Read key", sel!(readKey:)),
        ("Read key through Go", sel!(readThroughGo:)),
        ("Choose copy", sel!(chooseCopy:)),
        ("Test item", sel!(testItem:)),
        ("Remove test item", sel!(removeTestItem:)),
        ("Touch ID", sel!(touchId:)),
        ("Shell", sel!(shell:)),
    ];
    for (i, (title, action)) in buttons.into_iter().enumerate() {
        // SAFETY: `actions` implements each selector and lives as long as the app.
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&actions),
                Some(action),
                mtm,
            )
        };
        button.setFrame(rect(10.0 + 138.0 * i as f64, 440.0, 136.0, 30.0));
        content.addSubview(&button);
    }

    let scroll =
        NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(10.0, 10.0, 960.0, 420.0));
    let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, 960.0, 420.0));
    text.setEditable(false);
    scroll.setDocumentView(Some(&text));
    scroll.setHasVerticalScroller(true);
    content.addSubview(&scroll);
    LOG.with(|log| log.set(text).expect("set once"));

    window.center();
    window.makeKeyAndOrderFront(None);
    app.activate();
    app.run();
}
