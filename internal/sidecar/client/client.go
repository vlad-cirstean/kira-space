// Package client is the shell's end of the sidecar protocol, for Go programs that drive a
// backend: hello both ways, calls, events, streams, host calls, window reports, OS events, quit.
package client

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
	"github.com/kirathecat/kira-studio/internal/lenframe"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// closeDrain bounds how long Close waits for queued frames to leave.
const closeDrain = 2 * time.Second

// ErrClosed is what a call, stream or report gets once the connection ended; Conn.Err tells why.
var ErrClosed = errors.New("sidecar client: connection closed")

// Dir is which way a tapped message went.
type Dir int

const (
	// Out is from this client to the backend, In from the backend.
	Out Dir = iota
	In
)

// Event is one push on the event lane.
type Event = sidecar.EventMessage

// Options configure Dial. Only Schema is required.
type Options struct {
	// Schema must equal the backend's wire schema.
	Schema string
	// Version is the app version in the hello; "" takes the backend's.
	Version string
	// Event takes pushes in order on the reading goroutine: an event sent before an answer is
	// handled before that Call returns. It must not block and must not call the connection's
	// Call or wait on an answer.
	Event func(Event)
	// Host answers the backend's host calls, each on its own goroutine; ctx ends when the backend
	// cancels, and what Host then returns is still sent. An *ipcerr.Error is sent as is. Nil
	// answers every call with an error.
	Host func(ctx context.Context, method string, args json.RawMessage) (any, error)
	// Tap sees every whole message of both directions, concurrently; nil: none. The message must
	// not be kept or changed.
	Tap func(dir Dir, lane sidecar.Lane, id uint64, message []byte)
}

// reply is an answer to a call or a closing window report.
type reply struct {
	value []byte
	err   error
}

// Conn is one connection to a backend. All methods are safe for concurrent use.
type Conn struct {
	opts    Options
	in      *bufio.Reader
	rawIn   io.Reader
	rawOut  io.WriteCloser
	out     *sidecar.Writer
	version string

	ids atomic.Uint64

	mu      sync.Mutex
	ended   bool
	calls   map[uint64]func(reply)
	streams map[uint64]*stream
	hosts   map[uint64]context.CancelFunc
	// large holds the result limit of calls that may pass the lane's; kept past a cancel, as the
	// result may still come.
	large map[uint64]int

	root   context.Context
	cancel context.CancelFunc

	done      chan struct{}
	err       error
	closeOnce sync.Once
}

// Dial reads the backend's hello, checks it and answers with this side's. It blocks until the
// backend speaks: bound it by closing in.
func Dial(in io.Reader, out io.WriteCloser, o Options) (*Conn, error) {
	c := &Conn{
		opts: o, in: bufio.NewReaderSize(in, sidecar.MaxChunk), rawIn: in, rawOut: out,
		calls: map[uint64]func(reply){}, streams: map[uint64]*stream{}, hosts: map[uint64]context.CancelFunc{},
		large: map[uint64]int{}, done: make(chan struct{}),
	}
	parts := sidecar.Reassembler{Limit: c.resultLimit}
	if err := c.greet(&parts); err != nil {
		return nil, err
	}
	c.root, c.cancel = context.WithCancel(context.Background())
	c.out = sidecar.NewWriter(out, c.end)
	if err := c.send(sidecar.LaneControl, 0, sidecar.HelloMessage{
		T: sidecar.TypeHello, Protocol: sidecar.Protocol, Schema: o.Schema, App: c.version,
	}); err != nil {
		c.Close()
		return nil, err
	}
	go c.read(&parts)
	return c, nil
}

func (c *Conn) greet(parts *sidecar.Reassembler) error {
	for {
		f, err := sidecar.ReadFrame(c.in)
		if err != nil {
			return fmt.Errorf("sidecar client: no hello from the backend: %w", err)
		}
		body, whole, err := parts.Add(f)
		if err != nil {
			return err
		}
		if !whole {
			continue
		}
		c.tap(In, f.Lane, f.ID, body)
		var m sidecar.Inbound
		if f.Lane != sidecar.LaneControl || jsonx.Strict(body, &m) != nil || m.T != sidecar.TypeHello {
			return errors.New("sidecar client: the backend did not say hello first")
		}
		if m.Protocol != sidecar.Protocol {
			return fmt.Errorf("sidecar client: protocol %d, the backend speaks %d", sidecar.Protocol, m.Protocol)
		}
		if m.Schema != c.opts.Schema {
			return fmt.Errorf("sidecar client: wire schema %s, the backend was built from %s", c.opts.Schema, m.Schema)
		}
		c.version = c.opts.Version
		if c.version == "" {
			c.version = m.App
		}
		return nil
	}
}

