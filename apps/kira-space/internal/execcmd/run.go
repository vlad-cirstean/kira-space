package execcmd

import (
	"context"
	"errors"
	"fmt"
	iofs "io/fs"
	"os"
	"os/exec"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// Output is what one run produced; Stdout is empty when a `>` redirect took it.
type Output struct {
	Stdout   string
	Stderr   string
	ExitCode int
	// Truncated says Stdout is the last TailBytes of a longer stream.
	Truncated bool
}

// TailBytes is how much stdout a run keeps (the last 2 MiB), so endless streams still return
// output.
const TailBytes = 2 << 20

// MinimalEnv is a spawned command's environment: PATH, kubeconfig list if set, and non-credential
// basics; nothing else inherited.
func MinimalEnv(path, kubeconfig string) []string {
	env := []string{"PATH=" + path}
	if kubeconfig != "" {
		env = append(env, "KUBECONFIG="+kubeconfig)
	}
	for _, k := range []string{"HOME", "USER", "TMPDIR", "LANG", "TERM"} {
		if v := os.Getenv(k); v != "" {
			env = append(env, k+"="+v)
		}
	}
	return env
}

// LookPath finds name on path without consulting the process PATH.
func LookPath(name, path string) (string, error) {
	if name == "" || filepath.Base(name) != name {
		return "", fmt.Errorf("%q is not a bare command name", name)
	}
	for _, dir := range filepath.SplitList(path) {
		if dir == "" {
			continue
		}
		cand := filepath.Join(dir, name)
		if toolexec.IsExecutable(os.Stat, cand) {
			return cand, nil
		}
	}
	return "", exec.ErrNotFound
}

// Run spawns one command with no shell; a non-zero exit or ctx end returns Output (with the cause).
func Run(ctx context.Context, c Cmd, bin, dir string, env []string) (Output, error) {
	tail, err := toolexec.RunIOTail(ctx, bin, c.Argv[1:], dir, env, nil, TailBytes)
	res := Output{Stdout: string(tail.Stdout), Truncated: tail.Truncated}
	var xe *toolexec.ExecError
	if ctx.Err() != nil {
		if errors.As(err, &xe) {
			res.Stderr = xe.Stderr
		}
		return res, context.Cause(ctx)
	}
	if errors.As(err, &xe) {
		res.ExitCode, res.Stderr = xe.ExitCode, xe.Stderr
		err = nil
	}
	if err != nil {
		return Output{}, err
	}
	return res, nil
}

// CheckRedirect says whether res can fill the redirect target before writing; a truncated stream is
// refused.
func CheckRedirect(c Cmd, res Output) error {
	if len(c.Redirects) > 0 && res.Truncated {
		return fmt.Errorf("output is over %d MiB: %s is not written, since it would hold only the last part. Narrow the command or drop the redirect", TailBytes>>20, c.Redirects[0].Path)
	}
	return nil
}

// ApplyRedirect writes stdout to the command's `>` or `>>` target; Stdout empties on success.
func ApplyRedirect(c Cmd, res Output) (Output, error) {
	if len(c.Redirects) == 0 {
		return res, nil
	}
	target := c.Redirects[0]
	if err := CheckRedirect(c, res); err != nil {
		return res, err
	}
	if err := writeRedirect(target, res.Stdout); err != nil {
		return res, err
	}
	res.Stdout = ""
	return res, nil
}

// writeRedirect replaces (`>`) or extends (`>>`) the redirect target with data.
func writeRedirect(r Redirect, data string) error {
	fs := fileservice.Host()
	out := []byte(data)
	if r.Op == ">>" {
		old, err := fs.ReadFile(r.Path)
		if err != nil && !errors.Is(err, iofs.ErrNotExist) {
			return fmt.Errorf("write %s: %w", r.Path, err)
		}
		out = append(old, out...)
	}
	if _, err := fs.Write(r.Path, out, fileservice.WriteOptions{Perm: 0o644, KeepPerm: true}); err != nil {
		return fmt.Errorf("write %s: %w", r.Path, err)
	}
	return nil
}
