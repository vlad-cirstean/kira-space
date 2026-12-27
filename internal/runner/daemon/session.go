// Package daemon holds the runner's agent sessions: PTY and pipe children, each with a journal,
// and the attach stream that replays the journal and then follows live. It imports nothing from
// Kira beyond the runner packages.
package daemon

import (
	"context"
	"errors"
	"io"
	"log/slog"
	"os"
	"sync"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/drainread"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

var (
	ErrExited       = errors.New("runner: session exited")
	ErrNotPTY       = errors.New("runner: session has no terminal")
	ErrNoStdin      = errors.New("runner: session has no stdin")
	ErrHookTooLarge = errors.New("runner: hook body too large")
	ErrInputBacklog = errors.New("runner: session input queue full")
)

// child is the live process behind a running session.
type child struct {
	pid     int
	in      io.WriteCloser // PTY master or pipe stdin
	resize  func(cols, rows uint16) error
	wait    func() (code, sig int)
	closeIn func() // closes the write side, ending a blocked stdin write
	closeRd func() // closes the read sides, ending the pumps
	reads   []*drainread.Reader
	pumps   *sync.WaitGroup
}

// attachment is the one live Attach stream of a session; a newer Attach cancels it.
type attachment struct{ cancel context.CancelCauseFunc }

// Session is one agent session. All methods are safe for concurrent use.
type Session struct {
	id     string
	mode   string
	digest string
	dir    string
	cfg    *Config
	log    *slog.Logger
	j      *journal.Session

	ctx    context.Context // ends appends that wait on a full disk
	cancel context.CancelFunc

	// wmu orders appends: journal seq order equals tail order. A one-slot channel hands the lock
	// to waiters first come first served, so a hook queued behind output on a full disk lands
	// before the exit record the output's end leads to; sync.Mutex lets the output writer barge.
	wmu   chan struct{}
	ended bool // the exit record is in; held under wmu, so nothing lands after it

	mu        sync.Mutex // guards everything below
	tail      []journal.Record
	tailSize  int
	last      uint64 // seq of the newest appended record
	durable   uint64 // newest seq on disk; attach streams deliver only up to it
	acked     uint64
	wake      chan struct{} // closed and replaced when durable or exited change
	att       *attachment
	seenOwner string // newest Attach accepted from a named client, and its link gen
	seenGen   uint64
	exited    bool
	exit      proto.ExitPayload
	proc      *child
	tag       proto.Tag // set before the session is published
	startMs   int64     // child start time, 0 when unknown

	inq       chan inputOp // input waiting for the child to read; drained by one writer goroutine
	inqOnce   sync.Once
	paused    *atomic.Bool // journal disk full
	syncReq   chan struct{}
	stopFlush chan struct{}
	flushDone chan struct{}
	done      chan struct{} // closed once the child ended and its exit record is in
}

func newSession(m *Manager, id, mode, digest, dir string, j *journal.Session, paused *atomic.Bool) *Session {
	ctx, cancel := context.WithCancel(m.ctx)
	last := j.LastSeq()
	return &Session{
		id: id, mode: mode, digest: digest, dir: dir, paused: paused, cfg: &m.cfg, log: m.cfg.Log.With("session", id), j: j,
		ctx: ctx, cancel: cancel, wmu: make(chan struct{}, 1),
		last: last, durable: last, wake: make(chan struct{}),
		inq:     make(chan inputOp, inputQueueLen),
		syncReq: make(chan struct{}, 1), stopFlush: make(chan struct{}), flushDone: make(chan struct{}),
		done: make(chan struct{}),
	}
}

// ID returns the session id.
func (s *Session) ID() string { return s.id }

// Done is closed once the child ended and its exit record is journaled.
func (s *Session) Done() <-chan struct{} { return s.done }

// PID is the running child's pid, 0 once it ended.
func (s *Session) PID() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.proc == nil {
		return 0
	}
	return s.proc.pid
}

// Info reports the session for List.
func (s *Session) Info() proto.SessionInfo {
	s.mu.Lock()
	defer s.mu.Unlock()
	info := proto.SessionInfo{Session: s.id, Mode: s.mode, Running: !s.exited, LastSeq: s.last, Acked: s.acked, Paused: s.paused.Load()}
	info.Tag, info.StartMs = s.tag, s.startMs
	if s.exited {
		e := s.exit
		info.Exit = &e
	} else if s.proc != nil {
		info.Pid = s.proc.pid
	}
	return info
}

func (s *Session) now() int64 { return s.cfg.Now().UnixMilli() }