// Version is the app version this side said hello with.
func (c *Conn) Version() string { return c.version }

// Done is closed when the connection ended; Err then tells why.
func (c *Conn) Done() <-chan struct{} { return c.done }

// Err is nil while connected, after a clean end of input and after Close.
func (c *Conn) Err() error {
	select {
	case <-c.done:
		return c.err
	default:
		return nil
	}
}

// Close fails what is waiting, flushes queued frames and closes out, which the backend reads as
// the shell going away.
func (c *Conn) Close() error {
	c.end(nil)
	var err error
	c.closeOnce.Do(func() {
		c.out.Close()
		select {
		case <-c.out.Done():
		case <-time.After(closeDrain):
		}
		if err = c.rawOut.Close(); errors.Is(err, os.ErrClosed) {
			err = nil
		}
	})
	return err
}

// Call runs a bound method and decodes its result into result, which may be nil. A backend error
// is an *ipcerr.Error. Ending ctx asks the backend to cancel and still waits for the answer.
func (c *Conn) Call(ctx context.Context, method string, args []any, result any) error {
	if args == nil {
		args = []any{}
	}
	b, err := json.Marshal(sidecar.CallMessage{T: sidecar.TypeCall, Method: method, Args: args})
	if err != nil {
		return fmt.Errorf("sidecar client: encode %s: %w", method, err)
	}
	if len(b) > sidecar.LaneLimit(sidecar.LaneControl) {
		return fmt.Errorf("sidecar client: %s: %w", method, lenframe.ErrTooLarge)
	}
	id := c.ids.Add(1)
	answer := make(chan reply, 1)
	if !c.await(id, func(r reply) { answer <- r }) {
		return c.closedError(method)
	}
	if limit := sidecar.ResultLimit(method); limit > sidecar.LaneLimit(sidecar.LaneControl) {
		c.mu.Lock()
		c.large[id] = limit
		c.mu.Unlock()
	}
	// A cancel takes its call's queue, so it cannot overtake a call still being written in chunks.
	bulk := len(b) > sidecar.MaxChunk
	write := func(message []byte) error {
		c.tap(Out, sidecar.LaneControl, id, message)
		if bulk {
			return c.out.SendBulk(sidecar.LaneControl, sidecar.LaneControl, id, message, false, nil)
		}
		return c.out.Send(sidecar.LaneControl, id, message)
	}
	if err := write(b); err != nil {
		c.forget(id)
		return c.closedError(method)
	}
	cancelled := ctx.Done()
	for {
		select {
		case r := <-answer:
			return c.decode(method, r, result)
		case <-c.done:
			select {
			case r := <-answer:
				return c.decode(method, r, result)
			default:
				return c.closedError(method)
			}
		case <-cancelled:
			cancelled = nil
			if stop, err := json.Marshal(sidecar.BareMessage{T: sidecar.TypeCancel}); err == nil {
				_ = write(stop)
			}
		}
	}
}

func (c *Conn) decode(method string, r reply, result any) error {
	if errors.Is(r.err, ErrClosed) {
		return c.closedError(method)
	}
	if r.err != nil {
		return r.err
	}
	if result == nil {
		return nil
	}
	if err := jsonx.Strict(r.value, result); err != nil {
		return fmt.Errorf("sidecar client: %s: bad result: %w", method, err)
	}
	return nil
}

func (c *Conn) closedError(what string) error {
	if cause := c.Err(); cause != nil {
		return fmt.Errorf("sidecar client: %s: %w: %w", what, ErrClosed, cause)
	}
	return fmt.Errorf("sidecar client: %s: %w", what, ErrClosed)
}

// Window reports a window change. For a closing report it returns the channel that carries the
// backend's answer and closes; it closes without a value when the backend refuses the report or
// the connection ends. Other events get a nil channel.
func (c *Conn) Window(s hostcall.WindowState) (id uint64, answer <-chan json.RawMessage) {
	id = c.ids.Add(1)
	var ch chan json.RawMessage
	if s.Event == hostcall.WindowClosing {
		ch = make(chan json.RawMessage, 1)
		if !c.await(id, func(r reply) {
			if r.err == nil {
				ch <- r.value
			} else {
				slog.Debug("sidecar client: closing report refused", "scope", "sidecar", "key", s.Key, "err", r.err)
			}
			close(ch)
		}) {
			close(ch)
			return id, ch
		}
		answer = ch
	}
	if err := c.send(sidecar.LaneControl, id, sidecar.WindowMessage{T: sidecar.TypeWindow, WindowState: s}); err != nil && ch != nil {
		if settle := c.take(id); settle != nil {
			settle(reply{err: err})
		}
	}
	return id, answer
}

