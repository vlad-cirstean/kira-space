package sidecar

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
	"github.com/kirathecat/kira-studio/internal/lenframe"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// closeDrain bounds how long Close waits for queued frames to leave.
const closeDrain = 2 * time.Second

// Options are the pipe ends and the hello this side sends.
type Options struct {
	In      io.Reader
	Out     io.Writer
	Schema  string
	Version string
}

// Handlers answer what the shell sends. Calls, streams, window reports and OS events wait for
// Serve.
type Handlers struct {
	Bindings *Bindings
	// Streams serves one open stream per call; returning closes it.
	Streams map[string]func(Stream)
	// Window takes window reports in order. answer is only for a closing report.
	Window func(state hostcall.WindowState, answer func(value any))
	// Os takes OS events, in order with the window reports.
	Os func(event hostcall.OsEvent)
	// Quit is the shell's quit request.
	Quit func()
}

// windowReport is a window report, or an OS event when os is set.
type windowReport struct {
	id    uint64
	state hostcall.WindowState
	os    *hostcall.OsEvent
}

type hostReply struct {
	value json.RawMessage
	err   error
}

// waiting is what waits on the peer or on a handler, by id. Server.mu guards it.
type waiting struct {
	calls   map[uint64]context.CancelFunc
	streams map[uint64]*stream
	pending map[uint64]chan hostReply
}

func newWaiting() waiting {
	return waiting{
		calls: map[uint64]context.CancelFunc{}, streams: map[uint64]*stream{}, pending: map[uint64]chan hostReply{},
	}
}

// Server is one connection to the desktop shell.
type Server struct {
	opts Options
	out  *writer

	ready    chan struct{}
	handlers Handlers
	// quitAsked closes on the first quit request, served or not.
	quitAsked chan struct{}
	quitOnce  sync.Once

	root       context.Context
	cancelRoot context.CancelFunc

	mu sync.Mutex
	waiting
	reports []windowReport
	wake    chan struct{}

	eventMu  sync.Mutex
	eventSeq uint64
	hostID   atomic.Uint64

	done     chan struct{}
	doneOnce sync.Once
	err      error
}

// NewServer queues this side's hello; Start reads the peer.
func NewServer(o Options) *Server {
	root, cancel := context.WithCancel(context.Background())
	s := &Server{
		opts:  o,
		ready: make(chan struct{}), quitAsked: make(chan struct{}), root: root, cancelRoot: cancel,
		waiting: newWaiting(), wake: make(chan struct{}, 1), done: make(chan struct{}),
	}
	s.out = newWriter(o.Out, s.end)
	s.sendMain(LaneControl, 0, helloMessage{T: tHello, Protocol: Protocol, Schema: o.Schema, App: o.Version})
	return s
}

// Start reads until the input ends or breaks the protocol; host calls work from here on.
func (s *Server) Start() {
	go s.read()
	go s.reportLoop()
}

// Serve releases the calls, streams and window reports held since Start.
func (s *Server) Serve(h Handlers) {
	s.handlers = h
	close(s.ready)
}

// Done is closed when the connection ended; Err then tells why.
func (s *Server) Done() <-chan struct{} { return s.done }

// Err is nil for a clean end of input.
func (s *Server) Err() error {
	select {
	case <-s.done:
		return s.err
	default:
		return nil
	}
}

// Context ends when the calls are cancelled.
func (s *Server) Context() context.Context { return s.root }

// CancelCalls cancels every running call's context and refuses new ones.
func (s *Server) CancelCalls() { s.cancelRoot() }

// Close cancels calls, closes streams, fails waiting host calls and flushes the queued frames.
func (s *Server) Close() {
	s.end(nil)
	s.cancelRoot()
	s.out.close()
	select {
	case <-s.out.done:
	case <-time.After(closeDrain):
		slog.Warn("sidecar: output not drained", "scope", "sidecar")
	}
}

// end fails what waits on the peer; the first cause wins.
func (s *Server) end(cause error) {
	s.doneOnce.Do(func() {
		if errors.Is(cause, io.EOF) {
			cause = nil
		}
		s.err = cause
		close(s.done)
		s.mu.Lock()
		streams := make([]*stream, 0, len(s.streams))
		for _, st := range s.streams {
			streams = append(streams, st)
		}
		s.streams = map[uint64]*stream{}
		s.mu.Unlock()
		for _, st := range streams {
			st.shut()
		}
	})
}

func (s *Server) read() {
	s.end(s.readAll())
}

