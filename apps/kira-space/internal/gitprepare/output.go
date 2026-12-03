package gitprepare

import (
	"bytes"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/termtext"
)

// maxRetainedOutput/maxRetainedLines are the caps on the FINAL result's own retained transcript
// (Result.Output) — independent of the streaming batch caps below, enforced by total bytes AND
// total line count, whichever is hit first.
const (
	maxRetainedOutput = 256 << 10
	maxRetainedLines  = 500
)

// maxBatchBytes/maxBatchLines/batchInterval set the streaming cadence: a batch is delivered when either cap
// is hit or batchInterval elapses since the last delivery (the shape of gitops.Throttle, stdlib only).
const (
	maxBatchBytes = 8 << 10
	maxBatchLines = 64
	batchInterval = 100 * time.Millisecond
)

// maxUnterminatedBuf bounds a stream's unterminated tail: past it the tail flushes as its own line. The
// other caps bound only already-split lines, so a process never emitting '\n' (a runaway loop, a binary
// blob) would grow the buffer for the whole 15-minute timeout.
const maxUnterminatedBuf = 1 << 20

// Line is one sanitized, already-newline-split output line, tagged by which stream it came from.
type Line struct {
	Stream string // "stdout" | "stderr"
	Text   string
}

// outputCollector accumulates stdout/stderr into a bounded, sanitized transcript and delivers throttled,
// capped batches to onBatch, sanitizing each line once. Write is safe from the two pipe goroutines. onBatch
// (gitsession's conn.Emit) can be slow, so it never runs under mu. Ordering uses a ticket: reserveDelivery
// takes the next sequence number while mu is held (O(1), no I/O); finishDelivery, after mu is released,
// waits on deliverCond for its turn, calls onBatch and wakes the next. A delivery-order mutex held across
// onBatch would let a later reserveDelivery block while holding mu.
type outputCollector struct {
	onBatch func([]Line)
	now     func() time.Time

	mu           sync.Mutex
	streamBuf    map[string][]byte
	final        []Line
	finalBytes   int
	truncated    bool
	closed       bool
	pending      []Line
	pendingBytes int
	lastFlush    time.Time

	deliverMu    sync.Mutex
	deliverCond  *sync.Cond
	nextTicket   uint64
	deliveredSeq uint64
}

func newOutputCollector(onBatch func([]Line)) *outputCollector {
	c := &outputCollector{
		onBatch:   onBatch,
		now:       time.Now,
		streamBuf: map[string][]byte{"stdout": nil, "stderr": nil},
	}
	c.deliverCond = sync.NewCond(&c.deliverMu)
	return c
}

// streamWriter adapts one named stream onto io.Writer for cmd.Stdout/cmd.Stderr.
type streamWriter struct {
	c      *outputCollector
	stream string
}

func (w *streamWriter) Write(p []byte) (int, error) {
	w.c.write(w.stream, p)
	return len(p), nil
}

func (c *outputCollector) stdoutWriter() *streamWriter { return &streamWriter{c: c, stream: "stdout"} }
func (c *outputCollector) stderrWriter() *streamWriter { return &streamWriter{c: c, stream: "stderr"} }

func (c *outputCollector) write(stream string, chunk []byte) {
	c.mu.Lock()
	if c.closed {
		c.mu.Unlock()
		return
	}
	c.streamBuf[stream] = append(c.streamBuf[stream], chunk...)
	buf := c.streamBuf[stream]
	for {
		idx := bytes.IndexByte(buf, '\n')
		if idx < 0 {
			break
		}
		c.addLineLocked(stream, termtext.SanitizeLine(string(buf[:idx])))
		buf = buf[idx+1:]
	}
	for len(buf) > maxUnterminatedBuf {
		c.addLineLocked(stream, termtext.SanitizeLine(string(buf[:maxUnterminatedBuf])))
		buf = buf[maxUnterminatedBuf:]
	}
	c.streamBuf[stream] = buf
	batch := c.takeBatchIfDueLocked(false)
	ticket, reserved := c.reserveDelivery(batch)
	c.mu.Unlock()
	c.finishDelivery(batch, ticket, reserved)
}

