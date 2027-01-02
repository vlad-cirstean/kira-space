//! The calls the backend makes to the desktop shell.

use std::sync::Arc;

use kira_wire::{Json, Method, hostcall};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::guard::guard;
use crate::message::WireError;

pub use kira_wire::codes;

pub type HostResult<R> = Result<R, WireError>;

/// Whether a host call goes between the halves of the backend, not to the desktop: `door.<Name>`
/// or `Door<Group>.<Method>`.
pub fn is_door_call(method: &str) -> bool {
    method.starts_with("door.") || method.starts_with("Door")
}

/// Ends the wait of host calls made through [`HostCalls::cancellable`]. Clones are one signal.
#[derive(Clone)]
pub struct HostCancel {
    keep: async_channel::Sender<()>,
    ended: async_channel::Receiver<()>,
}

impl Default for HostCancel {
    fn default() -> Self {
        // Nothing is ever sent: closing it is the signal.
        let (keep, ended) = async_channel::bounded(1);
        Self { keep, ended }
    }
}

impl HostCancel {
    pub fn cancel(&self) {
        self.keep.close();
    }

    pub fn is_cancelled(&self) -> bool {
        self.keep.is_closed()
    }

    /// Ends once cancelled.
    pub async fn cancelled(&self) {
        // It fails once closed, which is the only way it returns.
        self.ended.recv().await.ok();
    }
}

/// Answers the door calls of a backend. Each runs on a thread of its own and may block.
pub trait DoorCalls: Send + Sync + 'static {
    /// `cancel` gives the call up: end the work and answer soon, with what it got so far. The
    /// answer of a cancelled door call is still sent, unlike a host call's.
    fn answer(&self, method: &str, args: Json, cancel: &HostCancel) -> HostResult<Json>;
}

pub(crate) fn wire_error(code: &str, message: impl Into<String>) -> WireError {
    WireError {
        code: code.into(),
        message: message.into(),
        details: None,
    }
}

pub(crate) fn run<A: DeserializeOwned, R: Serialize>(
    _method: Method<A, R>,
    args: Json,
    call: impl FnOnce(A) -> HostResult<R>,
) -> HostResult<Json> {
    let args = kira_wire::decode(args)
        .map_err(|error| wire_error(codes::BAD_REQUEST, error.to_string()))?;
    serde_json::to_value(call(args)?)
        .map_err(|error| wire_error(codes::INTERNAL, error.to_string()))
}

macro_rules! host_calls {
    ($($method:ident => $name:ident($args:ident) -> $result:ident;)*) => {
        /// One method per host call. Each runs on a thread of its own and may block, for a dialog
        /// or a hop to the UI thread; the answer of a cancelled call is dropped.
        pub trait HostCalls: Send + Sync + 'static {
            $(fn $name(&self, args: hostcall::$args) -> HostResult<hostcall::$result>;)*

            /// A handle whose calls `cancel` ends, for a server that can take a call back.
            fn cancellable(&self, _: &HostCancel) -> Option<Arc<dyn HostCalls>> {
                None
            }
        }

        fn dispatch(calls: &dyn HostCalls, method: &str, args: Json) -> HostResult<Json> {
            $(
                if method == hostcall::$method.name() {
                    return run(hostcall::$method, args, |args| calls.$name(args));
                }
            )*
            Err(wire_error(codes::UNKNOWN_METHOD, format!("unknown host call {method}")))
        }

        impl HostCalls for crate::server::RemoteHost {
            $(
                fn $name(&self, args: hostcall::$args) -> HostResult<hostcall::$result> {
                    self.ask(hostcall::$method, args)
                }
            )*

            fn cancellable(&self, cancel: &HostCancel) -> Option<Arc<dyn HostCalls>> {
                Some(Arc::new(self.until(cancel)))
            }
        }

        #[cfg(any(test, feature = "fake"))]
        impl HostCalls for crate::fake::FakeHost {
            $(
                fn $name(&self, args: hostcall::$args) -> HostResult<hostcall::$result> {
                    self.handle(hostcall::$method, args)
                }
            )*
        }
    };
}

host_calls! {
    DIALOG_SAVE_FILE => dialog_save_file(SaveFileArgs) -> PathResult;
    DIALOG_OPEN_FILE => dialog_open_file(OpenFileArgs) -> PathResult;
    DIALOG_OPEN_FILES => dialog_open_files(OpenFileArgs) -> PathsResult;
    DIALOG_OPEN_DIRECTORY => dialog_open_directory(OpenDirectoryArgs) -> PathResult;
    DIALOG_CONFIRM_NEW_KEY => dialog_confirm_new_key(Empty) -> ConfirmResult;
    CLIPBOARD_TEXT => clipboard_text(Empty) -> ClipboardTextResult;
    CLIPBOARD_SET_IMAGE => clipboard_set_image(SetImageArgs) -> Empty;
    BROWSER_OPEN_URL => browser_open_url(UrlArgs) -> Empty;
    FILE_OPEN => file_open(PathArgs) -> Empty;
    FILE_REVEAL => file_reveal(PathArgs) -> Empty;
    WINDOW_OPEN => window_open(WindowOpenArgs) -> Empty;
    WINDOW_CLOSE => window_close(WindowKeyArgs) -> WindowResult;
    WINDOW_RAISE => window_raise(WindowKeyArgs) -> WindowResult;
    WINDOW_SET_TITLE => window_set_title(WindowTitleArgs) -> WindowResult;
    SHORTCUT_REGISTER => shortcut_register(ShortcutArgs) -> Empty;
    SHORTCUT_UNREGISTER => shortcut_unregister(ShortcutArgs) -> Empty;
    NOTIFY_SHOW => notify_show(Notification) -> Empty;
    NOTIFY_CLEAR => notify_clear(NotifyClearArgs) -> Empty;
    APP_EXIT => app_exit(Empty) -> Empty;
}

/// Runs one host call. A panic in the server is an answer too, so the backend never waits for it.
pub(crate) fn answer(calls: Option<&dyn HostCalls>, method: &str, args: Json) -> HostResult<Json> {
    let Some(calls) = calls else {
        return Err(wire_error(codes::UNAVAILABLE, "no host call server"));
    };
    guard(method, || dispatch(calls, method, args)).unwrap_or_else(Err)
}

/// [`answer`] for a door call.
pub(crate) fn answer_door(
    doors: Option<&dyn DoorCalls>,
    method: &str,
    args: Json,
    cancel: &HostCancel,
) -> HostResult<Json> {
    let Some(doors) = doors else {
        return Err(wire_error(codes::UNAVAILABLE, "no door call server"));
    };
    guard(method, || doors.answer(method, args, cancel)).unwrap_or_else(Err)
}
