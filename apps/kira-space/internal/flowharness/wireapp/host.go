package wireapp

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
	wire "github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// with decodes a host call's arguments for fn.
func with[A any](args json.RawMessage, fn func(A) (any, error)) (any, error) {
	var a A
	if err := jsonx.Strict(args, &a); err != nil {
		return nil, ipcerr.BadRequest("host call arguments: " + jsonx.Reason(err))
	}
	return fn(a)
}

func path(p string) (any, error) { return hostcall.PathResult{Path: p}, nil }

// host answers the backend's host calls. An unknown one fails the test.
func (a *App) host(ctx context.Context, method string, args json.RawMessage) (any, error) {
	a.mu.Lock()
	override := a.handlers[method]
	a.mu.Unlock()
	if override != nil {
		return override(ctx, args)
	}
	done := hostcall.Empty{}
	switch method {
	case hostcall.DialogSaveFile:
		return with(args, func(r hostcall.SaveFileArgs) (any, error) { return path(a.Dialogs.SaveFile(wire.SaveFileArgs(r))) })
	case hostcall.DialogOpenFile:
		return with(args, func(r hostcall.OpenFileArgs) (any, error) { return path(a.Dialogs.OpenFile(wire.OpenFileArgs(r))) })
	case hostcall.DialogOpenDirectory:
		return with(args, func(r hostcall.OpenDirectoryArgs) (any, error) {
			return path(a.Dialogs.OpenDirectory(wire.OpenDirectoryArgs(r)))
		})
	case hostcall.DialogOpenFiles:
		return with(args, func(r hostcall.OpenFileArgs) (any, error) {
			return hostcall.PathsResult{Paths: a.Dialogs.OpenFiles(wire.OpenFileArgs(r))}, nil
		})
	case hostcall.ClipboardText:
		text, ok := a.Clipboard.Text()
		return hostcall.ClipboardTextResult{Text: text, OK: ok}, nil
	case hostcall.ClipboardSetImage:
		return with(args, func(r hostcall.SetImageArgs) (any, error) { return done, a.ImageClipboard.WriteImages(r.Paths) })
	case hostcall.BrowserOpenURL:
		return with(args, func(r hostcall.URLArgs) (any, error) { return done, a.Browser.OpenURL(r.URL) })
	case hostcall.FileOpen:
		return with(args, func(r hostcall.PathArgs) (any, error) { return done, a.FileOpener.OpenFile(r.Path) })
	case hostcall.FileReveal:
		return with(args, func(r hostcall.PathArgs) (any, error) { return done, a.FileOpener.RevealFile(r.Path) })
	case hostcall.ShortcutRegister:
		return with(args, func(r hostcall.ShortcutArgs) (any, error) {
			return done, a.Shortcuts.Register(r.Accelerator, a.fireShortcut(r.Accelerator))
		})
	case hostcall.ShortcutUnregister:
		return with(args, func(r hostcall.ShortcutArgs) (any, error) { return done, a.Shortcuts.Unregister(r.Accelerator) })
	case hostcall.NotifyShow:
		return with(args, func(r hostcall.Notification) (any, error) { a.Notifications.show(r); return done, nil })
	case hostcall.NotifyClear:
		return with(args, func(r hostcall.NotifyClearArgs) (any, error) { a.Notifications.clear(r.ID); return done, nil })
	case hostcall.AppExit:
		return done, nil
	}
	if out, known, err := a.windowCall(method, args); known {
		return out, err
	}
	a.t.Errorf("unanswered host call %s %s", method, args)
	return nil, ipcerr.Internal("no fake for " + method)
}

func (a *App) windowCall(method string, args json.RawMessage) (out any, known bool, err error) {
	w := a.WindowMgr
	switch method {
	case hostcall.WindowOpen:
		out, err = with(args, func(r hostcall.WindowOpenArgs) (any, error) {
			states := w.open(r)
			// Not waited for: during boot the backend handles reports only once it serves.
			if p := a.current(); p != nil {
				for _, s := range states {
					p.conn.Window(toWire(s))
				}
				p.sawWindow()
			}
			return hostcall.Empty{}, nil
		})
	case hostcall.WindowClose:
		out, err = with(args, func(r hostcall.WindowKeyArgs) (any, error) {
			w.mu.Lock()
			found := w.live[r.Key] != nil
			w.Closed = append(w.Closed, r.Key)
			w.mu.Unlock()
			if p := a.current(); found && p != nil {
				a.tasks.Go(func() { a.closeWindow(p, r.Key) })
			}
			return hostcall.WindowResult{Found: found}, nil
		})
	case hostcall.WindowRaise:
		out, err = with(args, func(r hostcall.WindowKeyArgs) (any, error) {
			w.mu.Lock()
			w.Focused = append(w.Focused, r.Key)
			w.shown++
			found := w.live[r.Key] != nil
			var states []hostcall.WindowState
			if found {
				states = w.focusLocked(r.Key)
			}
			w.mu.Unlock()
			if p := a.current(); p != nil {
				for _, s := range states {
					p.conn.Window(toWire(s))
				}
			}
			return hostcall.WindowResult{Found: found}, nil
		})
	case hostcall.WindowSetTitle:
		out, err = with(args, func(r hostcall.WindowTitleArgs) (any, error) {
			w.mu.Lock()
			defer w.mu.Unlock()
			w.Titles[r.Key] = r.Title
			return hostcall.WindowResult{Found: w.live[r.Key] != nil}, nil
		})
	default:
		return nil, false, nil
	}
	return out, true, err
}
