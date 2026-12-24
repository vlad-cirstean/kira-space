package main

import (
	"embed"
	"log/slog"
	"os"
	"runtime"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/frontend"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appboot"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appshell"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/imageclip"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/internal/keepawake"
	"github.com/kirathecat/kira-studio/internal/logging"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/startupfail"
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

// frontend/dist is embedded into the binary; its index.html placeholder keeps this compiling before
// a build.
//
//go:embed all:frontend/dist
var assets embed.FS

func openProofWindow(app *application.App, winDeps shell.WindowOpenerDeps, rec shell.WindowRecord) {
	rec.Bounds = proofBounds(app.Window.Current(), app.Screen.GetPrimary())
	shell.OpenWindow(winDeps, rec)
}

// proofBounds cascades from the current window at proof size, fitted to the screen; with none
// (Linux) it uses the work-area origin.
func proofBounds(from application.Window, primary *application.Screen) *shell.WindowBounds {
	if b := shell.CascadeFromSized(from, proof.WindowWidth, proof.WindowHeight); b != nil {
		return b
	}
	b := &shell.WindowBounds{}
	var work *application.Rect
	if primary != nil {
		work = &primary.WorkArea
		b.X, b.Y = float64(work.X), float64(work.Y)
	}
	w, h := shell.FitSize(work, proof.WindowWidth, proof.WindowHeight)
	b.Width, b.Height = float64(w), float64(h)
	return b
}

// Startup order: argv shims (askpass), appboot.Start, appwire.Build, application.New, menu,
// startup windows, app.Run().
func main() {
	if code, ok := appwire.RunArgvShim(os.Args); ok {
		os.Exit(code)
	}

	reporter := appboot.NewReporter()
	boot, owned := appboot.Start(reporter)
	if !owned {
		return
	}
	repositories, startedAt := boot.Repos, boot.StartedAt

	rawEmitter, attachEmitter := shell.NewDeferredEmitter()
	browserOpener, attachBrowser := shell.NewDeferredBrowser()
	fileOpener, attachFileOpener := shell.NewDeferredFileOpener()
	rawDialogs, attachDialogs := shell.NewDeferredDialogs()
	wired, err := appwire.Build(appwire.Options{
		Runner: boot.Runner,
		Repos:  repositories, DB: boot.DB,
		Cipher: boot.Cipher, Authorizer: localauth.New(time.Now, localauth.Evaluate, localauth.Available), Emitter: rawEmitter, Browser: browserOpener, FileOpener: fileOpener,
		TaskRevealer: newTaskRevealer(fileOpener), Editor: newEditorLauncher(),
		ImageClipboard: imageclip.New(application.InvokeSync),
		Dialogs:        appshell.NewDialogs(rawDialogs), Locator: appboot.PlatformLocator(),
		KeepAwakeDriver: keepawake.NewPlatformDriver(), MobileAssets: frontend.MobileAssets(),
		FileHandlers: filehandlers.NewRegistry(),
	})
	if err != nil {
		reporter.Fatal(startupfail.StepSettings, err)
	}
	windows, quitter := wired.Windows, wired.Quitter

	app := application.New(application.Options{
		// Wails logs bound-call arguments and results at Debug; the wrapper drops them (a typed
		// secret rides Answer).
		Logger:      logging.WailsLogger(application.DefaultLogger(slog.LevelInfo)),
		Name:        "Kira Space",
		Description: "Git, agents, memory and automations, plus databases, APIs and Docker, in one app\n\nVersion " + buildinfo.Version,
		Services:    append(wired.Bound(), notifyServices(wired)...),
		Assets: application.AssetOptions{
			Handler: application.AssetFileServerFS(assets),
		},
		Mac: application.MacOptions{
			ApplicationShouldTerminateAfterLastWindowClosed: false,
		},
		ShouldQuit: quitter.ShouldQuit,
		OnShutdown: quitter.Shutdown,
		ErrorHandler: func(err error) {
			fatalErr, ok := err.(*application.FatalError)
			if !ok {
				// Wails reports a deferred or portal global shortcut failure only here; match its
				// message prefixes (wails v3 3.1.0).
				if msg := err.Error(); strings.HasPrefix(msg, "failed to register global shortcut") || strings.HasPrefix(msg, "global shortcuts:") {
					bridge.CaptureReportShortcutError(wired.Capture, err)
				}
				return
			}
			platformErrorOnce.Do(func() {
				reporter.ReportPlatform(fatalErr.Unwrap())
			})
		},
	})

	attachEmitter(app)
	wired.StartMobile()
	attachBrowser(app)
	attachFileOpener(app)
	quitter.Attach(app.Quit)

	// The folder-picker sheet attaches to the asking window: Current() resolves the key window on
	// darwin; the registry fallback covers Linux and mid-startup.
	windowToActOn := func() application.Window {
		if w := app.Window.Current(); w != nil {
			return w
		}
		return shell.AnyWails(windows)
	}
	attachDialogs(app, windowToActOn)

	appshell.RegisterGitGraphStream(app, wired.GitWindows)
	appshell.RegisterEngineStream(app, wired.Router)

	beforeClose, onClosing := appboot.CloseHooks(wired)
	winDeps := shell.WindowOpenerDeps{
		App:        app,
		WindowDeps: shell.WindowDeps{Windows: repositories.Windows, StartedAt: startedAt},
		Cfg:        shell.Config{AppName: "Kira Space", WindowTitle: "Kira Space"},
		Lifecycle: shell.Lifecycle{
			Windows: windows, CloseFlush: wired.CloseFlush, Quitter: quitter,
			Terminal: wired.Terminal.Registry, Repo: repositories.Windows, Ephemeral: boot.Ephemeral,
			BeforeClose: beforeClose, OnWindowClosing: onClosing,
		},
	}
	openNew := func() { shell.OpenNewWindow(winDeps) }
	wired.BindProofShell(func(rec shell.WindowRecord) { openProofWindow(app, winDeps, rec) })
	wired.BindShell(appwire.ShellHooks{
		OpenWindow: func(rec shell.WindowRecord) {
			rec.Bounds = shell.CascadeFrom(app.Window.Current())
			shell.OpenWindow(winDeps, rec)
		},
		OpenTornWindow: func(rec shell.WindowRecord) {
			if rec.Bounds == nil {
				rec.Bounds = shell.CascadeFrom(app.Window.Current())
			}
			shell.OpenWindow(winDeps, rec)
		},
		OpenNewWindow:      openNew,
		OpenNewWindowKeyed: func(key string) { shell.OpenNewWindowKeyed(winDeps, key) },
		OpenPopup: func(key string) {
			shell.OpenPopup(winDeps, key, shell.PopupSpec{Width: appboot.PopupWidth, Height: appboot.PopupHeight})
		},
		Clipboard: app.Clipboard.Text,
		Shortcuts: app.GlobalShortcut,
	})
	// Finder opens arrive as one event per file, on cold start too; the coalescer makes one window.
	app.Event.OnApplicationEvent(events.Common.ApplicationOpenedWithFile, func(e *application.ApplicationEvent) {
		wired.OpenedFiles.Add(e.Context().Filename())
	})
	shell.AttachReopen(app, func() { shell.ReopenWindows(winDeps) })
	shell.AttachActivationTrace(app)
	wired.SetReopen(func() { shell.ReopenWindows(winDeps) })
	// A machine resume's own trigger: Rearm() while held, no-op while idle.
	shell.AttachSystemWake(app, func() { bridge.KeepAwakeSystemDidWake(wired.KeepAwake) })

	isDev := app.Env.Info().Debug
	app.Menu.Set(shell.BuildMenu(shell.MenuDeps{
		AppName: "Kira Space", IsDev: isDev, Template: appshell.BuildTemplate("Kira Space", isDev),
		OnEmit: wired.Events.Signal, Quit: quitter.RequestQuit, NewWindow: openNew,
		Actions: map[string]func(){"work.stopAll": func() { _ = wired.WorkSvc.AskStopAll(bridge.WorkHostArgs{}) }},
	}))

	records := boot.FirstWindows(false)
	for _, rec := range records {
		var bounds *shell.WindowBounds
		if rec.Bounds != nil {
			b := *rec.Bounds
			bounds = &b
		}
		shell.OpenWindow(winDeps, shell.ToWindowRecord(rec.Key, rec.Order, bounds))
	}

	err = app.Run()
	runtime.KeepAlive(boot) // the instance lock lives with it
	if err != nil {
		reporter.Fatal(startupfail.StepRun, err)
	}
}

var platformErrorOnce sync.Once