// record appends one record and publishes it to the live tail. It blocks while the disk is full,
// so the caller stops reading its child and nothing is lost.
func (s *Session) record(kind journal.Kind, payload []byte) (uint64, error) {
	return s.recordWith(kind, payload, nil)
}

// recordWith is record, calling onSeq with the new seq before the record is published, so a
// caller can register interest in the record before any reader can see it.
func (s *Session) recordWith(kind journal.Kind, payload []byte, onSeq func(uint64)) (uint64, error) {
	s.wmu <- struct{}{}
	defer func() { <-s.wmu }()
	if s.ended { // a hook that queued behind the exit record
		return 0, ErrExited
	}
	seq, err := s.j.AppendWait(s.ctx, kind, payload)
	if seq != 0 {
		s.ended = kind == journal.KindExit
		if onSeq != nil {
			onSeq(seq)
		}
		s.push(journal.Record{Kind: kind, Seq: seq, Payload: payload})
		s.requestFlush()
	}
	return seq, err
}

func (s *Session) recordPayload(kind journal.Kind, v any) (uint64, error) {
	b, err := proto.Encode(v)
	if err != nil {
		return 0, err
	}
	return s.record(kind, b)
}

// push adds r to the in-memory tail. A seq jump means the journal wrote a gap record the tail
// never saw, so the tail restarts and streams behind it replay from disk.
func (s *Session) push(r journal.Record) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if r.Seq != s.last+1 {
		clear(s.tail)
		s.tail, s.tailSize = s.tail[:0], 0
	}
	s.last = r.Seq
	s.tail = append(s.tail, r)
	s.tailSize += len(r.Payload) + 16
	for s.tailSize > s.cfg.TailBytes && len(s.tail) > 1 {
		s.tailSize -= len(s.tail[0].Payload) + 16
		s.tail[0] = journal.Record{}
		s.tail = s.tail[1:]
	}
}

func (s *Session) requestFlush() {
	select {
	case s.syncReq <- struct{}{}:
	default:
	}
}

// broadcast wakes every attach stream; s.mu held.
func (s *Session) broadcast() {
	close(s.wake)
	s.wake = make(chan struct{})
}

// flushLoop is the group commit: it fsyncs the journal, then raises the durable mark, so a client
// never holds a record a daemon crash could un-write and whose seq a later record would reuse.
func (s *Session) flushLoop() {
	defer close(s.flushDone)
	gap := s.cfg.FlushGap
	failing := false
	for {
		select {
		case <-s.syncReq:
		case <-s.stopFlush:
			return
		}
		s.mu.Lock()
		target := s.last
		s.mu.Unlock()
		if err := s.j.Sync(); err != nil {
			// A persistent error (EIO, read-only remount) would log every gap: warn on the state
			// change only and stretch the gap up to maxSyncGap.
			if !failing {
				s.log.Warn("journal sync failed", "err", err.Error())
			}
			failing = true
			gap = min(gap*2, maxSyncGap)
			s.requestFlush() // the gap below spaces the next try
		} else {
			if failing {
				s.log.Info("journal sync recovered")
			}
			failing, gap = false, s.cfg.FlushGap
			s.mu.Lock()
			if target > s.durable {
				s.durable = target
				s.broadcast()
			}
			s.mu.Unlock()
		}
		select {
		case <-time.After(gap):
		case <-s.stopFlush:
			return
		}
	}
}

// maxSyncGap caps the pause between failing journal syncs.
const maxSyncGap = time.Second

// AppendHook journals a hook event and returns once it is on disk, so the agent proceeds only
// after the event is durable.
func (s *Session) AppendHook(terminal string, body []byte) (uint64, error) {
	return s.appendHookWith(terminal, body, nil)
}

func (s *Session) appendHookWith(terminal string, body []byte, onSeq func(uint64)) (uint64, error) {
	if len(body) > proto.MaxHookBody {
		return 0, ErrHookTooLarge
	}
	s.mu.Lock()
	exited := s.exited
	s.mu.Unlock()
	if exited {
		return 0, ErrExited
	}
	b, err := proto.Encode(&proto.HookPayload{Terminal: terminal, Body: body, At: s.now()})
	if err != nil {
		return 0, err
	}
	return s.recordWith(journal.KindHook, b, onSeq)
}

// Ack records the highest seq the client applied. Nothing is deleted on it; only output
// retention drops records.
func (s *Session) Ack(seq uint64) {
	s.mu.Lock()
	s.acked = max(s.acked, seq)
	s.mu.Unlock()
}

func (s *Session) running() (*child, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.exited || s.proc == nil {
		return nil, ErrExited
	}
	return s.proc, nil
}

