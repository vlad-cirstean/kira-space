package daemon

import (
	"bufio"
	"bytes"
	"errors"
	"io"
	"os"
	"os/exec"
	"slices"
	"sync"
	"syscall"

	"github.com/creack/pty"
	"github.com/kirathecat/kira-studio/internal/drainread"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/ptyfile"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

const (
	defaultCols = 80
	defaultRows = 24
	readSize    = 32 << 10
)

func (s *Session) launch(spec proto.SpawnSpec) (*child, error) {
	path, err := exec.LookPath(spec.Argv[0])
	if err != nil {
		return nil, err
	}
	env := spec.Env
	if env == nil && s.cfg.UserEnv != nil {
		env = s.cfg.UserEnv.Env()
	}
	if env == nil && (len(spec.AddEnv) > 0 || s.cfg.Dir != "") {
		env = os.Environ()
	}
	if env != nil {
		// Helpers the child runs (kira-git, pack-bridge) dial this daemon, not the default dir.
		env = slices.Concat(env, spec.AddEnv, []string{StateEnv + "=" + s.cfg.Dir})
	}
	cmd := &exec.Cmd{Path: path, Args: spec.Argv, Dir: spec.Dir, Env: env}
	if spec.Mode == proto.ModePTY {
		return s.launchPTY(cmd, spec)
	}
	return s.launchPipe(cmd, spec)
}

func (s *Session) launchPTY(cmd *exec.Cmd, spec proto.SpawnSpec) (*child, error) {
	cols, rows := cmp2(spec.Cols, defaultCols), cmp2(spec.Rows, defaultRows)
	ptmx, err := pty.StartWithAttrs(cmd, &pty.Winsize{Cols: cols, Rows: rows}, childAttr(true))
	if err != nil {
		return nil, err
	}
	if ptmx, err = ptyfile.Pollable(ptmx); err != nil {
		_ = cmd.Process.Kill()
		_ = cmd.Wait()
		return nil, err
	}
	// Resize reads the descriptor that closeRd releases: the lock keeps them apart.
	var mu sync.Mutex
	closed := false
	c := &child{
		pid: cmd.Process.Pid, in: ptmx, pumps: &sync.WaitGroup{},
		closeIn: func() {}, // the terminal is one descriptor; closeRd releases it
		resize: func(cols, rows uint16) error {
			mu.Lock()
			defer mu.Unlock()
			if closed {
				return ErrExited
			}
			return ptyfile.SetSize(ptmx, &pty.Winsize{Cols: cols, Rows: rows})
		},
		wait: func() (int, int) { return waitCmd(cmd) },
		closeRd: func() {
			mu.Lock()
			defer mu.Unlock()
			closed = true
			_ = ptmx.Close()
		},
	}
	out := c.drain(ptmx, c.closeRd)
	c.pumps.Go(func() { s.pumpOutput(out) })
	return c, nil
}

// drain wraps one of the child's read sides; cut closes it. A holder that made the read wait out
// the grace is killed with the group.
func (c *child) drain(r io.Reader, cut func()) *drainread.Reader {
	d := drainread.New(r, func() {
		_ = procgroup.Kill(c.pid, syscall.SIGKILL)
		cut()
	})
	c.reads = append(c.reads, d)
	return d
}

func cmp2(v, def uint16) uint16 {
	if v == 0 {
		return def
	}
	return v
}

func (s *Session) launchPipe(cmd *exec.Cmd, spec proto.SpawnSpec) (*child, error) {
	inR, inW, err := os.Pipe()
	if err != nil {
		return nil, err
	}
	outR, outW, err := os.Pipe()
	if err != nil {
		return nil, errors.Join(err, closeAll(inR, inW))
	}
	errR, errW, err := os.Pipe()
	if err != nil {
		return nil, errors.Join(err, closeAll(inR, inW, outR, outW))
	}
	cmd.Stdin, cmd.Stdout, cmd.Stderr = inR, outW, errW
	cmd.SysProcAttr = childAttr(false)
	startErr := cmd.Start()
	// The child holds its own copies; ours would keep the pipes open past its exit.
	_ = closeAll(inR, outW, errW)
	if startErr != nil {
		return nil, errors.Join(startErr, closeAll(inW, outR, errR))
	}
	c := &child{
		pid: cmd.Process.Pid, in: inW, pumps: &sync.WaitGroup{},
		wait:    func() (int, int) { return waitCmd(cmd) },
		closeIn: func() { _ = inW.Close() },
		closeRd: func() { _ = closeAll(outR, errR, inW) },
	}
	stdout := c.drain(outR, func() { _ = outR.Close() })
	stderr := c.drain(errR, func() { _ = errR.Close() })
	c.pumps.Go(func() { s.pumpLines(stdout, proto.StreamStdout) })
	c.pumps.Go(func() { s.pumpLines(stderr, proto.StreamStderr) })
	if spec.Stdin != nil || spec.CloseStdin {
		c.pumps.Go(func() {
			if len(spec.Stdin) > 0 {
				_, _ = inW.Write(spec.Stdin)
			}
			if spec.CloseStdin {
				_ = inW.Close()
			}
		})
	}
	return c, nil
}

func closeAll(fs ...*os.File) error {
	var err error
	for _, f := range fs {
		err = errors.Join(err, f.Close())
	}
	return err
}

// waitCmd reaps the child: exit code, or -1 and the signal number when a signal ended it.
func waitCmd(cmd *exec.Cmd) (code, sig int) {
	err := cmd.Wait()
	if err == nil {
		return 0, 0
	}
	var ee *exec.ExitError
	if errors.As(err, &ee) {
		if ws, ok := ee.Sys().(syscall.WaitStatus); ok && ws.Signaled() {
			return -1, int(ws.Signal())
		}
		return ee.ExitCode(), 0
	}
	return -1, 0
}

// pumpOutput journals PTY bytes. Reading stops while the disk is full, so the child blocks on its
// write and no byte is dropped.
func (s *Session) pumpOutput(r io.Reader) {
	buf := make([]byte, readSize)
	for {
		n, err := r.Read(buf)
		if n > 0 {
			if _, aerr := s.record(journal.KindOutput, bytes.Clone(buf[:n])); aerr != nil {
				s.log.Error("output record failed", "err", aerr.Error())
				return
			}
		}
		if err != nil {
			return
		}
	}
}

// pumpLines journals one record per line; a line over proto.MaxLine goes out in chunks.
func (s *Session) pumpLines(r io.Reader, stream uint8) {
	br := bufio.NewReaderSize(r, proto.MaxLine)
	emit := func(text []byte, partial bool) bool {
		_, err := s.recordPayload(journal.KindLine, &proto.LinePayload{Stream: stream, Partial: partial, Text: bytes.Clone(text), At: s.now()})
		if err != nil {
			s.log.Error("line record failed", "err", err.Error())
		}
		return err == nil
	}
	for {
		line, err := br.ReadSlice('\n')
		switch {
		case err == nil:
			if !emit(line[:len(line)-1], false) {
				return
			}
		case errors.Is(err, bufio.ErrBufferFull):
			if !emit(line, true) {
				return
			}
		default:
			if len(line) > 0 {
				emit(line, false)
			}
			return
		}
	}
}