// Os reports an OS event.
func (c *Conn) Os(e hostcall.OsEvent) error {
	return c.send(sidecar.LaneControl, c.ids.Add(1), sidecar.OsMessage{T: sidecar.TypeOs, OsEvent: e})
}

// Quit asks the backend to quit.
func (c *Conn) Quit() error {
	return c.send(sidecar.LaneControl, c.ids.Add(1), sidecar.BareMessage{T: sidecar.TypeQuit})
}

// send queues a small message behind the others in the main queue.
func (c *Conn) send(lane sidecar.Lane, id uint64, message any) error {
	b, err := json.Marshal(message)
	if err != nil {
		return fmt.Errorf("sidecar client: encode: %w", err)
	}
	c.tap(Out, lane, id, b)
	select {
	case <-c.done:
		return c.closedError("send")
	default:
	}
	if err := c.out.Send(lane, id, b); err != nil {
		return c.closedError("send")
	}
	return nil
}

func (c *Conn) tap(dir Dir, lane sidecar.Lane, id uint64, message []byte) {
	if c.opts.Tap != nil {
		c.opts.Tap(dir, lane, id, message)
	}
}

// await registers what takes the answer for id; false once ended.
func (c *Conn) await(id uint64, settle func(reply)) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.ended {
		return false
	}
	c.calls[id] = settle
	return true
}

func (c *Conn) take(id uint64) func(reply) {
	c.mu.Lock()
	defer c.mu.Unlock()
	settle := c.calls[id]
	delete(c.calls, id)
	return settle
}

func (c *Conn) forget(id uint64) { c.take(id) }

