// Package hostcall is the schema of the calls the sidecar makes to the desktop shell, and of the
// window reports the shell sends back. genwire writes the Rust side from these types and Methods.
package hostcall

import "github.com/kirathecat/kira-studio/internal/appstorage"

const (
	DialogSaveFile      = "dialog.saveFile"
	DialogOpenFile      = "dialog.openFile"
	DialogOpenFiles     = "dialog.openFiles"
	DialogOpenDirectory = "dialog.openDirectory"
	ClipboardText       = "clipboard.text"
	ClipboardSetImage   = "clipboard.setImage"
	BrowserOpenURL      = "browser.openUrl"
	FileOpen            = "file.open"
	FileReveal          = "file.reveal"
	WindowOpen          = "window.open"
	WindowClose         = "window.close"
	WindowRaise         = "window.raise"
	WindowSetTitle      = "window.setTitle"
	ShortcutRegister    = "shortcut.register"
	ShortcutUnregister  = "shortcut.unregister"
	NotifyShow          = "notify.show"
	NotifyClear         = "notify.clear"
	AppExit             = "app.exit"
)

// Empty is the argument or result of a call that carries nothing.
type Empty struct{}

type SaveFileArgs struct {
	Directory string `json:"directory"`
	Filename  string `json:"filename"`
}

// OpenFileArgs asks for one file or several. An empty FilterName means no filter.
type OpenFileArgs struct {
	Title         string `json:"title"`
	FilterName    string `json:"filterName"`
	FilterPattern string `json:"filterPattern"`
}

type OpenDirectoryArgs struct {
	Title string `json:"title"`
}

// PathResult is a chosen path; "" is a cancelled dialog.
type PathResult struct {
	Path string `json:"path"`
}

// PathsResult is the chosen paths; none is a cancelled dialog.
type PathsResult struct {
	Paths []string `json:"paths"`
}

type ClipboardTextResult struct {
	Text string `json:"text"`
	OK   bool   `json:"ok"`
}

// SetImageArgs puts one clipboard item per PNG path, in order.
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

const (
	WindowNormal WindowKind = "normal"
	WindowTorn   WindowKind = "torn"
	WindowKeyed  WindowKind = "keyed"
	WindowPopup  WindowKind = "popup"
	WindowProof  WindowKind = "proof"
)

// WindowOpenArgs opens a window. Nil bounds cascade from the focused window; a popup is centred
// and takes only the width and height.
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

// WindowResult reports whether the key named an open window.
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

// Method is one host call with the types of its argument and result.
type Method struct {
	Name         string
	Args, Result any
}

var Methods = []Method{
	{DialogSaveFile, SaveFileArgs{}, PathResult{}},
	{DialogOpenFile, OpenFileArgs{}, PathResult{}},
	{DialogOpenFiles, OpenFileArgs{}, PathsResult{}},
	{DialogOpenDirectory, OpenDirectoryArgs{}, PathResult{}},
	{ClipboardText, Empty{}, ClipboardTextResult{}},
	{ClipboardSetImage, SetImageArgs{}, Empty{}},
	{BrowserOpenURL, URLArgs{}, Empty{}},
	{FileOpen, PathArgs{}, Empty{}},
	{FileReveal, PathArgs{}, Empty{}},
	{WindowOpen, WindowOpenArgs{}, Empty{}},
	{WindowClose, WindowKeyArgs{}, WindowResult{}},
	{WindowRaise, WindowKeyArgs{}, WindowResult{}},
	{WindowSetTitle, WindowTitleArgs{}, WindowResult{}},
	{ShortcutRegister, ShortcutArgs{}, Empty{}},
	{ShortcutUnregister, ShortcutArgs{}, Empty{}},
	{NotifyShow, Notification{}, Empty{}},
	{NotifyClear, NotifyClearArgs{}, Empty{}},
	{AppExit, Empty{}, Empty{}},
}

// WindowEvent names what happened to a window, reported on the control lane.
type WindowEvent string

const (
	WindowOpened   WindowEvent = "opened"
	WindowFocused  WindowEvent = "focused"
	WindowBlurred  WindowEvent = "blurred"
	WindowMoved    WindowEvent = "bounds"
	WindowHidden   WindowEvent = "hidden"
	WindowShown    WindowEvent = "shown"
	WindowClosing  WindowEvent = "closing"
	WindowClosed   WindowEvent = "closed"
	WindowShortcut WindowEvent = "shortcut"
)

// WindowState is one report. Bounds comes with opened and bounds, Accelerator with shortcut.
type WindowState struct {
	Event       WindowEvent              `json:"event"`
	Key         string                   `json:"key"`
	Bounds      *appstorage.WindowBounds `json:"bounds,omitempty"`
	Accelerator string                   `json:"accelerator,omitempty"`
}

// CloseAction is what the shell does with a window that asked to close.
type CloseAction string

const (
	CloseHeld  CloseAction = "held"
	CloseHide  CloseAction = "hide"
	CloseClose CloseAction = "close"
)

// CloseAnswer answers a closing report once the flush handshake ended.
type CloseAnswer struct {
	Action CloseAction `json:"action"`
}

// OsEventKind names an OS message the shell passes on.
type OsEventKind string

const (
	OsNotificationClick OsEventKind = "notificationClick"
	OsFilesOpened       OsEventKind = "filesOpened"
	OsWake              OsEventKind = "wake"
	OsReopen            OsEventKind = "reopen"
)

// Valid reports whether k is a kind Go handles.
func (k OsEventKind) Valid() bool {
	switch k {
	case OsNotificationClick, OsFilesOpened, OsWake, OsReopen:
		return true
	}
	return false
}

// OsEvent is one OS message. ID comes with notificationClick, Paths with filesOpened.
type OsEvent struct {
	Event OsEventKind `json:"event"`
	ID    string      `json:"id,omitempty"`
	Paths []string    `json:"paths,omitempty"`
}