// readAll reassembles chunked messages and routes each; it never blocks on a consumer.
func (s *Server) readAll() error {
	in := bufio.NewReaderSize(s.opts.In, MaxChunk)
	partial := map[bulkKey]*bytes.Buffer{}
	greeted := false
	for {
		f, err := ReadFrame(in)
		if err != nil {
			return err
		}
		if f.Lane == LaneEvent {
			return fmt.Errorf("%w: event from the shell", lenframe.ErrMalformed)
		}
		key := bulkKey{f.Lane, f.ID}
		limit := laneLimit(f.Lane)
		body := f.Payload
		buf := partial[key]
		if buf != nil || f.More {
			if buf == nil {
				buf = &bytes.Buffer{}
				partial[key] = buf
			}
			if buf.Len()+len(body) > limit {
				return fmt.Errorf("%w: message over %d bytes", lenframe.ErrTooLarge, limit)
			}
			buf.Write(body)
			if f.More {
				continue
			}
			body = buf.Bytes()
			delete(partial, key)
		}
		if !greeted {
			if err := s.greet(f.Lane, body); err != nil {
				return err
			}
			greeted = true
			continue
		}
		if err := s.route(f.Lane, f.ID, body); err != nil {
			return err
		}
	}
}

func (s *Server) greet(lane Lane, body []byte) error {
	var m inbound
	if lane != LaneControl || jsonx.Strict(body, &m) != nil || m.T != tHello {
		return errors.New("sidecar: the shell did not say hello first")
	}
	if m.Protocol != Protocol {
		return fmt.Errorf("sidecar: protocol %d, shell speaks %d", Protocol, m.Protocol)
	}
	if m.Schema != s.opts.Schema {
		return fmt.Errorf("sidecar: wire schema %s, shell was built from %s", s.opts.Schema, m.Schema)
	}
	return nil
}

func (s *Server) route(lane Lane, id uint64, body []byte) error {
	switch lane {
	case LaneEngine, LaneGitGraph:
		s.mu.Lock()
		st := s.streams[id]
		s.mu.Unlock()
		if st != nil && st.lane == lane {
			st.deliver(body)
		}
		return nil
	}
	// One parse for a good message: the loose one only finds what a refused one was.
	var m inbound
	cause := jsonx.Strict(body, &m)
	if cause != nil {
		m = inbound{}
		if err := json.Unmarshal(body, &m); err != nil {
			return fmt.Errorf("%w: lane %d message %d", lenframe.ErrMalformed, lane, id)
		}
	}
	if lane == LaneHost {
		s.hostAnswer(id, m, cause)
		return nil
	}
	var report windowMessage
	var event osMessage
	switch m.T {
	case tWindow:
		cause = jsonx.Strict(body, &report)
	case tOs:
		cause = jsonx.Strict(body, &event)
		if cause == nil && !event.Event.Valid() {
			cause = fmt.Errorf("unknown OS event %q", event.Event)
		}
	}
	if cause != nil {
		s.refuse(id, m, body, cause)
		return nil
	}
	switch m.T {
	case tCall:
		s.startCall(id, m)
	case tCancel:
		s.mu.Lock()
		cancel := s.calls[id]
		s.mu.Unlock()
		if cancel != nil {
			cancel()
		}
	case tOpen:
		s.openStream(id, m.Stream)
	case tClose:
		s.mu.Lock()
		st := s.streams[id]
		delete(s.streams, id)
		s.mu.Unlock()
		if st != nil {
			st.shut()
		}
	case tWindow:
		s.queueReport(windowReport{id: id, state: report.WindowState})
	case tOs:
		s.queueReport(windowReport{id: id, os: &event.OsEvent})
	case tQuit:
		s.quitOnce.Do(func() { close(s.quitAsked) })
		go func() {
			if s.awaitReady() && s.handlers.Quit != nil {
				s.handlers.Quit()
			}
		}()
	default:
		slog.Error("sidecar: unknown control message", "scope", "sidecar", "t", m.T)
	}
	return nil
}

func (s *Server) queueReport(r windowReport) {
	s.mu.Lock()
	s.reports = append(s.reports, r)
	s.mu.Unlock()
	select {
	case s.wake <- struct{}{}:
	default:
	}
}

// refuse drops a control message Go cannot read in full, and answers one the shell waits on.
func (s *Server) refuse(id uint64, m inbound, body []byte, cause error) {
	reason := jsonx.Reason(cause)
	slog.Error("sidecar: bad control message", "scope", "sidecar", "t", m.T, "method", m.Method, "reason", reason)
	answer := devError(ipcerr.CodeBadRequest, "bad %s message: %s", m.T, reason)
	switch m.T {
	case tCall:
		s.sendError(id, answer)
	case tOpen:
		s.sendMain(LaneControl, id, streamMessage{T: tClose, Stream: m.Stream})
	case tWindow:
		var head struct {
			Event hostcall.WindowEvent `json:"event"`
		}
		if json.Unmarshal(body, &head) == nil && head.Event == hostcall.WindowClosing {
			s.sendError(id, answer)
		}
	}
}

// awaitReady blocks until Serve; false when the connection ended first.
func (s *Server) awaitReady() bool {
	select {
	case <-s.ready:
		return true
	case <-s.done:
		return false
	}
}