// resultLimit is what the message (lane, id) may hold beyond its lane's limit.
func (c *Conn) resultLimit(lane sidecar.Lane, id uint64) int {
	if lane != sidecar.LaneControl {
		return 0
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.large[id]
}

// end fails what waits on the backend; the first cause wins.
func (c *Conn) end(cause error) {
	c.mu.Lock()
	if c.ended {
		c.mu.Unlock()
		return
	}
	c.ended = true
	if errors.Is(cause, io.EOF) {
		cause = nil
	}
	c.err = cause
	calls, streams := c.calls, c.streams
	c.calls, c.streams = map[uint64]func(reply){}, map[uint64]*stream{}
	close(c.done)
	c.mu.Unlock()
	c.cancel()
	for _, settle := range calls {
		settle(reply{err: ErrClosed})
	}
	for _, st := range streams {
		st.shut()
	}
}

// read routes each whole message until the input ends; a protocol break ends the connection and
// closes both pipes, so the backend cannot stay blocked writing.
func (c *Conn) read(parts *sidecar.Reassembler) {
	for {
		f, err := sidecar.ReadFrame(c.in)
		if err != nil {
			c.end(err)
			return
		}
		body, whole, err := parts.Add(f)
		if err == nil && whole {
			c.tap(In, f.Lane, f.ID, body)
			if f.Lane == sidecar.LaneControl {
				c.mu.Lock()
				delete(c.large, f.ID)
				c.mu.Unlock()
			}
			select {
			case <-c.done:
				continue // closed here: drain, so the backend can finish writing
			default:
			}
			err = c.route(f.Lane, f.ID, body)
		}
		if err != nil {
			slog.Error("sidecar client: protocol broken", "scope", "sidecar", "err", err)
			c.end(err)
			if closer, ok := c.rawIn.(io.Closer); ok {
				_ = closer.Close()
			}
			_ = c.rawOut.Close()
			return
		}
	}
}

func (c *Conn) route(lane sidecar.Lane, id uint64, body []byte) error {
	switch lane {
	case sidecar.LaneControl:
		return c.control(id, body)
	case sidecar.LaneEvent:
		var m sidecar.EventMessage
		if err := jsonx.Strict(body, &m); err != nil {
			return fmt.Errorf("%w: event %d: %w", lenframe.ErrMalformed, id, err)
		}
		if c.opts.Event != nil {
			c.opts.Event(m)
		}
		return nil
	case sidecar.LaneHost:
		return c.host(id, body)
	case sidecar.LaneEngine, sidecar.LaneGitGraph:
		c.mu.Lock()
		st := c.streams[id]
		c.mu.Unlock()
		if st == nil {
			return nil // closed here while the data was on the way
		}
		if st.lane != lane {
			return fmt.Errorf("%w: stream %d data on lane %d", lenframe.ErrMalformed, id, lane)
		}
		st.deliver(body)
		return nil
	}
	return fmt.Errorf("%w: message on lane %d", lenframe.ErrMalformed, lane)
}

func (c *Conn) control(id uint64, body []byte) error {
	// A result's value is cut out of the envelope, not parsed twice.
	if value, ok := bytes.CutPrefix(body, []byte(sidecar.ResultPrefix)); ok {
		value, ok = bytes.CutSuffix(value, []byte("}"))
		if !ok || !json.Valid(value) {
			return fmt.Errorf("%w: result %d", lenframe.ErrMalformed, id)
		}
		settle := c.take(id)
		if settle == nil {
			return fmt.Errorf("%w: result for unknown id %d", lenframe.ErrMalformed, id)
		}
		settle(reply{value: value})
		return nil
	}
	var m sidecar.Inbound
	if err := jsonx.Strict(body, &m); err != nil {
		return fmt.Errorf("%w: control message %d: %w", lenframe.ErrMalformed, id, err)
	}
	switch m.T {
	case sidecar.TypeError:
		var ie ipcerr.Error
		if err := jsonx.Strict(m.Error, &ie); err != nil || ie.Code == "" {
			return fmt.Errorf("%w: error %d", lenframe.ErrMalformed, id)
		}
		settle := c.take(id)
		if settle == nil {
			return fmt.Errorf("%w: error for unknown id %d", lenframe.ErrMalformed, id)
		}
		settle(reply{err: &ie})
		return nil
	case sidecar.TypeClose:
		c.mu.Lock()
		st := c.streams[id]
		delete(c.streams, id)
		c.mu.Unlock()
		if st != nil {
			st.shut()
		}
		return nil
	}
	return fmt.Errorf("%w: control message %q from the backend", lenframe.ErrMalformed, m.T)
}

func (c *Conn) host(id uint64, body []byte) error {
	var m sidecar.Inbound
	if err := jsonx.Strict(body, &m); err != nil {
		return fmt.Errorf("%w: host message %d: %w", lenframe.ErrMalformed, id, err)
	}
	switch m.T {
	case sidecar.TypeCall:
		ctx, cancel := context.WithCancel(c.root)
		c.mu.Lock()
		c.hosts[id] = cancel
		c.mu.Unlock()
		go c.answerHost(ctx, id, m.Method, m.Args)
		return nil
	case sidecar.TypeCancel:
		c.mu.Lock()
		cancel := c.hosts[id]
		c.mu.Unlock()
		if cancel != nil {
			cancel()
		}
		return nil
	}
	return fmt.Errorf("%w: host message %q from the backend", lenframe.ErrMalformed, m.T)
}

func (c *Conn) answerHost(ctx context.Context, id uint64, method string, args json.RawMessage) {
	var value any
	var err error
	if c.opts.Host == nil {
		err = ipcerr.Internal(method + ": no host handler")
	} else {
		value, err = c.opts.Host(ctx, method, args)
	}
	// A cancelled call is answered too: the backend drops what it no longer waits for.
	c.mu.Lock()
	cancel := c.hosts[id]
	delete(c.hosts, id)
	c.mu.Unlock()
	defer cancel()
	b, merr := hostAnswer(value, err)
	if merr != nil {
		b, merr = hostAnswer(nil, ipcerr.Internal(method+": encode answer: "+merr.Error()))
	}
	if merr != nil {
		slog.Error("sidecar client: encode host answer", "scope", "sidecar", "method", method, "err", merr)
		return
	}
	c.tap(Out, sidecar.LaneHost, id, b)
	if len(b) > sidecar.MaxChunk {
		err = c.out.SendBulk(sidecar.LaneHost, sidecar.LaneHost, id, b, false, nil)
	} else {
		err = c.out.Send(sidecar.LaneHost, id, b)
	}
	if err != nil {
		slog.Debug("sidecar client: host answer not sent", "scope", "sidecar", "method", method, "err", err)
	}
}

func hostAnswer(value any, cause error) ([]byte, error) {
	if cause == nil {
		encoded, err := json.Marshal(value)
		if err != nil {
			return nil, err
		}
		return append(append([]byte(sidecar.ResultPrefix), encoded...), '}'), nil
	}
	var ie *ipcerr.Error
	if !errors.As(cause, &ie) {
		ie = ipcerr.Internal(cause.Error())
	}
	body, err := json.Marshal(ie)
	if err != nil {
		return nil, err
	}
	return json.Marshal(sidecar.ErrorMessage{T: sidecar.TypeError, Error: body})
}
