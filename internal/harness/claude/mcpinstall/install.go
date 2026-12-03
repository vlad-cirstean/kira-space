// Package mcpinstall registers MCP servers with Claude Code's own CLI — the one client the apps
// install for. Every real spawn Install makes is argv-only, never a shell, never writes another
// program's config file directly.
package mcpinstall

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

const spawnTimeout = 30 * time.Second

// Function fields rather than an interface, so a test can inject each independently.
type Deps struct {
	LookPath func(string) (string, error)
	Stat     func(string) (os.FileInfo, error)
	Run      func(ctx context.Context, path string, args []string) error
	// RunEnv is Run with the environment a spawn gets, used when InstallJSON names one.
	RunEnv func(ctx context.Context, path string, args, env []string) error
	// RunOut is Run returning the child's bounded stdout.
	RunOut func(ctx context.Context, path string, args []string) ([]byte, error)
	// Candidates are the absolute paths probed after PATH.
	Candidates func() []string
}

// Installer is this package's whole surface, constructed once (main.go) and shared for the app's
// life — every call re-resolves `claude` fresh, so an install that happens after Status was last
// read (installing the CLI after the pane rendered) still works on the next click.
type Installer struct {
	lookPath func(string) (string, error)
	stat     func(string) (os.FileInfo, error)
	run      func(ctx context.Context, path string, args []string) error
	runEnv   func(ctx context.Context, path string, args, env []string) error
	runOut   func(ctx context.Context, path string, args []string) ([]byte, error)
	cands    func() []string
}

// New constructs an Installer over d, substituting the real OS implementation for any zero-value
// field.
func New(d Deps) *Installer {
	i := &Installer{lookPath: d.LookPath, stat: d.Stat, run: d.Run, runEnv: d.RunEnv, runOut: d.RunOut, cands: d.Candidates}
	if i.lookPath == nil {
		i.lookPath = realLookPath
	}
	if i.stat == nil {
		i.stat = realStat
	}
	if i.run == nil {
		i.run = toolexec.Run
	}
	if i.runEnv == nil {
		i.runEnv = func(ctx context.Context, path string, args, env []string) error {
			_, err := toolexec.RunIO(ctx, path, args, "", env, nil)
			return err
		}
	}
	if i.runOut == nil {
		i.runOut = func(ctx context.Context, path string, args []string) ([]byte, error) {
			return toolexec.RunIO(ctx, path, args, "", os.Environ(), nil)
		}
	}
	if i.cands == nil {
		i.cands = func() []string { return nil }
	}
	return i
}

// locateClaude checks PATH first, then every absolute candidate in order, every path considered
// recorded in probed regardless of outcome.
func (i *Installer) locateClaude() (path string, probed []string, found bool) {
	return toolexec.Locate(i.lookPath, i.stat, "claude", i.cands())
}

// Status is the pane's own pre-click read.
func (i *Installer) Status() harness.InstallStatus {
	path, probed, _ := i.locateClaude()
	return harness.InstallStatus{Path: path, Probed: probed}
}

type serverJSON struct {
	Type          string `json:"type"`
	URL           string `json:"url"`
	HeadersHelper string `json:"headersHelper"`
	// Timeout is the per-call limit in ms; without it claude cuts an MCP call at 60 s.
	Timeout int64 `json:"timeout,omitempty"`
}

func httpServer(url, helperPath string) serverJSON {
	return serverJSON{Type: "http", URL: url, HeadersHelper: loginshell.Quote(helperPath), Timeout: harness.MCPCallTimeout.Milliseconds()}
}

// A helperPath containing a space (an app home or $HOME with one, common on macOS) would otherwise
// split into two shell words once Claude Code runs the stored headersHelper string through its own
// shell, sending no Authorization header and failing every call with an unexplained 401.
func (*Installer) Command(name, url, helperPath string) string {
	payload, _ := json.Marshal(httpServer(url, helperPath))
	return "claude mcp remove --scope user " + loginshell.Quote(name) + " 2>/dev/null; claude mcp add-json --scope user " +
		loginshell.Quote(name) + " " + loginshell.Quote(string(payload))
}

