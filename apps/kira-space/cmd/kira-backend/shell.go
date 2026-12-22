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
	"github.com/kirathecat/kira-studio/internal/flowtest"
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
		Emitter:    server.Emitter(), Browser: desktop, FileOpener: desktop, TaskRevealer: desktop,
		Editor: editorlaunch.VSCode{}, ImageClipboard: hostadapter.Clipboard{Host: server},
		Dialogs: appshell.NewDialogs(hostadapter.Dialogs{Host: server}), Locator: appboot.PlatformLocator(),
		KeepAwakeDriver: keepawake.NewPlatformDriver(), MobileAssets: frontend.MobileAssets(),
		FileHandlers: filehandlers.NewRegistry(),
	}
}

// bind gives wired its window manager over the shell and returns what answers the shell.
func bind(boot *appboot.Boot, wired *appwire.Wired, server *sidecar.Server) (sidecar.Handlers, *hostadapter.Windows, error) {
	services := wired.Bound()
	dispatcher, err := sidecar.NewDispatcher(services, flowtest.BoundMethods(services))
	if err != nil {
		return sidecar.Handlers{}, nil, err
	}

	notifier := hostadapter.Notifier{Host: server}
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
	wired.SetReopen(func() {
		if len(wired.Windows.Keys()) > 0 {
			return
		}
		if rec, ok := shell.ReopenRecord(repo); ok {
			windows.Open(hostcall.WindowNormal, rec)
		}
	})

	return sidecar.Handlers{
		Dispatcher: dispatcher,
		Streams: map[string]func(sidecar.Stream){
			bridge.StreamName: func(conn sidecar.Stream) { bridge.ServeEngineStream(wired.Router, conn) },
			bridge.GitGraphStreamName: func(conn sidecar.Stream) {
				bridge.ServeGitGraph(server.Context(), wired.GitWindows, conn)
			},
		},
		Window: windows.Report,
		Quit:   wired.Quitter.RequestQuit,
	}, windows, nil
}

func openFirstWindows(boot *appboot.Boot, windows *hostadapter.Windows) {
	for _, rec := range boot.FirstWindows() {
		windows.Open(hostcall.WindowNormal, shell.ToWindowRecord(rec.Key, rec.Order, rec.Bounds))
	}
}
