package hostgit

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// ErrStreamingStdin refuses a Spec that asks for a live stdin: GitExec runs one command to the
// end, so a persistent `cat-file --batch` has no host form.
var ErrStreamingStdin = errors.New("hostgit: a host runs git to completion; no streaming stdin")

// Runner is a gitclient.Runner whose git runs in a host. Spec.Dir is a path in the host. The
// desktop's git path is ignored. Selection is per task, so a host task builds its Repo with one of
// these and a local task keeps the exec runner.
type Runner struct {
	Exec Exec
}

// Start runs spec to the end and returns a Process that already holds the answer.
func (r Runner) Start(ctx context.Context, _ string, spec gitclient.Spec) (gitclient.Process, error) {
	if spec.Stdin {
		return nil, ErrStreamingStdin
	}
	var env []string
	for _, e := range spec.Env {
		if !strings.HasPrefix(e, "GIT_") {
			return nil, fmt.Errorf("hostgit: env %q cannot reach a host", strings.SplitN(e, "=", 2)[0])
		}
		env = append(env, e)
	}
	p := &hostProcess{done: make(chan struct{})}
	go func() {
		defer close(p.done)
		res, err := r.Exec.Raw(ctx, spec.Dir, gitclient.HostArgv(spec), env)
		if err != nil {
			p.err = err
			return
		}
		p.res = gitclient.Result{Stdout: res.Stdout, Stderr: res.Stderr, ExitCode: res.Code}
		if spec.StdoutTail > 0 && len(p.res.Stdout) > spec.StdoutTail {
			p.res.Stdout = p.res.Stdout[len(p.res.Stdout)-spec.StdoutTail:]
			p.res.StdoutTruncated = true
		}
		if spec.OnStderr != nil && len(res.Stderr) > 0 {
			spec.OnStderr(res.Stderr)
		}
	}()
	return p, nil
}

// hostProcess is a finished-or-finishing GitExec seen as a Process.
type hostProcess struct {
	done chan struct{}
	res  gitclient.Result
	err  error

	once sync.Once
	rd   *bytes.Reader
}

// Stdout blocks on first read until the run ended.
func (p *hostProcess) Stdout() io.ReadCloser { return lazyOut{p} }

func (p *hostProcess) Stdin() io.WriteCloser { return nil }

func (p *hostProcess) Wait() (gitclient.Result, error) {
	<-p.done
	return p.res, p.err
}

// Close waits for the run: the daemon bounds it with its own timeout.
func (p *hostProcess) Close() error {
	<-p.done
	return nil
}

type lazyOut struct{ p *hostProcess }

func (l lazyOut) Read(b []byte) (int, error) {
	<-l.p.done
	l.p.once.Do(func() { l.p.rd = bytes.NewReader(l.p.res.Stdout) })
	if l.p.err != nil {
		return 0, l.p.err
	}
	return l.p.rd.Read(b)
}

func (l lazyOut) Close() error { return nil }
