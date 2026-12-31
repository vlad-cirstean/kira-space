//! The calls the backend makes to the desktop shell.

use kira_wire::{Json, Method, hostcall};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::guard::guard;
use crate::message::WireError;

/// The `ipcerr` codes this crate produces.
pub mod codes {
    pub const BAD_REQUEST: &str = "E_BAD_REQUEST";
    pub const INTERNAL: &str = "E_INTERNAL";
    pub const TOO_LARGE: &str = "E_TOO_LARGE";
    pub const UNAVAILABLE: &str = "E_UNAVAILABLE";
    pub const UNKNOWN_METHOD: &str = "E_UNKNOWN_METHOD";
}

pub type HostResult<R> = Result<R, WireError>;

/// Whether a host call goes between the halves of the backend, not to the desktop: `door.<Name>`
/// or `Door<Group>.<Method>`.
pub fn is_door_call(method: &str) -> bool {
    method.starts_with("door.") || method.starts_with("Door")
}

/// Answers the door calls of a backend. Each runs on a thread of its own and may block.
pub trait DoorCalls: Send + Sync + 'static {
    fn answer(&self, method: &str, args: Json) -> HostResult<Json>;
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
) -> HostResult<Json> {
    let Some(doors) = doors else {
        return Err(wire_error(codes::UNAVAILABLE, "no door call server"));
    };
    guard(method, || doors.answer(method, args)).unwrap_or_else(Err)
}