func (s *Server) startCall(id uint64, m inbound) {
	ctx, cancel := context.WithCancel(s.root)
	s.mu.Lock()
	s.calls[id] = cancel
	s.mu.Unlock()
	go func() {
		defer func() {
			s.mu.Lock()
			delete(s.calls, id)
			s.mu.Unlock()
			cancel()
		}()
		if !s.awaitReady() {
			return
		}
		if s.root.Err() != nil {
			s.sendError(id, devError(ipcerr.CodeCancelled, "%s: the backend is shutting down", m.Method))
			return
		}
		var args []json.RawMessage
		if len(m.Args) > 0 {
			if err := json.Unmarshal(m.Args, &args); err != nil {
				s.sendError(id, ipcerr.BadRequest(m.Method+": args is not an array"))
				return
			}
		}
		result, err := s.handlers.Bindings.Call(ctx, m.Method, args)
		if err != nil {
			s.sendError(id, err)
			return
		}
		s.sendResult(id, result)
	}()
}

func (s *Server) openStream(id uint64, name string) {
	var lane Lane
	switch name {
	case "engine":
		lane = LaneEngine
	case "gitgraph":
		lane = LaneGitGraph
	default:
		slog.Error("sidecar: unknown stream", "scope", "sidecar", "stream", name)
		s.sendMain(LaneControl, id, streamMessage{T: tClose, Stream: name})
		return
	}
	st := newStream(s, name, id, lane)
	s.mu.Lock()
	old := s.streams[id]
	s.streams[id] = st
	s.mu.Unlock()
	if old != nil {
		old.shut()
	}
	go func() {
		if !s.awaitReady() {
			return
		}
		defer func() { _ = st.Close() }()
		if serve := s.handlers.Streams[name]; serve != nil {
			serve(st)
		}
	}()
}

func (s *Server) forgetStream(st *stream) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.streams[st.id] == st {
		delete(s.streams, st.id)
	}
}

func (s *Server) sendStreamClose(st *stream) error {
	b, err := json.Marshal(streamMessage{T: tClose, Stream: st.name})
	if err != nil {
		return err
	}
	return s.out.sendBulk(bulkKey{st.lane, st.id}, LaneControl, st.id, b, false, nil)
}

// reportLoop hands window reports and OS events to their handlers one at a time, in arrival order.
func (s *Server) reportLoop() {
	if !s.awaitReady() {
		return
	}
	for {
		s.mu.Lock()
		batch := s.reports
		s.reports = nil
		s.mu.Unlock()
		for _, r := range batch {
			if r.os != nil {
				if s.handlers.Os != nil {
					s.handlers.Os(*r.os)
				}
				continue
			}
			if s.handlers.Window != nil {
				s.handlers.Window(r.state, func(value any) { s.sendResult(r.id, value) })
			}
		}
		select {
		case <-s.wake:
		case <-s.done:
			return
		}
	}
}

func (s *Server) sendResult(id uint64, value any) {
	// The envelope goes around the one encoding: marshalling the value inside a struct would read
	// all of it again.
	buf := bytes.NewBufferString(resultPrefix)
	if err := json.NewEncoder(buf).Encode(value); err != nil {
		s.sendError(id, ipcerr.Internal("encode result: "+err.Error()))
		return
	}
	b := buf.Bytes()
	b[len(b)-1] = '}' // over the encoder's newline
	if len(b) > maxJSONMessage {
		s.sendError(id, devError(ipcerr.CodeInternal, "result of %d bytes is over the %d limit", len(b), maxJSONMessage))
		return
	}
	s.sendControl(id, b)
}

func (s *Server) sendError(id uint64, cause error) {
	var ie *ipcerr.Error
	if !errors.As(cause, &ie) {
		ie = ipcerr.Internal(cause.Error())
	}
	body, err := json.Marshal(ie)
	if err != nil {
		body, err = json.Marshal(ipcerr.New(ie.Code, ie.Message))
	}
	if err != nil {
		slog.Error("sidecar: encode error", "scope", "sidecar", "err", err)
		return
	}
	b, err := json.Marshal(errorMessage{T: tError, Error: body})
	if err != nil {
		slog.Error("sidecar: encode error", "scope", "sidecar", "err", err)
		return
	}
	s.sendControl(id, b)
}

// sendControl queues a call's answer; a big one goes behind the small frames, in chunks.
func (s *Server) sendControl(id uint64, b []byte) {
	var err error
	if len(b) > MaxChunk {
		err = s.out.sendBulk(bulkKey{LaneControl, id}, LaneControl, id, b, false, nil)
	} else {
		err = s.out.send(LaneControl, id, b)
	}
	if err != nil {
		slog.Debug("sidecar: answer not sent", "scope", "sidecar", "err", err)
	}
}

func (s *Server) sendMain(lane Lane, id uint64, v any) {
	b, err := json.Marshal(v)
	if err == nil {
		err = s.out.send(lane, id, b)
	}
	if err != nil {
		slog.Debug("sidecar: frame not sent", "scope", "sidecar", "err", err)
	}
}
