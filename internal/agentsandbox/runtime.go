package agentsandbox

import (
	"context"
	"log/slog"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// Runtime is what the sandboxed agent and its tools need from the machine.
type Runtime struct {
	Home string
	// Agent is what the agent itself needs; Provider answers the rest of the sandbox questions.
	Agent    harness.SandboxNeeds
	Provider harness.Sandboxed
	// PathPrefixes are read-only toolchain trees under Home, taken from the login shell's PATH.
	PathPrefixes []string
	// UserTemp and UserCache are darwin's per-user temp and cache dirs; frameworks write there
	// regardless of TMPDIR.
	UserTemp, UserCache string
	SSHAuthSock         string
}

var (
	rtMu   sync.Mutex
	rtVals = map[string]Runtime{}
)

const discoverTimeout = 20 * time.Second

// The probe is detached from the caller's context, so one stopped run cannot shrink the set for the
// rest of the session.
func DiscoverRuntime(_ context.Context, p harness.Provider, bin string) Runtime {
	rtMu.Lock()
	cached, ok := rtVals[p.ID()]
	rtMu.Unlock()
	if ok {
		return cached
	}
	ctx, cancel := context.WithTimeout(context.Background(), discoverTimeout)
	defer cancel()
	rt, complete := discover(ctx, p, bin)
	if complete {
		rtMu.Lock()
		rtVals[p.ID()] = rt
		rtMu.Unlock()
	}
	return rt
}

// ShellRuntime is a sandboxed script's runtime: no agent, only the machine's own paths; cached like
// a provider's under the empty key.
func ShellRuntime(context.Context) Runtime {
	rtMu.Lock()
	cached, ok := rtVals[""]
	rtMu.Unlock()
	if ok {
		return cached
	}
	ctx, cancel := context.WithTimeout(context.Background(), discoverTimeout)
	defer cancel()
	rt, complete := discover(ctx, nil, "")
	if complete {
		rtMu.Lock()
		rtVals[""] = rt
		rtMu.Unlock()
	}
	return rt
}

func discover(ctx context.Context, p harness.Provider, bin string) (Runtime, bool) {
	rt := Runtime{SSHAuthSock: os.Getenv("SSH_AUTH_SOCK")}
	if p != nil {
		rt.Provider = p
	}
	if h, err := os.UserHomeDir(); err == nil {
		rt.Home = realPath(h)
	} else {
		slog.Warn("sandbox: no home dir", "scope", "agentsandbox", "err", err)
	}
	if p != nil {
		resolved := ""
		if path, err := p.Locate(ctx, bin); err == nil {
			resolved = realPath(path)
		} else {
			slog.Warn("sandbox: agent not resolved", "scope", "agentsandbox", "agent", p.ID(), "err", err)
		}
		rt.Agent = p.SandboxNeeds(rt.Home, resolved)
	}
	var pathOK bool
	rt.PathPrefixes, pathOK = shellPathPrefixes(ctx, rt.Home)
	rt.UserTemp = getconf(ctx, "DARWIN_USER_TEMP_DIR")
	rt.UserCache = getconf(ctx, "DARWIN_USER_CACHE_DIR")
	return rt, (p == nil || rt.Agent.InstallPrefix != "") && pathOK
}

func realPath(p string) string {
	if r, err := filepath.EvalSymlinks(p); err == nil {
		return r
	}
	return p
}

// shellPathPrefixes reports ok=false when the probe ran and failed; nothing to probe is ok.
func shellPathPrefixes(ctx context.Context, home string) ([]string, bool) {
	shell := os.Getenv("SHELL")
	if !filepath.IsAbs(shell) || home == "" {
		return nil, true
	}
	sctx, cancel := context.WithTimeout(ctx, 5*time.Second)
	defer cancel()
	out, err := toolexec.RunIO(sctx, shell, []string{"-l", "-i", "-c", `printf %s "$PATH"`}, "", os.Environ(), nil)
	if err != nil {
		slog.Warn("sandbox: login shell PATH probe failed", "scope", "agentsandbox", "err", err)
		return nil, false
	}
	return PathPrefixes(string(out), home), true
}

// sharedHomeDirs hold user data beside their bin dir (credentials, history, app state), so a PATH
// entry in one grants only the entry, never the parent tree.
var sharedHomeDirs = []string{".local", ".docker", ".config"}

// PathPrefixes keeps each PATH entry under home as its parent (the toolchain root), or the entry
// itself when the parent is home or a shared home dir.
func PathPrefixes(pathVar, home string) []string {
	var out []string
	for _, e := range filepath.SplitList(strings.TrimSpace(pathVar)) {
		if !filepath.IsAbs(e) {
			continue
		}
		e = realPath(e)
		if !strings.HasPrefix(e, home+string(filepath.Separator)) {
			continue
		}
		prefix := filepath.Dir(e)
		if prefix == home || slices.ContainsFunc(sharedHomeDirs, func(d string) bool { return prefix == filepath.Join(home, d) }) {
			prefix = e
		}
		out = appendUnique(out, prefix)
	}
	return out
}

func getconf(ctx context.Context, name string) string {
	gctx, cancel := context.WithTimeout(ctx, 2*time.Second)
	defer cancel()
	out, err := exec.CommandContext(gctx, "getconf", name).Output()
	if err != nil {
		return ""
	}
	return realPath(strings.TrimRight(strings.TrimSpace(string(out)), "/"))
}
