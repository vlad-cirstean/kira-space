package startupfail

import (
	"context"
	"fmt"
	"io"
	"log/slog"
	"os"
	"strings"
	"sync"
	"time"
)

// Deps are the Reporter's seams, shaped like internal/toolexec's: zero fields fall back to the real
// OS, and a fake Run lets a Linux test assert the argv and body.
type Deps struct {
	LookPath func(string) (string, error)
	Stat     func(string) (os.FileInfo, error)
	Run      func(ctx context.Context, path string, args []string, stdin []byte) (stdout string, err error)
	// Getenv is read for exactly one key, KIRA_NO_STARTUP_ALERT — never in main.go.
	Getenv func(string) string
	Stderr io.Writer
	// Log is the seam over slog.Error so a fake can capture it without log/slog's global state.
	Log func(msg string, args ...any)
	Now func() time.Time
	// Info is the app-identifying seam for Classify, RenderAlert and RenderClipboard; a zero Info
	// renders empty fields rather than panicking.
	Info Info
}

// Reporter is built once over real Deps by each app's main.go and per test with fakes.
type Reporter struct {
	lookPath func(string) (string, error)
	stat     func(string) (os.FileInfo, error)
	run      func(ctx context.Context, path string, args []string, stdin []byte) (string, error)
	getenv   func(string) string
	stderr   io.Writer
	log      func(msg string, args ...any)
	now      func() time.Time
	info     Info

	// alertOnce enforces at most one alert per process; logging and the stderr write happen on
	// every call, only the osascript spawn is gated.
	alertOnce sync.Once
}

// NewReporter builds a Reporter over d, substituting the real OS for any zero field.
func NewReporter(d Deps) *Reporter {
	r := &Reporter{
		lookPath: d.LookPath, stat: d.Stat, run: d.Run, getenv: d.Getenv,
		stderr: d.Stderr, log: d.Log, now: d.Now, info: d.Info,
	}
	if r.lookPath == nil {
		r.lookPath = realLookPath
	}
	if r.stat == nil {
		r.stat = realStat
	}
	if r.run == nil {
		r.run = realRun
	}
	if r.getenv == nil {
		r.getenv = realGetenv
	}
	if r.stderr == nil {
		r.stderr = os.Stderr
	}
	if r.log == nil {
		r.log = func(msg string, args ...any) { slog.Default().Error(msg, args...) } //nolint:sloglint // forwards the caller's static message
	}
	if r.now == nil {
		r.now = time.Now
	}
	return r
}

// Order matters: log first, so a crash or hang in the presenter never loses the diagnosis.
func (r *Reporter) Report(step Step, err error) {
	msg := Classify(step, err, r.info)

	r.log(msg.Headline, "scope", "startup", "step", string(step), "err", err)

	title, body := RenderAlert(msg, r.info)
	fmt.Fprintf(r.stderr, "[%s] %s: %s: %s\n\n%s\n\n",
		r.now().UTC().Format(time.RFC3339), r.info.AppName, step, title, body)

	r.present(msg, err)
}

func (r *Reporter) present(msg Message, err error) {
	if envDisablesAlert(r.getenv("KIRA_NO_STARTUP_ALERT")) {
		return
	}
	r.alertOnce.Do(func() {
		r.showAlert(msg, err)
	})
}

// envDisablesAlert: "", "0" and "false" leave the alert enabled; anything else disables it.
func envDisablesAlert(v string) bool {
	switch v {
	case "", "0", "false":
		return false
	default:
		return true
	}
}

// Neither succeeding means "unavailable": the caller treats that as a silent no-op, not an error.
func (r *Reporter) locateBinary(name, fallback string) (string, bool) {
	if p, err := r.lookPath(name); err == nil && p != "" {
		return p, true
	}
	if _, err := r.stat(fallback); err == nil {
		return fallback, true
	}
	return "", false
}

// showAlert spawns osascript, bounded by alertTimeout, and calls copyDetails only if stdout trims
// to exactly "Copy Details".
func (r *Reporter) showAlert(msg Message, err error) {
	path, ok := r.locateBinary("osascript", osascriptFallbackPath)
	if !ok {
		return
	}
	title, body := RenderAlert(msg, r.info)
	ctx, cancel := context.WithTimeout(context.Background(), alertTimeout)
	defer cancel()
	stdout, runErr := r.run(ctx, path, alertArgv(title, body), nil)
	if runErr != nil {
		return
	}
	if strings.TrimSpace(stdout) != buttonCopyDetails {
		return
	}
	r.copyDetails(msg, err)
}

func (r *Reporter) copyDetails(msg Message, err error) {
	path, ok := r.locateBinary("pbcopy", pbcopyFallbackPath)
	if !ok {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), alertTimeout)
	defer cancel()
	payload := RenderClipboard(msg, r.info, err)
	_, _ = r.run(ctx, path, nil, []byte(payload))
}

// Fatal is Report then exit 1, the exit code every replaced log.Fatalf site produced.
func (r *Reporter) Fatal(step Step, err error) {
	r.Report(step, err)
	os.Exit(1)
}

// ReportPlatform is StepPlatform's entry for main.go's ErrorHandler after its FatalError assertion;
// this package imports nothing from pkg/application (only main.go and internal/shell may).
func (r *Reporter) ReportPlatform(err error) {
	r.Report(StepPlatform, err)
}
