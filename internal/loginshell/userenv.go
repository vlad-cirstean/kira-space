package loginshell

import (
	"bufio"
	"context"
	"log/slog"
	"os"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// userEnvNames are the toolchain locators read from the login shell: no secret, never logged.
var userEnvNames = []string{
	"PATH", "KUBECONFIG", "NVM_DIR", "NVM_BIN", "VOLTA_HOME", "BUN_INSTALL", "PNPM_HOME",
	"GOPATH", "GOROOT", "GOBIN", "CARGO_HOME", "RUSTUP_HOME", "ASDF_DIR", "ASDF_DATA_DIR",
	"MISE_DATA_DIR", "PYENV_ROOT", "JAVA_HOME", "HOMEBREW_PREFIX",
}

// UserEnvOptions configures NewUserEnv.
type UserEnvOptions struct {
	Base  func() []string // process environment; nil is os.Environ
	Probe bool            // false: Base as is plus SHELL (flow tests, runnertest)
}

// UserEnv is the environment of a child that runs the user's code: the process environment plus
// what the login shell's profile adds. Resolved once.
type UserEnv struct {
	o      UserEnvOptions
	once   sync.Once
	done   chan struct{}
	final  []string
	ctx    context.Context
	cancel context.CancelFunc
}

func NewUserEnv(o UserEnvOptions) *UserEnv {
	if o.Base == nil {
		o.Base = os.Environ
	}
	ctx, cancel := context.WithCancel(context.Background())
	return &UserEnv{o: o, done: make(chan struct{}), ctx: ctx, cancel: cancel}
}

// Start resolves in the background; idempotent. Without Probe there is nothing to resolve.
func (u *UserEnv) Start() {
	if !u.o.Probe {
		return
	}
	u.once.Do(func() {
		base := u.o.Base()
		go func() {
			u.final = u.resolve(u.ctx, base)
			close(u.done)
		}()
	})
}

// Stop ends the probe and waits until its shell is gone: it runs in its own session, so it would
// outlive this process. Later calls answer without a probe.
func (u *UserEnv) Stop() {
	if !u.o.Probe {
		return
	}
	u.cancel()
	u.once.Do(func() {
		u.final = u.unprobed()
		close(u.done)
	})
	<-u.done
}

// Env waits for the resolution, bounded by the probe timeout. The slice is the caller's to extend.
func (u *UserEnv) Env() []string {
	if !u.o.Probe {
		return u.unprobed()
	}
	u.Start()
	<-u.done
	return slices.Clone(u.final)
}

// Current is the resolved environment when done, else Base; it never waits.
func (u *UserEnv) Current() []string {
	if !u.o.Probe {
		return u.unprobed()
	}
	select {
	case <-u.done:
		return slices.Clone(u.final)
	default:
		return u.o.Base()
	}
}

func (u *UserEnv) unprobed() []string {
	base := u.o.Base()
	return mergeUserEnv(base, nil, userShell(base))
}

func (u *UserEnv) resolve(ctx context.Context, base []string) []string {
	shell := userShell(base)
	if runtime.GOOS == "windows" {
		return base
	}
	dir := envValue(base, "HOME")
	if dir == "" {
		dir = "/"
	}
	probed, err := probeShell(ctx, shell, base, dir, userEnvNames)
	if err != nil {
		if ctx.Err() == nil {
			slog.Warn("shell environment probe failed", "scope", "loginshell", "err", err)
		}
		return mergeUserEnv(base, nil, shell)
	}
	return mergeUserEnv(base, probed, shell)
}

// userShell is SHELL from base when absolute and executable, else the passwd shell of the current
// uid, else DefaultShell.
func userShell(base []string) string {
	if sh := envValue(base, "SHELL"); sh != "" && sh[0] == '/' && IsExecutableFile(sh) {
		return sh
	}
	if sh := passwdShell(os.Getuid()); sh != "" && IsExecutableFile(sh) {
		return sh
	}
	return DefaultShell
}

func passwdShell(uid int) string {
	f, _, err := fileservice.Host().Open("/etc/passwd")
	if err != nil {
		return ""
	}
	defer func() { _ = f.Close() }()
	want := strconv.Itoa(uid)
	sc := bufio.NewScanner(f)
	for sc.Scan() {
		fields := strings.Split(sc.Text(), ":")
		if len(fields) == 7 && fields[2] == want {
			return fields[6]
		}
	}
	return ""
}

func envValue(env []string, name string) string {
	for i := len(env) - 1; i >= 0; i-- {
		if k, v, ok := strings.Cut(env[i], "="); ok && k == name {
			return v
		}
	}
	return ""
}

func hasEnv(env []string, name string) bool {
	for _, kv := range env {
		if k, _, ok := strings.Cut(kv, "="); ok && k == name {
			return true
		}
	}
	return false
}

// mergeUserEnv: login PATH entries first, then base entries not yet present, empty entries
// dropped. Other probed names only fill a name base lacks. SHELL is filled when absent.
func mergeUserEnv(base []string, probed map[string]string, shell string) []string {
	out := slices.Clone(base)
	if login := probed["PATH"]; login != "" {
		seen := map[string]bool{}
		var entries []string
		for _, e := range strings.Split(login+":"+envValue(base, "PATH"), ":") {
			if e != "" && !seen[e] {
				seen[e] = true
				entries = append(entries, e)
			}
		}
		out = setEnv(out, "PATH", strings.Join(entries, ":"))
	}
	for _, n := range userEnvNames {
		if v, ok := probed[n]; ok && n != "PATH" && !hasEnv(out, n) {
			out = append(out, n+"="+v)
		}
	}
	if !hasEnv(out, "SHELL") {
		out = append(out, "SHELL="+shell)
	}
	return out
}

func setEnv(env []string, name, value string) []string {
	out := make([]string, 0, len(env)+1)
	for _, kv := range env {
		if k, _, ok := strings.Cut(kv, "="); !ok || k != name {
			out = append(out, kv)
		}
	}
	return append(out, name+"="+value)
}