// Write sends bytes to the PTY or to the pipe session's stdin.
func (s *Session) Write(p []byte) error {
	c, err := s.running()
	if err != nil {
		return err
	}
	if c.in == nil {
		return ErrNoStdin
	}
	_, err = c.in.Write(p)
	return err
}

// inputQueueLen bounds the input ops queued per session while the child does not read.
const inputQueueLen = 64

type inputOp struct {
	data []byte
	eof  bool
}

// QueueInput hands bytes (and then an optional stdin close) to the session's writer goroutine, so
// a child that stops reading never blocks the caller's control stream. A full queue returns
// ErrInputBacklog; the input is dropped.
func (s *Session) QueueInput(data []byte, eof bool) error {
	c, err := s.running()
	if err != nil {
		return err
	}
	if c.in == nil {
		return ErrNoStdin
	}
	s.inqOnce.Do(func() { go s.inputLoop() })
	select {
	case s.inq <- inputOp{data: data, eof: eof}:
		return nil
	default:
		return ErrInputBacklog
	}
}

func (s *Session) inputLoop() {
	for {
		select {
		case op := <-s.inq:
			var err error
			if len(op.data) > 0 {
				err = s.Write(op.data)
			}
			if err == nil && op.eof {
				err = s.CloseInput()
			}
			if err != nil && !errors.Is(err, ErrExited) {
				s.log.Info("queued input failed", "err", err.Error())
			}
		case <-s.done:
			return
		case <-s.ctx.Done():
			return
		}
	}
}

// CloseInput closes a pipe session's stdin.
func (s *Session) CloseInput() error {
	c, err := s.running()
	if err != nil {
		return err
	}
	if c.in == nil {
		return ErrNoStdin
	}
	// A child that already exited closed its stdin: closing again is not a failure.
	if err := c.in.Close(); err != nil && !errors.Is(err, os.ErrClosed) {
		return err
	}
	return nil
}

// Resize sets the PTY size and journals it, so a replayed terminal resizes in step.
func (s *Session) Resize(cols, rows uint16) error {
	c, err := s.running()
	if err != nil {
		return err
	}
	if c.resize == nil {
		return ErrNotPTY
	}
	if err := c.resize(cols, rows); err != nil {
		return err
	}
	_, err = s.recordPayload(journal.KindMeta, &proto.MetaPayload{Op: proto.MetaResize, Cols: cols, Rows: rows, At: s.now()})
	return err
}

// Signal sends sig to the child's whole process group.
func (s *Session) Signal(sig syscall.Signal) error {
	c, err := s.running()
	if err != nil {
		return err
	}
	return procgroup.Kill(c.pid, sig)
}

// Kill ends the child's process group.
func (s *Session) Kill() error { return s.Signal(syscall.SIGKILL) }

// finish runs after the child ended: it drains the pumps, journals the exit and publishes it.
func (s *Session) finish(c *child) {
	code, sig := c.wait()
	for _, r := range c.reads {
		r.Expire(s.cfg.DrainGrace)
	}
	drained := make(chan struct{})
	go func() { c.pumps.Wait(); close(drained) }()
	select {
	case <-drained:
	case <-time.After(s.cfg.DrainGrace):
		// A group member may still hold the pipe or terminal: end the group. The pumps then read
		// what is left; each cuts its own side if a holder outside the group keeps it open.
		_ = procgroup.Kill(c.pid, syscall.SIGKILL)
		c.closeIn()
		<-drained
	}
	c.closeRd()
	e := proto.ExitPayload{Code: code, Signal: sig, At: s.now()}
	if _, err := s.recordPayload(journal.KindExit, &e); err != nil {
		s.log.Error("exit record failed", "err", err.Error())
	}
	s.markExited(e)
	close(s.done)
}

func (s *Session) markExited(e proto.ExitPayload) {
	s.mu.Lock()
	s.exited, s.exit, s.proc = true, e, nil
	s.broadcast()
	s.mu.Unlock()
	s.requestFlush()
	if err := writeMeta(s.dir, func(m *meta) { m.Exited, m.Exit = true, &e }); err != nil {
		s.log.Error("session meta write failed", "err", err.Error())
	}
}

// stop ends the flusher and closes the journal; the child must have ended.
func (s *Session) stop() error {
	s.cancel()
	close(s.stopFlush)
	<-s.flushDone
	return s.j.Close()
}

func (s *Session) remove() error {
	err := s.stop()
	if rerr := os.Remove(metaPath(s.dir)); rerr != nil && !errors.Is(rerr, os.ErrNotExist) {
		err = errors.Join(err, rerr)
	}
	return errors.Join(err, s.j.Remove(), os.RemoveAll(s.dir))
}
