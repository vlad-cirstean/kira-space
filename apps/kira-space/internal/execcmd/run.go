package execcmd

import (
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/toolexec"
)

// Output is what one run produced. Stdout is empty when a `>` redirect took it.
type Output struct {
	Stdout   string
	Stderr   string
	ExitCode int
}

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

// Run spawns one command directly (never through a shell). Redirects are applied around the
// process: `<` feeds its stdin, `>` and `>>` receive its stdout. Pipelines are not run: the caller
// refuses more than one command. A non-zero exit is reported in Output, not as an error.
func Run(ctx context.Context, c Cmd, bin, dir string, env []string) (Output, error) {
	var stdin []byte
	var outFile *Redirect
	for i, r := range c.Redirects {
		switch r.Op {
		case "<":
			b, err := os.ReadFile(r.Path)
			if err != nil {
				return Output{}, fmt.Errorf("read %s: %w", r.Path, err)
			}
			stdin = b
		default:
			outFile = &c.Redirects[i]
		}
	}
	out, err := toolexec.RunIO(ctx, bin, c.Argv[1:], dir, env, stdin)
	res := Output{Stdout: string(out)}
	var xe *toolexec.ExecError
	if errors.As(err, &xe) {
		res.ExitCode, res.Stderr = xe.ExitCode, xe.Stderr
		err = nil
	}
	if err != nil {
		return Output{}, err
	}
	if outFile != nil {
		flag := os.O_WRONLY | os.O_CREATE | os.O_TRUNC
		if outFile.Op == ">>" {
			flag = os.O_WRONLY | os.O_CREATE | os.O_APPEND
		}
		f, ferr := os.OpenFile(outFile.Path, flag, 0o644)
		if ferr != nil {
			return res, fmt.Errorf("write %s: %w", outFile.Path, ferr)
		}
		_, werr := f.WriteString(res.Stdout)
		cerr := f.Close()
		if werr != nil || cerr != nil {
			return res, fmt.Errorf("write %s: %w", outFile.Path, errors.Join(werr, cerr))
		}
		res.Stdout = ""
	}
	return res, nil
}
