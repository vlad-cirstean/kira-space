// Package startupfail shows a native alert and writes a log record for boot failures in
// kira-backend, which has no window of its own.
//
// It spawns /usr/bin/osascript with argv only, no shell (as internal/toolexec): title and body
// never enter AppleScript source, since error text can hold quotes, backslashes and newlines.
//
// Pure Go, no cgo, so it cross-compiles and tests for darwin/arm64 on Linux CI.
package startupfail

// A Step missing from Classify's switch is a compile error: the switch has no default case (see
// classify.go).
type Step string

const (
	// StepEnsureLayout is config.EnsureLayout() failing to create or chmod the app home and logs
	// dir, boot's first fallible call, before logging.Init.
	StepEnsureLayout Step = "ensureLayout"
	// StepLogging is logging.Init() failing to install the slog file handler, the second call,
	// before any durable logging.
	StepLogging Step = "logging"
	// StepStorage is storage.Open() failing: the schema-too-new refusal (via the schemaTooNew
	// interface) or any other open failure.
	StepStorage  Step = "storage"
	StepRepos    Step = "repos"
	StepSettings Step = "settings"
	// StepWindowList is the startup Windows.List() read failing.
	StepWindowList   Step = "windowList"
	StepWindowCreate Step = "windowCreate"
	StepInstanceLock Step = "instanceLock"
	// StepRun is app.Run() itself returning an error.
	StepRun      Step = "run"
	StepPlatform Step = "platform"
)
