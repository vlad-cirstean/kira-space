package main

import (
	"embed"
	"io/fs"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appshell"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/imageclip"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/keepawake"
	"github.com/kirathecat/kira-studio/internal/logging"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/startupfail"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

// frontend/dist is embedded into the binary; its index.html placeholder keeps this compiling before
// a build.
//
//go:embed all:frontend/dist
var assets embed.FS

//go:embed all:frontend/dist-mobile
var mobileAssets embed.FS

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

// Startup order: argv shims (askpass), EnsureLayout, logging, instance lock, storage.Open,
// configsync.Recover, appwire.Build, application.New, menu, startup windows, app.Run().
func main() {
	if code, ok := appwire.RunArgvShim(os.Args); ok {
		os.Exit(code)
	}

	reporter := startupfail.NewReporter(startupfail.Deps{
		Info: startupfail.Info{
			AppName: "Kira Space",
			Version: buildinfo.Version,
			Home:    config.KiraSpaceHome,
			LogsDir: config.LogsDir,
			DbPath:  config.DbPath,
		},
	})

	// terminal.TermProgram and TermProgramVersion are process constants, set once before any
	// Registry.Open.
	terminal.TermProgram = "Kira Space"
	terminal.TermProgramVersion = buildinfo.Version

	startedAt := time.Now()

	if err := config.EnsureLayout(); err != nil {
		reporter.Fatal(startupfail.StepEnsureLayout, err)
	}
	if err := logging.Init(config.LogsDir(), config.IsDev()); err != nil {
		reporter.Fatal(startupfail.StepLogging, err)
	}
	logging.Sweep(config.LogsDir())

	instanceLock := acquireSingleInstance(reporter)
	_ = instanceLock // kept open for the process's lifetime (AcquireLock's own doc); closing it releases the lock.

	db, err := storage.Open()
	if err != nil {
		reporter.Fatal(startupfail.StepStorage, err)
	}
	cipher := secrets.New()
	repositories, err := repos.New(db.DB)
	if err != nil {
		reporter.Fatal(startupfail.StepRepos, err)
	}
	if err := configsync.Recover(config.KiraSpaceHome()); err != nil {
		slog.Warn("config sync recover", "scope", "startup", "err", err)
	}

	settings, err := repositories.Settings.GetAll()
	if err != nil {
		reporter.Fatal(startupfail.StepSettings, err)
	}
	logging.SetLevel(settings.Advanced.GitLogLevel)

	mobileAssetsFS, err := fs.Sub(mobileAssets, "frontend/dist-mobile")
	if err != nil {
		panic(err) // constant embed path: only a build-time mistake fails here
	}
	rawEmitter, attachEmitter := shell.NewDeferredEmitter()
	browserOpener, attachBrowser := shell.NewDeferredBrowser()
	fileOpener, attachFileOpener := shell.NewDeferredFileOpener()
	rawDialogs, attachDialogs := shell.NewDeferredDialogs()
	var runnerOpts *appwire.RunnerOptions
	if src, ok := agentrunner.Bundled(); ok {
		runnerOpts = &appwire.RunnerOptions{Source: src}
	}
	wired, err := appwire.Build(appwire.Options{
		Runner: runnerOpts,
		Repos:  repositories, DB: db,
		Cipher: cipher, Authorizer: localauth.New(time.Now, localauth.Evaluate, localauth.Available), Emitter: rawEmitter, Browser: browserOpener, FileOpener: fileOpener,
		TaskRevealer: newTaskRevealer(fileOpener), Editor: newEditorLauncher(),
		ImageClipboard: imageclip.New(application.InvokeSync),
		Dialogs:        appshell.NewDialogs(rawDialogs), Locator: platformLocator(),
		KeepAwakeDriver: keepawake.NewPlatformDriver(), MobileAssets: mobileAssetsFS,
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
	quitter.Attach(app)

	// The folder-picker sheet attaches to the asking window: Current() resolves the key window on
	// darwin; the registry fallback covers Linux and mid-startup.
	windowToActOn := func() application.Window {
		if w := app.Window.Current(); w != nil {
			return w
		}
		return windows.Any()
	}
	attachDialogs(app, windowToActOn)

	appshell.RegisterGitGraphStream(app, wired.GitWindows)
	appshell.RegisterEngineStream(app, wired.Router)

	winDeps := shell.WindowOpenerDeps{
		App:        app,
		WindowDeps: shell.WindowDeps{Windows: repositories.Windows, StartedAt: startedAt},
		Windows:    windows, CloseFlush: wired.CloseFlush, Quitter: quitter,
		Terminal: wired.Terminal.Registry, Repo: repositories.Windows,
		Cfg: shell.Config{AppName: "Kira Space", WindowTitle: "Kira Space"},
		Ephemeral: func(key string) bool {
			if ephemeralWindowKey(key) {
				return true
			}
			ok, _ := repositories.AdeReview.IsReviewKey(key)
			return ok
		},
	}
	winDeps.BeforeClose = append(winDeps.BeforeClose, wired.BeforeClose...)
	winDeps.OnWindowClosing = append(winDeps.OnWindowClosing, wired.OnWindowClosing...)
	winDeps.OnWindowClosing = append(winDeps.OnWindowClosing, wired.OpenedFiles.Forget, wired.CloseFlush.Drop, wired.ConfigSyncSvc.Review.Forget, wired.GitWindows.Close,
		func(key string) { bridge.CaptureForget(wired.Capture, key) })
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
		OpenPopup:          func(key string) { shell.OpenPopup(winDeps, key, shell.PopupSpec{Width: 560, Height: 320}) },
		Clipboard:          app.Clipboard.Text,
		Shortcuts:          app.GlobalShortcut,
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

	purgeReviewWindows(repositories)
	purgeKeyedWindows(repositories)
	records, err := repositories.Windows.List()
	if err != nil {
		reporter.Fatal(startupfail.StepWindowList, err)
	}
	if len(records) == 0 {
		rec := model.WindowRecord{Key: ids.NewID(), Order: 0}
		if err := repositories.Windows.Create(rec); err != nil {
			reporter.Fatal(startupfail.StepWindowCreate, err)
		}
		records = []model.WindowRecord{rec}
	}
	for _, rec := range records {
		var bounds *shell.WindowBounds
		if rec.Bounds != nil {
			b := *rec.Bounds
			bounds = &b
		}
		shell.OpenWindow(winDeps, shell.ToWindowRecord(rec.Key, rec.Order, bounds))
	}

	if err := app.Run(); err != nil {
		reporter.Fatal(startupfail.StepRun, err)
	}
}

var platformErrorOnce sync.Once

// acquireSingleInstance guards one instance before storage.Open: a second launch on one
// KIRA_SPACE_HOME would share kira.db. A real error is fatal; a held lock exits.
func acquireSingleInstance(reporter *startupfail.Reporter) *os.File {
	instanceLock, acquired, err := config.AcquireLock(filepath.Join(config.KiraSpaceHome(), "app.lock"))
	if err != nil {
		reporter.Fatal(startupfail.StepInstanceLock, err)
	}
	if !acquired {
		slog.Info("kira-space: another instance already owns this home; exiting", "scope", "startup")
		os.Exit(0)
	}
	return instanceLock
}

// purgeReviewWindows drops review windows a previous run left; they are never restored.
func purgeReviewWindows(repositories *repos.Repos) {
	if err := repositories.AdeReview.PurgeAll(); err != nil {
		slog.Warn("ade: purge review windows", "scope", "ade", "err", err)
	}
}

// purgeKeyedWindows drops capture, opened-file, task Files and proof window rows left by a previous
// run.
func purgeKeyedWindows(repositories *repos.Repos) {
	records, err := repositories.Windows.List()
	if err != nil {
		slog.Warn("list windows to purge", "scope", "window", "err", err)
		return
	}
	for _, r := range records {
		if !ephemeralWindowKey(r.Key) {
			continue
		}
		if err := repositories.Windows.Delete(r.Key); err != nil {
			slog.Warn("purge window", "scope", "window", "key", r.Key, "err", err)
		}
	}
}

// ephemeralWindowKey reports a never-restored window: capture, opened file, task Files, proof or
// shared-config review.
func ephemeralWindowKey(key string) bool {
	return bridge.IsCaptureKey(key) || openedfiles.IsWindowKey(key) ||
		ade.IsFilesWindowKey(key) || proof.IsWindowKey(key) || bridge.IsConfigSyncKey(key)
}
