package execcmd

import (
	"context"
	"log/slog"
	"os"
	"sync"

	"github.com/kirathecat/kira-studio/internal/loginshell"
)

// Env is the environment a spawned command of this CLI gets: the minimal basics, PassEnv variables
// that are set, then SetEnv.
func (e Entry) Env(path string) []string {
	env := MinimalEnv(path, "")
	for _, k := range e.PassEnv {
		if v := os.Getenv(k); v != "" {
			env = append(env, k+"="+v)
		}
	}
	return append(env, e.SetEnv...)
}

// Env is the PATH and kubeconfig list exec runs commands with.
type Env struct {
	Path       string
	Kubeconfig string
}

// ProbeEnv reads PATH and KUBECONFIG from the user's login shell, once per app run. A Finder-launched
// app has no KUBECONFIG and a PATH without Homebrew; the login shell knows both. A failed probe
// falls back to the process environment.
func ProbeEnv() func() Env {
	var (
		once sync.Once
		env  Env
	)
	return func() Env {
		once.Do(func() { env = probeEnv(context.Background()) })
		return env
	}
}

func probeEnv(ctx context.Context) Env {
	base := Env{Path: os.Getenv("PATH"), Kubeconfig: os.Getenv("KUBECONFIG")}
	got, err := loginshell.ProbeEnv(ctx, []string{"PATH", "KUBECONFIG"})
	if err != nil {
		slog.Warn("shell environment probe failed", "scope", "exec", "err", err)
		return base
	}
	if p := got["PATH"]; p != "" {
		base.Path = p
	}
	if base.Kubeconfig == "" {
		base.Kubeconfig = got["KUBECONFIG"]
	}
	return base
}
