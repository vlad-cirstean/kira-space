package execcmd

import "os"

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
