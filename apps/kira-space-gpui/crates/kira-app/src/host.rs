//! The calls the backend makes to the desktop. A call without an implementation answers
//! `E_UNAVAILABLE`: none succeeds silently.

use kira_backend::message::WireError;
use kira_backend::{HostCalls, HostResult, codes};
use kira_wire::hostcall::{
    ClipboardTextResult, Empty, Notification, NotifyClearArgs, OpenDirectoryArgs, OpenFileArgs,
    PathArgs, PathResult, PathsResult, SaveFileArgs, SetImageArgs, ShortcutArgs, UrlArgs,
    WindowKeyArgs, WindowOpenArgs, WindowResult, WindowTitleArgs,
};

pub(crate) struct Host {
    exit: async_channel::Sender<()>,
}

impl Host {
    pub(crate) fn new(exit: async_channel::Sender<()>) -> Self {
        Self { exit }
    }
}

macro_rules! unavailable {
    ($($name:ident($args:ident) -> $result:ident;)*) => {
        $(
            fn $name(&self, _: $args) -> HostResult<$result> {
                Err(WireError {
                    code: codes::UNAVAILABLE.into(),
                    message: concat!(stringify!($name), " is not built yet").into(),
                    details: None,
                })
            }
        )*
    };
}

impl HostCalls for Host {
    unavailable! {
        dialog_save_file(SaveFileArgs) -> PathResult;
        dialog_open_file(OpenFileArgs) -> PathResult;
        dialog_open_files(OpenFileArgs) -> PathsResult;
        dialog_open_directory(OpenDirectoryArgs) -> PathResult;
        clipboard_text(Empty) -> ClipboardTextResult;
        clipboard_set_image(SetImageArgs) -> Empty;
        browser_open_url(UrlArgs) -> Empty;
        file_open(PathArgs) -> Empty;
        file_reveal(PathArgs) -> Empty;
        window_open(WindowOpenArgs) -> Empty;
        window_close(WindowKeyArgs) -> WindowResult;
        window_raise(WindowKeyArgs) -> WindowResult;
        window_set_title(WindowTitleArgs) -> WindowResult;
        shortcut_register(ShortcutArgs) -> Empty;
        shortcut_unregister(ShortcutArgs) -> Empty;
        notify_show(Notification) -> Empty;
        notify_clear(NotifyClearArgs) -> Empty;
    }

    fn app_exit(&self, _: Empty) -> HostResult<Empty> {
        // A full channel already holds the request.
        self.exit.try_send(()).ok();
        Ok(Empty::default())
    }
}
