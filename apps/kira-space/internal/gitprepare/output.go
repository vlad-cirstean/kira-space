package gitprepare

import (
	"bytes"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/termtext"
)

// maxRetainedOutput and maxRetainedLines cap the Result.Output transcript by bytes and lines,
// whichever hits first.
const (
	maxRetainedOutput = 256 << 10
	maxRetainedLines  = 500
)

// maxBatchBytes, maxBatchLines and batchInterval set the streaming cadence: a batch ships on either
// cap or the interval.
const (
	maxBatchBytes = 8 << 10
	maxBatchLines = 64
	batchInterval = 100 * time.Millisecond
)

// maxUnterminatedBuf bounds a stream's unterminated tail, which flushes as its own line: a process
// never emitting '\n' would grow it.
const maxUnterminatedBuf = 1 << 20

type Line struct {
	Stream string // "stdout" | "stderr"
	Text   string
}

// outputCollector accumulates a bounded, sanitized transcript and delivers throttled batches to
// onBatch, never under mu; tickets keep delivery order.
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

// flush runs once after the process exits: unterminated trailing bytes become a final line and any
// pending batch is delivered.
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

// awaitDrained blocks until every reserved ticket has delivered, so a tick claimed before closed
// finishes before flush returns.
func (c *outputCollector) awaitDrained() {
	c.deliverMu.Lock()
	for c.deliveredSeq != c.nextTicket {
		c.deliverCond.Wait()
	}
	c.deliverMu.Unlock()
}

// tick is the idle-flush path: a small pending batch is delivered within about batchInterval even
// in a lull.
func (c *outputCollector) tick() {
	c.mu.Lock()
	batch := c.takeBatchIfDueLocked(false)
	ticket, reserved := c.reserveDelivery(batch)
	c.mu.Unlock()
	c.finishDelivery(batch, ticket, reserved)
}

// reserveDelivery runs under mu: a non-empty batch takes the next ticket, fixing delivery order at
// formation order.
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

// finishDelivery runs after mu is released: it waits for earlier tickets, calls onBatch, passes the
// turn on.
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