func detailFor(ctx context.Context, err error) string {
	if errors.Is(ctx.Err(), context.DeadlineExceeded) {
		return "timed out"
	}
	var runErr *toolexec.ExecError
	if errors.As(err, &runErr) {
		return runErr.Error()
	}
	return err.Error()
}

func isNotRegisteredError(err error) bool {
	var runErr *toolexec.ExecError
	if !errors.As(err, &runErr) {
		return false
	}
	return strings.Contains(runErr.Stderr, "No MCP server named")
}

// Only the name column is read; `claude mcp get`, which prints stored headers, is never run. A
// missing CLI is false.
func (i *Installer) Registered(ctx context.Context, name string) (bool, error) {
	claudePath, _, found := i.locateClaude()
	if !found {
		return false, nil
	}
	spawnCtx, cancel := context.WithTimeout(ctx, spawnTimeout)
	defer cancel()
	out, err := i.runOut(spawnCtx, claudePath, []string{"mcp", "list"})
	if err != nil {
		return false, errors.New(detailFor(spawnCtx, err))
	}
	prefix := name + ": "
	for _, line := range strings.Split(string(out), "\n") {
		if strings.HasPrefix(strings.TrimRight(line, "\r"), prefix) {
			return true, nil
		}
	}
	return false, nil
}

// Install re-resolves `claude` fresh and never returns a Go error: every outcome is a named Result
// value. helperPath is EnsureHeaderHelperScript's return value, the local script's path, never a
// token.
func (i *Installer) Install(ctx context.Context, name, url, helperPath string) harness.InstallResult {
	// Refuse outright rather than register a headersHelper that silently reads the wrong file (or
	// nothing).
	if !filepath.IsAbs(helperPath) {
		return harness.InstallResult{Outcome: harness.OutcomeInstallFailed, Detail: "internal error: header helper path is not absolute"}
	}

	// Single-quoting here is the fix; EnsureHeaderHelperScript already quotes the token path the same
	// way for the same reason, one level down.
	return i.register(ctx, name, httpServer(url, helperPath), nil)
}

// A caller never puts a secret value in server: references only.
func (i *Installer) InstallJSON(ctx context.Context, name string, server json.RawMessage, extraEnv []string) harness.InstallResult {
	return i.register(ctx, name, server, extraEnv)
}

// register is the shared remove-then-add-json path.
func (i *Installer) register(ctx context.Context, name string, server any, extraEnv []string) harness.InstallResult {
	claudePath, probed, found := i.locateClaude()
	if !found {
		return harness.InstallResult{Outcome: harness.OutcomeNotFound, Probed: probed}
	}

	spawnCtx, cancel := context.WithTimeout(ctx, spawnTimeout)
	defer cancel()

	run := i.run
	if len(extraEnv) > 0 {
		run = func(ctx context.Context, path string, args []string) error {
			return i.runEnv(ctx, path, args, append(os.Environ(), extraEnv...))
		}
	}
	removeArgs := []string{"mcp", "remove", "--scope", "user", name}
	if err := run(spawnCtx, claudePath, removeArgs); err != nil && !isNotRegisteredError(err) {
		return harness.InstallResult{Outcome: harness.OutcomeInstallFailed, Detail: detailFor(spawnCtx, err), Probed: probed}
	}

	payload, err := json.Marshal(server)
	if err != nil {
		return harness.InstallResult{Outcome: harness.OutcomeInstallFailed, Detail: err.Error(), Probed: probed}
	}
	addArgs := []string{"mcp", "add-json", "--scope", "user", name, string(payload)}
	if err := run(spawnCtx, claudePath, addArgs); err != nil {
		return harness.InstallResult{Outcome: harness.OutcomeInstallFailed, Detail: detailFor(spawnCtx, err), Probed: probed}
	}
	return harness.InstallResult{Outcome: harness.OutcomeInstalled, Probed: probed}
}
