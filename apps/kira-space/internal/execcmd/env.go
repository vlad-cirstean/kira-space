package execcmd

import (
	"os"
	"strings"
)

// Env is a spawned command's environment: minimal basics, PassEnv variables that are set, then
// SetEnv.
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

// EnvOf reads PATH and KUBECONFIG from the user environment, resolved once per app run.
func EnvOf(vars func() []string) func() Env {
	return func() Env {
		var env Env
		for _, kv := range vars() {
			switch k, v, _ := strings.Cut(kv, "="); k {
			case "PATH":
				env.Path = v
			case "KUBECONFIG":
				env.Kubeconfig = v
			}
		}
		return env
	}
}