// flush is called exactly once, after the process has exited: any unterminated trailing bytes on
// either stream (a script whose very last line has no trailing newline) are still emitted as a
// final line, and any batch still pending is delivered unconditionally.
func (c *outputCollector) flush() {
	c.mu.Lock()
	c.closed = true
	for _, stream := range []string{"stdout", "stderr"} {
		if rest := c.streamBuf[stream]; len(rest) > 0 {
			c.addLineLocked(stream, termtext.SanitizeLine(string(rest)))
			c.streamBuf[stream] = nil
		}
	}
	batch := c.takeBatchIfDueLocked(true)
	ticket, reserved := c.reserveDelivery(batch)
	c.mu.Unlock()
	c.finishDelivery(batch, ticket, reserved)
	c.awaitDrained()
}

// awaitDrained blocks until every reserved ticket has delivered, so a tick that claimed lines
// before closed was set finishes its onBatch before flush returns.
func (c *outputCollector) awaitDrained() {
	c.deliverMu.Lock()
	for c.deliveredSeq != c.nextTicket {
		c.deliverCond.Wait()
	}
	c.deliverMu.Unlock()
}

// tick is the idle-flush path: called periodically while the process runs so a small pending batch
// that never hits either cap is still delivered within roughly batchInterval, even during a lull
// with no new output at all (own 100ms cadence, not merely "100ms minimum spacing").
func (c *outputCollector) tick() {
	c.mu.Lock()
	batch := c.takeBatchIfDueLocked(false)
	ticket, reserved := c.reserveDelivery(batch)
	c.mu.Unlock()
	c.finishDelivery(batch, ticket, reserved)
}

// reserveDelivery runs under mu just before release: for a non-empty batch it takes the next ticket (a
// counter increment under deliverMu, no I/O), fixing delivery order at formation order.
func (c *outputCollector) reserveDelivery(batch []Line) (ticket uint64, reserved bool) {
	if len(batch) == 0 {
		return 0, false
	}
	c.deliverMu.Lock()
	ticket = c.nextTicket
	c.nextTicket++
	c.deliverMu.Unlock()
	return ticket, true
}

// finishDelivery runs after mu is released with reserveDelivery's ticket: it waits for earlier tickets,
// calls onBatch, then passes the turn on, never holding mu while onBatch runs.
func (c *outputCollector) finishDelivery(batch []Line, ticket uint64, reserved bool) {
	if !reserved {
		return
	}
	c.deliverMu.Lock()
	for c.deliveredSeq != ticket {
		c.deliverCond.Wait()
	}
	c.deliverMu.Unlock()

	if c.onBatch != nil {
		c.onBatch(batch)
	}

	c.deliverMu.Lock()
	c.deliveredSeq++
	c.deliverCond.Broadcast()
	c.deliverMu.Unlock()
}

func (c *outputCollector) addLineLocked(stream, text string) {
	if !c.truncated && len(c.final) < maxRetainedLines && c.finalBytes+len(text) <= maxRetainedOutput {
		c.final = append(c.final, Line{Stream: stream, Text: text})
		c.finalBytes += len(text)
	} else {
		c.truncated = true
	}
	c.pending = append(c.pending, Line{Stream: stream, Text: text})
	c.pendingBytes += len(text)
}

func (c *outputCollector) takeBatchIfDueLocked(force bool) []Line {
	if len(c.pending) == 0 {
		return nil
	}
	due := force || len(c.pending) >= maxBatchLines || c.pendingBytes >= maxBatchBytes ||
		c.lastFlush.IsZero() || c.now().Sub(c.lastFlush) >= batchInterval
	if !due {
		return nil
	}
	batch := c.pending
	c.pending = nil
	c.pendingBytes = 0
	c.lastFlush = c.now()
	return batch
}

func (c *outputCollector) finalLines() []Line {
	c.mu.Lock()
	defer c.mu.Unlock()
	out := make([]Line, len(c.final))
	copy(out, c.final)
	return out
}

func (c *outputCollector) isTruncated() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.truncated
}
