use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Method;
use crate::appstorage;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Empty {}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SaveFileArgs {
    pub directory: String,
    pub filename: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpenFileArgs {
    pub title: String,
    #[serde(rename = "filterName")]
    pub filter_name: String,
    #[serde(rename = "filterPattern")]
    pub filter_pattern: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpenDirectoryArgs {
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PathResult {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PathsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfirmResult {
    pub confirmed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ClipboardTextResult {
    pub text: String,
    pub ok: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SetImageArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct UrlArgs {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PathArgs {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WindowKind(pub Cow<'static, str>);

impl WindowKind {
    pub const NORMAL: Self = Self(Cow::Borrowed("normal"));
    pub const TORN: Self = Self(Cow::Borrowed("torn"));
    pub const KEYED: Self = Self(Cow::Borrowed("keyed"));
    pub const POPUP: Self = Self(Cow::Borrowed("popup"));
    pub const PROOF: Self = Self(Cow::Borrowed("proof"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WindowOpenArgs {
    pub kind: WindowKind,
    pub record: appstorage::WindowRecord,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WindowKeyArgs {
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WindowTitleArgs {
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WindowResult {
    pub found: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ShortcutArgs {
    pub accelerator: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Notification {
    pub id: String,
    pub title: String,
    pub body: String,
    pub thread: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub data: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct NotifyClearArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WindowEvent(pub Cow<'static, str>);

impl WindowEvent {
    pub const OPENED: Self = Self(Cow::Borrowed("opened"));
    pub const FOCUSED: Self = Self(Cow::Borrowed("focused"));
    pub const BLURRED: Self = Self(Cow::Borrowed("blurred"));
    pub const BOUNDS: Self = Self(Cow::Borrowed("bounds"));
    pub const HIDDEN: Self = Self(Cow::Borrowed("hidden"));
    pub const SHOWN: Self = Self(Cow::Borrowed("shown"));
    pub const CLOSING: Self = Self(Cow::Borrowed("closing"));
    pub const CLOSED: Self = Self(Cow::Borrowed("closed"));
    pub const SHORTCUT: Self = Self(Cow::Borrowed("shortcut"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WindowState {
    pub event: WindowEvent,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<appstorage::WindowBounds>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accelerator: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CloseAction(pub Cow<'static, str>);

impl CloseAction {
    pub const HELD: Self = Self(Cow::Borrowed("held"));
    pub const HIDE: Self = Self(Cow::Borrowed("hide"));
    pub const CLOSE: Self = Self(Cow::Borrowed("close"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CloseAnswer {
    pub action: CloseAction,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OsEventKind(pub Cow<'static, str>);

impl OsEventKind {
    pub const NOTIFICATION_CLICK: Self = Self(Cow::Borrowed("notificationClick"));
    pub const FILES_OPENED: Self = Self(Cow::Borrowed("filesOpened"));
    pub const WAKE: Self = Self(Cow::Borrowed("wake"));
    pub const REOPEN: Self = Self(Cow::Borrowed("reopen"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OsEvent {
    pub event: OsEventKind,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub paths: Vec<String>,
}

pub const DIALOG_SAVE_FILE: Method<SaveFileArgs, PathResult> = Method::new("dialog.saveFile");
pub const DIALOG_OPEN_FILE: Method<OpenFileArgs, PathResult> = Method::new("dialog.openFile");
pub const DIALOG_OPEN_FILES: Method<OpenFileArgs, PathsResult> = Method::new("dialog.openFiles");
pub const DIALOG_OPEN_DIRECTORY: Method<OpenDirectoryArgs, PathResult> =
    Method::new("dialog.openDirectory");
/// Asks whether to make a new storage key, which leaves what the old one sealed unreadable.
pub const DIALOG_CONFIRM_NEW_KEY: Method<Empty, ConfirmResult> =
    Method::new("dialog.confirmNewKey");
pub const CLIPBOARD_TEXT: Method<Empty, ClipboardTextResult> = Method::new("clipboard.text");
pub const CLIPBOARD_SET_IMAGE: Method<SetImageArgs, Empty> = Method::new("clipboard.setImage");
pub const BROWSER_OPEN_URL: Method<UrlArgs, Empty> = Method::new("browser.openUrl");
pub const FILE_OPEN: Method<PathArgs, Empty> = Method::new("file.open");
pub const FILE_REVEAL: Method<PathArgs, Empty> = Method::new("file.reveal");
pub const WINDOW_OPEN: Method<WindowOpenArgs, Empty> = Method::new("window.open");
pub const WINDOW_CLOSE: Method<WindowKeyArgs, WindowResult> = Method::new("window.close");
pub const WINDOW_RAISE: Method<WindowKeyArgs, WindowResult> = Method::new("window.raise");
pub const WINDOW_SET_TITLE: Method<WindowTitleArgs, WindowResult> = Method::new("window.setTitle");
pub const SHORTCUT_REGISTER: Method<ShortcutArgs, Empty> = Method::new("shortcut.register");
pub const SHORTCUT_UNREGISTER: Method<ShortcutArgs, Empty> = Method::new("shortcut.unregister");
pub const NOTIFY_SHOW: Method<Notification, Empty> = Method::new("notify.show");
pub const NOTIFY_CLEAR: Method<NotifyClearArgs, Empty> = Method::new("notify.clear");
pub const APP_EXIT: Method<Empty, Empty> = Method::new("app.exit");
