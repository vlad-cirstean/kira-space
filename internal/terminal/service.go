package terminal

import (
	"encoding/base64"
	"os"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Only LaunchKindAgent counts toward OpenParams.Agent: a custom script running `claude` is a
// script, deliberately, never a heuristic.
const (
	LaunchKindShell  = "shell"
	LaunchKindAgent  = "agent"
	LaunchKindScript = "script"
)

func ValidLaunchKind(v string) bool {
	switch v {
	case "", LaunchKindShell, LaunchKindAgent, LaunchKindScript:
		return true
	default:
		return false
	}
}

// MaxDim bounds cols and rows to [1, 1000] so a malformed arg cannot ask for an absurd winsize.
const MaxDim = 1000

// MaxCommandBytes bounds an Open command under macOS's ARG_MAX (1 MiB), giving E_BAD_REQUEST
// instead of an opaque E2BIG.
const MaxCommandBytes = 64 * 1024

func ValidDim(n int) bool { return n >= 1 && n <= MaxDim }

// DefaultCwd is the user's home for an unscoped launch, "" when unresolvable so a missing home
// never fails boot.
func DefaultCwd() string {
	home, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	return home
}

// Service is separate from BoundService, which embedding it would also bind OpenWithCoalescedOutput
// and positional methods to.
type Service struct {
	Emit     appevent.Emitter
	Registry *Registry
	OnInput  func(terminalID string, data []byte)
}

// Write decodes dataB64 into the pty; a no-op for an id with no live session (a keystroke can race
// shell exit).
func (s *Service) Write(terminalID, dataB64 string) error {
	if terminalID == "" {
		return ipcerr.Required("terminalId")
	}
	data, err := base64.StdEncoding.DecodeString(dataB64)
	if err != nil {
		return ipcerr.Contract("data must be base64")
	}
	if err := s.Registry.Write(terminalID, data); err != nil {
		return ipcerr.Internal(err.Error())
	}
	if s.OnInput != nil {
		s.OnInput(terminalID, data)
	}
	return nil
}

// Resize sets the pty winsize; a no-op for an id with no live session.
func (s *Service) Resize(terminalID string, cols, rows int) error {
	if terminalID == "" {
		return ipcerr.Required("terminalId")
	}
	if !ValidDim(cols) || !ValidDim(rows) {
		return ipcerr.Contract("cols/rows must be within [1, 1000]")
	}
	if err := s.Registry.Resize(terminalID, uint16(cols), uint16(rows)); err != nil {
		return ipcerr.Internal(err.Error())
	}
	return nil
}

func (s *Service) Close(terminalID string) error {
	if terminalID == "" {
		return ipcerr.Required("terminalId")
	}
	s.Registry.Close(terminalID)
	return nil
}

// OpenWithCoalescedOutput is what each app's Open calls; tap sees every chunk before the coalescer,
// onExit runs after the exit event.
func (s *Service) OpenWithCoalescedOutput(p OpenParams, windowKey, terminalID string, tap func([]byte), onExit func()) (*Session, error) {
	return s.open(p, newOutputCoalescer(s.Emit, windowKey, terminalID), terminalID, tap, onExit)
}

// Reattach registers a child that already runs (p.Backend) with its output held. Nothing reaches
// a window until one adopts the terminal (Registry.Reown, then Adopt); the buffer keeps the newest
// maxHeldBytes meanwhile.
func (s *Service) Reattach(p OpenParams, terminalID string, tap func([]byte), onExit func()) (*Session, error) {
	c := newOutputCoalescer(s.Emit, p.WindowKey, terminalID)
	if _, err := c.hold(); err != nil {
		return nil, err
	}
	return s.open(p, c, terminalID, tap, onExit)
}

func (s *Service) open(p OpenParams, coalescer *outputCoalescer, terminalID string, tap func([]byte), onExit func()) (*Session, error) {
	coalescer.onDone = func() { s.Registry.untrackOutput(terminalID, coalescer) }
	p.OnData = coalescer.push
	if tap != nil {
		p.OnData = func(b []byte) {
			tap(b)
			coalescer.push(b)
		}
	}
	p.OnExit = func(code int, exitErr error) {
		msg := ""
		if exitErr != nil {
			msg = exitErr.Error()
		}
		coalescer.finish(code, msg)
		if onExit != nil {
			onExit()
		}
	}
	p.out = coalescer
	return s.Registry.Open(p)
}

const (
	coalesceInterval = 16 * time.Millisecond
	coalesceMaxBytes = 64 * 1024
)

// Event is ChannelTerminal's payload (terminalEventSchema in packages/shared/protocol/events.ts): a
// coalesced chunk or the exit.
type Event struct {
	TerminalID string `json:"terminalId"`
	Data       string `json:"data,omitempty"` // base64, absent on the exit event
	// End is the cumulative output byte count including this chunk; a window adopting a moved
	// terminal orders live chunks by it.
	End      int64  `json:"end"`
	Exited   bool   `json:"exited"`
	ExitCode *int   `json:"exitCode,omitempty"`
	Error    string `json:"error,omitempty"`
}

type outputCoalescerFinal struct {
	exitCode int
	errMsg   string
}

const maxHeldBytes = 1 << 20

// Lock order: Registry.mu, then mu. flush never takes Registry.mu while holding mu.
type outputCoalescer struct {
	emit       appevent.Emitter
	terminalID string
	gen        *appevent.Coalescer[[]byte, outputCoalescerFinal]
	onDone     func()

	mu        sync.Mutex
	windowKey string // EmitTo target
	end       int64  // cumulative bytes emitted or handed over by adopt
	held      bool
	pending   string // window the hold ends in, set by Reown
	buf       [][]byte
	bufBytes  int
	total     int64 // bytes produced while held, dropped included
	truncated bool
	final     *outputCoalescerFinal
}

func newOutputCoalescer(emit appevent.Emitter, windowKey, terminalID string) *outputCoalescer {
	c := &outputCoalescer{emit: emit, windowKey: windowKey, terminalID: terminalID}
	c.gen = appevent.NewCoalescer(coalesceInterval, coalesceMaxBytes, func(b []byte) int { return len(b) }, c.flush)
	return c
}

// push is the session's reader goroutine calling in, one call at a time.
func (c *outputCoalescer) push(b []byte) { c.gen.Push(b) }

func (c *outputCoalescer) finish(exitCode int, errMsg string) {
	c.gen.Finish(outputCoalescerFinal{exitCode: exitCode, errMsg: errMsg})
}

func (c *outputCoalescer) flush(batch [][]byte, done bool, final outputCoalescerFinal) {
	n := 0
	for _, b := range batch {
		n += len(b)
	}
	raw := make([]byte, 0, n)
	for _, b := range batch {
		raw = append(raw, b...)
	}

	c.mu.Lock()
	if c.held {
		c.holdLocked(raw)
		if done {
			c.final = &final
		}
		c.mu.Unlock()
		return
	}
	c.emitLocked(raw, done, &final)
	c.mu.Unlock()
	if done && c.onDone != nil {
		c.onDone()
	}
}

// emitLocked sends raw (and the exit, when done) to windowKey and advances end; caller holds mu.
func (c *outputCoalescer) emitLocked(raw []byte, done bool, final *outputCoalescerFinal) {
	c.end += int64(len(raw))
	ev := Event{TerminalID: c.terminalID, End: c.end, Exited: done}
	if len(raw) > 0 {
		ev.Data = base64.StdEncoding.EncodeToString(raw)
	}
	if done && final != nil {
		ec := final.exitCode
		ev.ExitCode = &ec
		ev.Error = final.errMsg
	}
	c.emit.EmitTo(c.windowKey, appevent.ChannelTerminal, ev)
}

// holdLocked buffers raw, dropping oldest chunks past maxHeldBytes; caller holds mu.
func (c *outputCoalescer) holdLocked(raw []byte) {
	if len(raw) == 0 {
		return
	}
	c.total += int64(len(raw))
	c.buf = append(c.buf, raw)
	c.bufBytes += len(raw)
	for c.bufBytes > maxHeldBytes && len(c.buf) > 1 {
		c.bufBytes -= len(c.buf[0])
		c.buf[0] = nil
		c.buf = c.buf[1:]
		c.truncated = true
	}
	if c.bufBytes > maxHeldBytes {
		c.buf[0] = c.buf[0][c.bufBytes-maxHeldBytes:]
		c.bufBytes = maxHeldBytes
		c.truncated = true
	}
}

func (c *outputCoalescer) clearHoldLocked() {
	c.held, c.pending = false, ""
	c.buf, c.bufBytes, c.total, c.truncated, c.final = nil, 0, 0, false, nil
}

// hold stops emission; end is what the current owner already received.
func (c *outputCoalescer) hold() (end int64, err error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.held {
		return 0, ErrAlreadyMoving
	}
	c.held = true
	return c.end, nil
}

// heldOutput is a copy of the bytes buffered while held, so a flow test can wait for output to
// arrive in the hold instead of sleeping.
func (c *outputCoalescer) heldOutput() []byte {
	c.mu.Lock()
	defer c.mu.Unlock()
	var out []byte
	for _, b := range c.buf {
		out = append(out, b...)
	}
	return out
}

// reown retargets the coalescer at to: a hold ends there at adopt, otherwise events go there now.
func (c *outputCoalescer) reown(to string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.held {
		c.pending = to
		return
	}
	c.windowKey = to
}

// reownEnded retargets a held pump whose session ended and whose owner is from.
func (c *outputCoalescer) reownEnded(from, to string) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	owner := c.pending
	if owner == "" {
		owner = c.windowKey
	}
	if !c.held || c.final == nil || owner != from {
		return false
	}
	c.pending = to
	return true
}

