// Package startupfail shows a native alert and writes a log record for boot failures in
// apps/kira-space/main.go before any window exists, for five of nine sites before any
// *application.App.
//
// Wails v3's dialog API dereferences nil there (globalApplication is nil until application.New
// returns; a.impl is set only in Run()). So it spawns /usr/bin/osascript with argv only, no shell
// (as internal/toolexec): title and body never enter AppleScript source, since error text can hold
// quotes, backslashes and newlines.
//
// Pure Go, no cgo, so it cross-compiles and tests for darwin/arm64 on Linux CI.
package startupfail

// A Step missing from Classify's switch is a compile error: the switch has no default case (see
// classify.go).
type Step string

const (
	// StepEnsureLayout is config.EnsureLayout() failing to create or chmod the app home and logs
	// dir, main.go's first fallible call, before logging.Init.
	StepEnsureLayout Step = "ensureLayout"
	// StepLogging is logging.Init() failing to install the slog file handler, the second call,
	// before any durable logging.
	StepLogging Step = "logging"
	// StepStorage is storage.Open() failing: the schema-too-new refusal (via the schemaTooNew
	// interface) or any other open failure.
	StepStorage Step = "storage"
	// StepRepos is repos.New() failing: the data-access layer's five db.Prepare calls against the
	// just-migrated database.
	StepRepos Step = "repos"
	// StepSettings is the boot-time Settings.GetAll() read (the cache-budget read) failing.
	StepSettings Step = "settings"
	// StepWindowList is the startup Windows.List() read failing.
	StepWindowList Step = "windowList"
	// StepWindowCreate is Windows.Create() failing when a fresh database has no window row yet.
	StepWindowCreate Step = "windowCreate"
	StepInstanceLock Step = "instanceLock"
	// StepRun is app.Run() itself returning an error.
	StepRun      Step = "run"
	StepPlatform Step = "platform"
)
