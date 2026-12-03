package execcmd

import (
	"context"
	"os"
	"regexp"
	"strconv"
	"time"
)

// Status kinds.
const (
	StatusBuiltin  = "builtin"
	StatusOK       = "ok"
	StatusNotFound = "notFound"
)

// Status is whether one CLI is usable on this machine.
type Status struct {
	Kind    string `json:"kind"`
	Path    string `json:"path,omitempty"`
	Version string `json:"version,omitempty"`
	Reason  string `json:"reason,omitempty"`
}

var reVersion = regexp.MustCompile(`v?(\d+\.\d+(?:\.\d+)?)`)

const detectTimeout = 5 * time.Second

// Detect finds e's binary on path and reads its version. The version command runs with a minimal
// environment (no kubeconfig, no credential variables) and never reads config or token files.
func Detect(ctx context.Context, e Entry, path string) Status {
	if e.Builtin {
		return Status{Kind: StatusBuiltin}
	}
	bin, err := LookPath(e.Binary, path)
	if err != nil {
		return Status{Kind: StatusNotFound, Reason: e.Binary + " is not on the PATH exec uses (your login shell's PATH)"}
	}
	st := Status{Kind: StatusOK, Path: bin}
	ctx, cancel := context.WithTimeout(ctx, detectTimeout)
	defer cancel()
	argv := append([]string{e.Binary}, e.VersionArgs...)
	out, err := Run(ctx, Cmd{Argv: argv}, bin, os.TempDir(), MinimalEnv(path, ""))
	if err != nil {
		st.Reason = "version check failed: " + err.Error()
		return st
	}
	if out.ExitCode != 0 {
		st.Reason = "version check exited with code " + itoa(out.ExitCode)
		return st
	}
	if m := reVersion.FindStringSubmatch(out.Stdout + "\n" + out.Stderr); m != nil {
		st.Version = m[1]
	}
	return st
}

func itoa(n int) string { return strconv.Itoa(n) }
