package main

import (
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/frontend"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentnotify"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appboot"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appshell"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/editorlaunch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/keepawake"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// buildOptions points every shell seam at the desktop shell. The shell runs on the user's machine,
// so reveal, open and the editor act there.
func buildOptions(boot *appboot.Boot, server *sidecar.Server) appwire.Options {
	desktop := hostadapter.Desktop{Host: server}
	return appwire.Options{
		Runner: boot.Runner,
		Repos:  boot.Repos, DB: boot.DB, Cipher: boot.Cipher,
		Authorizer: localauth.New(time.Now, localauth.Evaluate, localauth.Available),
		Emitter:    server.Events(), Browser: desktop, FileOpener: desktop, TaskRevealer: desktop,
		Editor: editorlaunch.VSCode{}, ImageClipboard: proofPasteboard(server),
		Dialogs: appshell.NewDialogs(hostadapter.Dialogs{Host: server}), Locator: appboot.PlatformLocator(),
		KeepAwakeDriver: keepawake.NewPlatformDriver(), MobileAssets: frontend.MobileAssets(),
		FileHandlers: filehandlers.NewRegistry(),
	}
}

// bind gives wired its window manager over the shell and returns what answers the shell.
// Window reports and OS events come on one goroutine, in the order the shell sent them.
func bind(boot *appboot.Boot, wired *appwire.Wired, server *sidecar.Server) (sidecar.Handlers, *hostadapter.Windows) {
	services := wired.Bound()
	bindings := sidecar.NewBindings(services)

	notifier := hostadapter.NewNotifier(server)
	wired.AgentNotify.SetSink(agentnotify.SinkFor(notifier))
	wired.Prompts.SetSink(notifier)

	shortcuts := hostadapter.NewShortcuts(server)
	repo := boot.Repos.Windows
	beforeClose, onClosing := appboot.CloseHooks(wired)
	windows := hostadapter.NewWindows(hostadapter.WindowsDeps{
		Host: server, StartedAt: boot.StartedAt, Shortcut: shortcuts.Fired,
		Lifecycle: shell.Lifecycle{
			Windows: wired.Windows, CloseFlush: wired.CloseFlush, Quitter: wired.Quitter,
			Terminal: wired.Terminal.Registry, Repo: repo, Ephemeral: boot.Ephemeral,
			BeforeClose: beforeClose, OnWindowClosing: onClosing,
		},
	})

	openNew := func(key string) {
		if rec, ok := shell.CreateRecord(repo, key); ok {
			windows.Open(hostcall.WindowNormal, rec)
		}
	}
	wired.BindProofShell(func(rec shell.WindowRecord) {
		rec.Bounds = nil
		windows.Open(hostcall.WindowProof, rec)
	})
	wired.BindShell(appwire.ShellHooks{
		OpenWindow: func(rec shell.WindowRecord) {
			rec.Bounds = nil
			windows.Open(hostcall.WindowNormal, rec)
		},
		OpenTornWindow: func(rec shell.WindowRecord) { windows.Open(hostcall.WindowTorn, rec) },
		OpenNewWindow:  func() { openNew(ids.NewID()) },
		OpenNewWindowKeyed: func(key string) {
			if rec, ok := shell.CreateRecord(repo, key); ok {
				windows.Open(hostcall.WindowKeyed, rec)
			}
		},
		OpenPopup: func(key string) {
			windows.Open(hostcall.WindowPopup, shell.WindowRecord{
				Key: key, Bounds: &shell.WindowBounds{Width: appboot.PopupWidth, Height: appboot.PopupHeight},
			})
		},
		Clipboard: hostadapter.Clipboard{Host: server}.Text,
		Shortcuts: shortcuts,
	})
	reopen := func() {
		if len(wired.Windows.Keys()) > 0 {
			return
		}
		if rec, ok := shell.ReopenRecord(repo); ok {
			windows.Open(hostcall.WindowNormal, rec)
		}
	}
	wired.SetReopen(reopen)

	return sidecar.Handlers{
		Bindings: bindings,
		Streams: map[string]func(sidecar.Stream){
			bridge.StreamName: func(conn sidecar.Stream) { bridge.ServeEngineStream(wired.Router, conn, true) },
			bridge.GitGraphStreamName: func(conn sidecar.Stream) {
				bridge.ServeGitGraph(server.Context(), wired.GitWindows, conn, true)
			},
		},
		Window: windows.Report,
		Os:     osEvents(wired, notifier, reopen),
		Quit:   wired.Quitter.RequestQuit,
	}, windows
}

// osEvents answers the OS messages the shell passes on.
func osEvents(wired *appwire.Wired, notifier *hostadapter.Notifier, reopen func()) func(hostcall.OsEvent) {
	return func(e hostcall.OsEvent) {
		switch e.Event {
		case hostcall.OsNotificationClick:
			sent, ok := notifier.Data(e.ID)
			if !ok {
				wired.RaiseWindow()
				return
			}
			data := make(map[string]any, len(sent))
			for k, v := range sent {
				data[k] = v
			}
			wired.NotificationClick(data)
		case hostcall.OsFilesOpened:
			for _, path := range e.Paths {
				wired.OpenedFiles.Add(path)
			}
		case hostcall.OsWake:
			bridge.KeepAwakeSystemDidWake(wired.KeepAwake)
		case hostcall.OsReopen:
			reopen()
		}
	}
}

// openFirstWindows asks for every stored window. A restarted backend's shell still has them, and
// answers each with its bounds instead of opening it.
func openFirstWindows(boot *appboot.Boot, windows *hostadapter.Windows, restarted bool) {
	for _, rec := range boot.FirstWindows(restarted) {
		windows.Open(hostcall.WindowNormal, shell.ToWindowRecord(rec.Key, rec.Order, rec.Bounds))
	}
}
