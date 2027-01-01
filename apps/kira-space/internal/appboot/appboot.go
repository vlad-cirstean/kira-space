// Package appboot is kira-backend's boot sequence.
package appboot

import (
	"log/slog"
	"os"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/logging"
	"github.com/kirathecat/kira-studio/internal/startupfail"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// The popup window size.
const (
	PopupWidth  = 560
	PopupHeight = 320
)

// Boot is what exists once the home is owned and its stores are open.
type Boot struct {
	Reporter  *startupfail.Reporter
	StartedAt time.Time
	DB        *storage.DB
	Repos     *repos.Repos
	// Runner is nil when the build carries no agent runner.
	Runner *appwire.RunnerOptions
	// lock is held for the process's lifetime; closing it releases the home.
	lock *os.File
}

// NewReporter is the startup failure reporter of this app.
func NewReporter() *startupfail.Reporter {
	return startupfail.NewReporter(startupfail.Deps{
		Info: startupfail.Info{
			AppName: "Kira Space",
			Version: buildinfo.Version,
			Home:    config.KiraSpaceHome,
			LogsDir: config.LogsDir,
			DbPath:  config.DbPath,
		},
	})
}

// Start runs the boot order up to appwire.Build: terminal constants, layout, logging, instance
// lock, storage, repos, config sync recovery, settings and runner source. owned is false
// when another instance holds the home. Every other failure ends the process.
func Start(reporter *startupfail.Reporter) (b *Boot, owned bool) {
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

	// Guards one instance before storage.Open: a second launch on one KIRA_SPACE_HOME would share
	// kira.db.
	lock, acquired, err := config.AcquireLock(filepath.Join(config.KiraSpaceHome(), "app.lock"))
	if err != nil {
		reporter.Fatal(startupfail.StepInstanceLock, err)
	}
	if !acquired {
		slog.Info("kira-space: another instance already owns this home; exiting", "scope", "startup")
		return nil, false
	}
	checkTestDocument()

	db, err := storage.Open()
	if err != nil {
		reporter.Fatal(startupfail.StepStorage, err)
	}
	repositories, err := repos.New(db.DB)
	if err != nil {
		reporter.Fatal(startupfail.StepRepos, err)
	}
	// Set before the first read: stored exec rules need the block's judgement.
	repositories.Settings.CheckExec = block.ExecCheck{}.Check
	if err := configsync.Recover(config.KiraSpaceHome()); err != nil {
		slog.Warn("config sync recover", "scope", "startup", "err", err)
	}

	settings, err := repositories.Settings.GetAll()
	if err != nil {
		reporter.Fatal(startupfail.StepSettings, err)
	}
	logging.SetLevel(settings.Advanced.GitLogLevel)

	var runnerOpts *appwire.RunnerOptions
	if src, ok := agentrunner.Bundled(); ok {
		runnerOpts = &appwire.RunnerOptions{Source: src}
	}
	return &Boot{
		Reporter: reporter, StartedAt: startedAt, DB: db, Repos: repositories,
		Runner: runnerOpts, lock: lock,
	}, true
}

// FirstWindows drops the never-restored rows a previous run left and returns the stored windows,
// creating the first one on an empty store. restarted keeps those rows: the shell outlived a
// crashed backend, so their windows are still open. Capture popups are the exception: the shell
// closes them, so asking for one again would open a new window in its place.
func (b *Boot) FirstWindows(restarted bool) []model.WindowRecord {
	if !restarted {
		b.purgeReviewWindows()
		b.purgeWindows(ephemeralWindowKey)
	} else {
		b.purgeWindows(bridge.IsCaptureKey)
	}
	list := b.Repos.Windows.List
	if restarted {
		list = b.Repos.Windows.ListAll
	}
	records, err := list()
	if err != nil {
		b.Reporter.Fatal(startupfail.StepWindowList, err)
	}
	if len(records) == 0 {
		rec := model.WindowRecord{Key: ids.NewID(), Order: 0}
		if err := b.Repos.Windows.Create(rec); err != nil {
			b.Reporter.Fatal(startupfail.StepWindowCreate, err)
		}
		records = []model.WindowRecord{rec}
	}
	return records
}

// Ephemeral reports a window that is never restored: capture, opened file, task Files, proof,
// shared-config review or ADE review.
func (b *Boot) Ephemeral(key string) bool {
	if ephemeralWindowKey(key) {
		return true
	}
	ok, _ := b.Repos.AdeReview.IsReviewKey(key)
	return ok
}

// CloseHooks are the hooks a closing window runs, before its terminals close and after.
func CloseHooks(w *appwire.Wired) (beforeClose, onClosing []func(string)) {
	beforeClose = append(beforeClose, w.BeforeClose...)
	onClosing = append(onClosing, w.OnWindowClosing...)
	onClosing = append(onClosing, w.OpenedFiles.Forget, w.CloseFlush.Drop, w.ConfigSyncSvc.Review.Forget, w.GitWindows.Close,
		func(key string) { bridge.CaptureForget(w.Capture, key) })
	return beforeClose, onClosing
}

// Review windows of a previous run are never restored.
func (b *Boot) purgeReviewWindows() {
	if err := b.Repos.AdeReview.PurgeAll(); err != nil {
		slog.Warn("ade: purge review windows", "scope", "ade", "err", err)
	}
}

// purgeWindows drops the restorable window rows whose key drop picks.
func (b *Boot) purgeWindows(drop func(key string) bool) {
	records, err := b.Repos.Windows.List()
	if err != nil {
		slog.Warn("list windows to purge", "scope", "window", "err", err)
		return
	}
	for _, r := range records {
		if !drop(r.Key) {
			continue
		}
		if err := b.Repos.Windows.Delete(r.Key); err != nil {
			slog.Warn("purge window", "scope", "window", "key", r.Key, "err", err)
		}
	}
}

func ephemeralWindowKey(key string) bool {
	return bridge.IsCaptureKey(key) || openedfiles.IsWindowKey(key) ||
		ade.IsFilesWindowKey(key) || proof.IsWindowKey(key) || bridge.IsConfigSyncKey(key)
}
