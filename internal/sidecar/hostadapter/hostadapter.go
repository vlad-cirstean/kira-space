// Package hostadapter implements the app's shell-facing interfaces as host calls to the desktop
// shell, and keeps the sidecar's view of the windows that shell owns.
package hostadapter

import (
	"context"
	"log/slog"
	"runtime"
	"sync"
	"time"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/internal/desknotify"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// callTimeout bounds every host call but a dialog, which waits on the user.
const callTimeout = 10 * time.Second

// Caller makes one host call; result may be nil.
type Caller interface {
	Call(ctx context.Context, method string, args, result any) error
}

func call(c Caller, method string, args, result any) error {
	ctx, cancel := context.WithTimeout(context.Background(), callTimeout)
	defer cancel()
	return c.Call(ctx, method, args, result)
}

// Dialogs shows the shell's native file dialogs; "" or no path is a cancel.
type Dialogs struct{ Host Caller }

func (d Dialogs) path(method string, args any) (string, error) {
	var out hostcall.PathResult
	err := d.Host.Call(context.Background(), method, args, &out)
	return out.Path, err
}

func (d Dialogs) SaveFile(directory, filename string) (string, error) {
	return d.path(hostcall.DialogSaveFile, hostcall.SaveFileArgs{Directory: directory, Filename: filename})
}

func (d Dialogs) OpenFile(title, filterName, filterPattern string) (string, error) {
	return d.path(hostcall.DialogOpenFile, hostcall.OpenFileArgs{Title: title, FilterName: filterName, FilterPattern: filterPattern})
}

func (d Dialogs) OpenMultipleFiles(title, filterName, filterPattern string) ([]string, error) {
	var out hostcall.PathsResult
	err := d.Host.Call(context.Background(), hostcall.DialogOpenFiles,
		hostcall.OpenFileArgs{Title: title, FilterName: filterName, FilterPattern: filterPattern}, &out)
	return out.Paths, err
}

func (d Dialogs) OpenDirectory(title string) (string, error) {
	return d.path(hostcall.DialogOpenDirectory, hostcall.OpenDirectoryArgs{Title: title})
}

// Desktop opens URLs and files on the user's machine.
type Desktop struct{ Host Caller }

func (d Desktop) OpenURL(url string) error {
	return call(d.Host, hostcall.BrowserOpenURL, hostcall.URLArgs{URL: url}, nil)
}

func (d Desktop) OpenFile(path string) error {
	return call(d.Host, hostcall.FileOpen, hostcall.PathArgs{Path: path}, nil)
}

func (d Desktop) RevealFile(path string) error {
	return call(d.Host, hostcall.FileReveal, hostcall.PathArgs{Path: path}, nil)
}

// Clipboard reads text and writes images.
type Clipboard struct{ Host Caller }

// Text is the clipboard's text, false when it holds none or the shell did not answer.
func (c Clipboard) Text() (string, bool) {
	var out hostcall.ClipboardTextResult
	if err := call(c.Host, hostcall.ClipboardText, hostcall.Empty{}, &out); err != nil {
		slog.Warn("read clipboard", "scope", "sidecar", "err", err)
		return "", false
	}
	return out.Text, out.OK
}

// MultiImage reports the macOS pasteboard, the one that holds several images. The sidecar runs on
// the shell's machine, so its OS is the clipboard's.
func (c Clipboard) MultiImage() bool { return runtime.GOOS == "darwin" }

func (c Clipboard) WriteImages(paths []string) error {
	return call(c.Host, hostcall.ClipboardSetImage, hostcall.SetImageArgs{Paths: paths}, nil)
}

// Shortcuts registers global shortcuts; the shell reports a press as a window report.
type Shortcuts struct {
	host      Caller
	mu        sync.Mutex
	callbacks map[string]func()
}

func NewShortcuts(host Caller) *Shortcuts {
	return &Shortcuts{host: host, callbacks: map[string]func(){}}
}

func (s *Shortcuts) Register(accelerator string, callback func()) error {
	s.mu.Lock()
	s.callbacks[accelerator] = callback
	s.mu.Unlock()
	err := call(s.host, hostcall.ShortcutRegister, hostcall.ShortcutArgs{Accelerator: accelerator}, nil)
	if err != nil {
		s.forget(accelerator)
	}
	return err
}

func (s *Shortcuts) Unregister(accelerator string) error {
	s.forget(accelerator)
	return call(s.host, hostcall.ShortcutUnregister, hostcall.ShortcutArgs{Accelerator: accelerator}, nil)
}

func (s *Shortcuts) forget(accelerator string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.callbacks, accelerator)
}

// Fired runs accelerator's callback on its own goroutine, as Wails does.
func (s *Shortcuts) Fired(accelerator string) {
	s.mu.Lock()
	fn := s.callbacks[accelerator]
	s.mu.Unlock()
	if fn != nil {
		go fn()
	}
}

// noteCap bounds the clicks a Notifier can still route.
const noteCap = 256

// Notifier posts desktop notifications through the shell. A click comes back with the id only, so
// it keeps the data of the notes it sent.
type Notifier struct {
	host Caller
	data *ttlcache.Cache[string, map[string]string]
}

func NewNotifier(host Caller) *Notifier {
	return &Notifier{host: host, data: ttlcache.New(ttlcache.WithCapacity[string, map[string]string](noteCap))}
}

var _ desknotify.Sink = (*Notifier)(nil)

// Send keeps the data before the call, so a click that beats the answer still routes.
func (n *Notifier) Send(note desknotify.Note) error {
	n.data.Set(note.ID, note.Data, ttlcache.NoTTL)
	return call(n.host, hostcall.NotifyShow, hostcall.Notification{
		ID: note.ID, Title: note.Title, Body: note.Body, Thread: note.Thread, Data: note.Data,
	}, nil)
}

func (n *Notifier) Remove(id string) error {
	n.data.Delete(id)
	return call(n.host, hostcall.NotifyClear, hostcall.NotifyClearArgs{ID: id}, nil)
}

// Data is what the note with id was sent with; false for one this process did not send.
func (n *Notifier) Data(id string) (map[string]string, bool) {
	item := n.data.Get(id)
	if item == nil {
		return nil, false
	}
	return item.Value(), true
}

// Exit tells the shell the backend finished quitting.
func Exit(host Caller) error {
	return call(host, hostcall.AppExit, hostcall.Empty{}, nil)
}
