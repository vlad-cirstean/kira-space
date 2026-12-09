package transport

import (
	"context"
	"errors"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
	"time"
)

const (
	// StderrCap bounds the stderr a process link keeps; the rest is read and dropped.
	StderrCap = 64 << 10
	// closeGrace is how long Close waits for the process to leave after its stdin ends.
	closeGrace = 2 * time.Second
)

// ProcStdio starts a process and uses its stdin and stdout as the link. Docker uses
// `docker exec -i <container> kira-runner --stdio`; SSH later uses
// `ssh -T host kira-runner --stdio`. The process is only a pipe to the runner daemon: agents live
// in the daemon and outlive it.
type ProcStdio struct {
	Argv []string
	// Env is added to the process environment (later entries win).
	Env []string
	// Tag is the transport name: "docker:<host>", later "ssh:<host>". Argv[0] when empty.
	Tag string
	// Stderr receives the first StderrCap bytes the process writes to stderr (nil drops them).
	Stderr io.Writer
}

func (p ProcStdio) Name() string {
	if p.Tag != "" {
		return p.Tag
	}
	if len(p.Argv) > 0 {
		return filepath.Base(p.Argv[0])
	}
	return "proc"
}

var newProc = exec.Command

// Dial starts the process. ctx only gates the start: the link outlives it and ends at Close or
// when the process exits.
func (p ProcStdio) Dial(ctx context.Context) (Link, error) {
	if len(p.Argv) == 0 {
		return nil, errors.New("transport: no command")
	}
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	// Own pipes, so Wait never closes a descriptor the reader still drains.
	inR, inW, err := os.Pipe()
	if err != nil {
		return nil, err
	}
	outR, outW, err := os.Pipe()
	if err != nil {
		_, _ = inR.Close(), inW.Close()
		return nil, err
	}
	cmd := newProc(p.Argv[0], p.Argv[1:]...)
	cmd.Env = append(os.Environ(), p.Env...)
	cmd.Stdin, cmd.Stdout = inR, outW
	if p.Stderr != nil {
		cmd.Stderr = &capWriter{w: p.Stderr, left: StderrCap}
	}
	cmd.WaitDelay = closeGrace
	err = cmd.Start()
	// The child holds its own copies; ours would keep the pipes open past its exit.
	_, _ = inR.Close(), outW.Close()
	if err != nil {
		_, _ = inW.Close(), outR.Close()
		return nil, err
	}
	l := &procLink{cmd: cmd, in: inW, out: outR, exited: make(chan struct{})}
	go func() {
		l.waitErr = cmd.Wait()
		close(l.exited)
	}()
	return l, nil
}

type procLink struct {
	cmd     *exec.Cmd
	in      *os.File
	out     *os.File
	exited  chan struct{}
	waitErr error
	once    sync.Once
}

func (l *procLink) Read(b []byte) (int, error)  { return l.out.Read(b) }
func (l *procLink) Write(b []byte) (int, error) { return l.in.Write(b) }

// Close ends the process's stdin so the shim leaves, kills it when it does not within closeGrace,
// and waits for it.
func (l *procLink) Close() error {
	l.once.Do(func() {
		_ = l.in.Close()
		select {
		case <-l.exited:
		case <-time.After(closeGrace):
			_ = l.cmd.Process.Kill()
			<-l.exited
		}
		_ = l.out.Close()
	})
	return nil
}

// capWriter passes the first left bytes on and swallows the rest.
type capWriter struct {
	w    io.Writer
	left int
}

func (c *capWriter) Write(b []byte) (int, error) {
	if c.left > 0 {
		k := min(len(b), c.left)
		_, _ = c.w.Write(b[:k])
		c.left -= k
	}
	return len(b), nil
}
