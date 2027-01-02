// Package hostcall is the test copy of the wire types of internal/sidecar/hostcall.
package hostcall

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appstorage"
)

type Empty struct {
}

type SaveFileArgs struct {
	Directory string `json:"directory"`
	Filename  string `json:"filename"`
}

type OpenFileArgs struct {
	Title         string `json:"title"`
	FilterName    string `json:"filterName"`
	FilterPattern string `json:"filterPattern"`
}

type OpenDirectoryArgs struct {
	Title string `json:"title"`
}

type ConfirmResult struct {
	Confirmed bool `json:"confirmed"`
}

type PathResult struct {
	Path string `json:"path"`
}

type PathsResult struct {
	Paths []string `json:"paths"`
}

type ClipboardTextResult struct {
	Text string `json:"text"`
	OK   bool   `json:"ok"`
}

type SetImageArgs struct {
	Paths []string `json:"paths"`
}

type URLArgs struct {
	URL string `json:"url"`
}

type PathArgs struct {
	Path string `json:"path"`
}

type WindowKind string

type WindowOpenArgs struct {
	Kind   WindowKind              `json:"kind"`
	Record appstorage.WindowRecord `json:"record"`
}

type WindowKeyArgs struct {
	Key string `json:"key"`
}

type WindowTitleArgs struct {
	Key   string `json:"key"`
	Title string `json:"title"`
}

type WindowResult struct {
	Found bool `json:"found"`
}

type ShortcutArgs struct {
	Accelerator string `json:"accelerator"`
}

type Notification struct {
	ID     string            `json:"id"`
	Title  string            `json:"title"`
	Body   string            `json:"body"`
	Thread string            `json:"thread"`
	Data   map[string]string `json:"data"`
}

type NotifyClearArgs struct {
	ID string `json:"id"`
}

type WindowEvent string

type WindowState struct {
	Event       WindowEvent              `json:"event"`
	Key         string                   `json:"key"`
	Bounds      *appstorage.WindowBounds `json:"bounds,omitempty"`
	Accelerator string                   `json:"accelerator,omitempty"`
}

type CloseAction string

type CloseAnswer struct {
	Action CloseAction `json:"action"`
}

type OsEventKind string

type OsEvent struct {
	Event OsEventKind `json:"event"`
	ID    string      `json:"id,omitempty"`
	Paths []string    `json:"paths,omitempty"`
}

const DialogSaveFile = "dialog.saveFile"
const DialogOpenFile = "dialog.openFile"
const DialogOpenFiles = "dialog.openFiles"
const DialogOpenDirectory = "dialog.openDirectory"
const ClipboardText = "clipboard.text"
const ClipboardSetImage = "clipboard.setImage"
const BrowserOpenURL = "browser.openUrl"
const FileOpen = "file.open"
const FileReveal = "file.reveal"
const WindowOpen = "window.open"
const WindowClose = "window.close"
const WindowRaise = "window.raise"
const WindowSetTitle = "window.setTitle"
const ShortcutRegister = "shortcut.register"
const ShortcutUnregister = "shortcut.unregister"
const NotifyShow = "notify.show"
const NotifyClear = "notify.clear"
const AppExit = "app.exit"
const WindowNormal WindowKind = "normal"
const WindowTorn WindowKind = "torn"
const WindowKeyed WindowKind = "keyed"
const WindowPopup WindowKind = "popup"
const WindowProof WindowKind = "proof"
const WindowOpened WindowEvent = "opened"
const WindowFocused WindowEvent = "focused"
const WindowBlurred WindowEvent = "blurred"
const WindowMoved WindowEvent = "bounds"
const WindowHidden WindowEvent = "hidden"
const WindowShown WindowEvent = "shown"
const WindowClosing WindowEvent = "closing"
const WindowClosed WindowEvent = "closed"
const WindowShortcut WindowEvent = "shortcut"
const CloseHeld CloseAction = "held"
const CloseHide CloseAction = "hide"
const CloseClose CloseAction = "close"
const OsNotificationClick OsEventKind = "notificationClick"
const OsFilesOpened OsEventKind = "filesOpened"
const OsWake OsEventKind = "wake"
const OsReopen OsEventKind = "reopen"