// adopt ends the hold in window key, handing over the buffer and any recorded exit.
func (c *outputCoalescer) adopt(key string) (AdoptResult, error) {
	c.mu.Lock()
	if !c.held {
		c.mu.Unlock()
		return AdoptResult{}, ErrNotHeld
	}
	if c.pending != key {
		c.mu.Unlock()
		return AdoptResult{}, ErrNotOwner
	}
	data := joinChunks(c.buf, c.bufBytes)
	c.end += c.total
	res := AdoptResult{End: c.end, Truncated: c.truncated}
	if len(data) > 0 {
		res.Data = base64.StdEncoding.EncodeToString(data)
	}
	exited := c.final != nil
	if exited {
		res.Exited, res.ExitCode, res.Error = true, &c.final.exitCode, c.final.errMsg
	}
	c.windowKey = key
	c.clearHoldLocked()
	c.mu.Unlock()
	if exited && c.onDone != nil {
		c.onDone()
	}
	return res, nil
}

// release ends the hold in the current window: the buffer event, then the exit if any.
func (c *outputCoalescer) release() {
	c.mu.Lock()
	if !c.held {
		c.mu.Unlock()
		return
	}
	data := joinChunks(c.buf, c.bufBytes)
	c.end += c.total - int64(len(data))
	exited := c.final != nil
	var final *outputCoalescerFinal
	if exited {
		f := *c.final
		final = &f
	}
	c.clearHoldLocked()
	if len(data) > 0 || exited {
		c.emitLocked(data, exited, final)
	}
	c.mu.Unlock()
	if exited && c.onDone != nil {
		c.onDone()
	}
}

// forget drops a hold whose target window closed; reports whether an exit was recorded so the
// caller can untrack.
func (c *outputCoalescer) forget(key string) (dropped, exited bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.held {
		return false, false
	}
	target := c.pending
	if target == "" {
		target = c.windowKey
	}
	if target != key {
		return false, false
	}
	exited = c.final != nil
	c.clearHoldLocked()
	return true, exited
}

func joinChunks(chunks [][]byte, n int) []byte {
	out := make([]byte, 0, n)
	for _, b := range chunks {
		out = append(out, b...)
	}
	return out
}
