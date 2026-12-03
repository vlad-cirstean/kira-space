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

// Output is what one run produced. Stdout is empty when a `>` redirect took it.
type Output struct {
	Stdout   string
	Stderr   string
	ExitCode int
	// Truncated says Stdout is the last TailBytes of a longer stream.
	Truncated bool
}

// TailBytes is how much stdout a run keeps: the last 2 MiB, so a long or endless stream still returns what it printed.
const TailBytes = 2 << 20

// MinimalEnv is the environment a spawned command gets: the caller's PATH, the kubeconfig list when
// set, and the non-credential basics a CLI needs to find its own config. Nothing else is inherited.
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

// Run spawns one command directly (never through a shell). Nothing feeds stdin and pipelines are not run.
// A redirect is not applied here: the caller writes it with ApplyRedirect once the result may be delivered. A non-zero exit is reported in Output, not as an error. A ctx that ends
// the run returns the output so far with the ctx's cause (ErrStopped, ErrTimeCap or the parent's).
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

// CheckRedirect says whether res can fill the command's redirect target, before anything is written: a
// truncated stream holds only its last part, so it is refused.
func CheckRedirect(c Cmd, res Output) error {
	if len(c.Redirects) > 0 && res.Truncated {
		return fmt.Errorf("output is over %d MiB: %s is not written, since it would hold only the last part. Narrow the command or drop the redirect", TailBytes>>20, c.Redirects[0].Path)
	}
	return nil
}

// ApplyRedirect gives a finished run's stdout to the command's `>` or `>>` target, the one writer of a
// redirect for every exec path. The parser admits at most one redirect. On success Stdout is empty; a write
// that fails returns the output with the error, so the caller fails visibly.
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
