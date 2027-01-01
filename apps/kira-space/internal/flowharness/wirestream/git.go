// Package wirestream has the clients of the git graph and engine data streams, over any
// sidecar.Stream and in the wire types' test copy.
package wirestream

import (
	"context"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"reflect"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	wireipc "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/ipcerr"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// GitCalls answers the git protocol's requests that are bound calls.
type GitCalls interface {
	Has(method string) bool
	Call(ctx context.Context, window, method string, params json.RawMessage) (any, error)
}

// GitDeps is what a git stream needs beside its connection.
type GitDeps struct {
	Window string
	Events *flowtest.Events
	Calls  GitCalls
	// Dial opens the graph stream when there is none: at first use, and after ClosePlane.
	Dial func() (sidecar.Stream, error)
	// Closed runs once the stream has closed its repos and its connection.
	Closed func()
}

// BoundCalls answers over the wire: `repo.open` is `GitService.RepoOpen` with the window's key
// beside its params, and `gitHost.providers` is `GitHostService.Providers`.
func BoundCalls(c api.Caller) GitCalls { return boundCalls{c} }

type boundCalls struct{ c api.Caller }

const providersRequest = "gitHost.providers"

// BoundName is the GitService method of a git protocol request.
func BoundName(method string) string {
	var b strings.Builder
	for part := range strings.SplitSeq(method, ".") {
		if part != "" {
			b.WriteString(strings.ToUpper(part[:1]) + part[1:])
		}
	}
	return b.String()
}

func (boundCalls) Has(method string) bool {
	_, ok := reflect.TypeFor[*api.GitService]().MethodByName(BoundName(method))
	return ok || method == providersRequest
}

func (b boundCalls) Call(ctx context.Context, window, method string, params json.RawMessage) (any, error) {
	name, args := "GitHostService.Providers", []any(nil)
	if method != providersRequest {
		arg := map[string]any{"windowKey": window}
		// app.init takes the window alone, and the backend refuses a field it does not know.
		if method != "app.init" {
			arg["params"] = params
		}
		name, args = "GitService."+BoundName(method), []any{arg}
	}
	var out json.RawMessage
	err := b.c.Call(ctx, name, args, &out)
	return out, err
}

// closeStream ends a stream from this side, when it can.
func closeStream(s sidecar.Stream) {
	if c, ok := s.(io.Closer); ok {
		_ = c.Close()
	}
}

type WireError struct{ Code, Message string }

func (e *WireError) Error() string { return e.Code + ": " + e.Message }

type planeFrame struct {
	T         string          `json:"t"`
	ID        int             `json:"id,omitempty"`
	WindowKey string          `json:"windowKey,omitempty"`
	Params    json.RawMessage `json:"params,omitempty"`
	Credit    int             `json:"credit,omitempty"`
	N         int             `json:"n,omitempty"`
	Chunk     json.RawMessage `json:"chunk,omitempty"`
	Error     *WireError      `json:"error,omitempty"`
}

type frameIn struct {
	planeFrame
	blob []byte
	raw  []byte
}

// GitStream is a client of one window's git connection: bound GitService plus an in-memory graph
// plane.
type GitStream struct {
	t    testing.TB
	deps GitDeps
	key  string
	mark int

	closed sync.Once
	wg     sync.WaitGroup

	mu      sync.Mutex
	plane   sidecar.Stream
	nextID  int
	waiters map[int]*gitWaiter
	// lost is why each ended plane ended.
	lost map[sidecar.Stream]error
	held []string
}

// gitWaiter is one stream's inbox and the plane it was opened on.
type gitWaiter struct {
	ch    chan frameIn
	plane sidecar.Stream
}

// OpenGit is a client of one window's git connection over conn, the graph stream; nil dials it on
// first use.
func OpenGit(t testing.TB, conn sidecar.Stream, d GitDeps) *GitStream {
	t.Helper()
	s := &GitStream{t: t, deps: d, key: d.Window, mark: d.Events.Mark(), nextID: 1, waiters: map[int]*gitWaiter{}, lost: map[sidecar.Stream]error{}}
	if conn != nil {
		s.plane = conn
		s.serve(conn)
	}
	t.Cleanup(s.Close)
	return s
}

func (s *GitStream) Key() string { return s.key }

// Fire sends a request without waiting and returns its cancel, as a UI abandoning a call would.
func (s *GitStream) Fire(method string, params any) (cancel func()) {
	s.t.Helper()
	s.mustKnow(method)
	ctx, stop := context.WithCancel(context.Background())
	raw := rawParams(s.t, params)
	go func() { _, _ = s.deps.Calls.Call(ctx, s.key, method, raw) }()
	return stop
}

func (s *GitStream) openPlane() sidecar.Stream {
	s.t.Helper()
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.plane != nil {
		return s.plane
	}
	if s.deps.Dial == nil {
		s.t.Error("git stream: the graph stream is closed and cannot be dialed again")
		return nil
	}
	conn, err := s.deps.Dial()
	if err != nil {
		s.t.Errorf("git stream: %v", err)
		return nil
	}
	s.plane = conn
	s.serve(conn)
	return conn
}

func (s *GitStream) serve(conn sidecar.Stream) {
	s.wg.Add(1)
	go func() {
		defer s.wg.Done()
		s.readLoop(conn)
	}()
}

// ClosePlane drops the data plane connection, as a closing socket does; the next Stream redials.
func (s *GitStream) ClosePlane() {
	s.mu.Lock()
	plane := s.plane
	s.plane = nil
	s.mu.Unlock()
	closeStream(plane)
}

func (s *GitStream) Close() {
	s.closed.Do(func() {
		s.mu.Lock()
		held := s.held
		s.held = nil
		plane := s.plane
		s.mu.Unlock()
		for _, id := range held {
			_, _ = s.deps.Calls.Call(context.Background(), s.key, "repo.close", rawParams(s.t, map[string]string{"repoId": id}))
		}
		closeStream(plane)
		if s.deps.Closed != nil {
			s.deps.Closed()
		}
	})
	done := make(chan struct{})
	go func() { s.wg.Wait(); close(done) }()
	select {
	case <-done:
	case <-time.After(10 * time.Second):
		s.t.Error("git stream did not shut down within 10s")
	}
}

func (s *GitStream) readLoop(conn sidecar.Stream) {
	for {
		raw, err := conn.Receive()
		if err != nil {
			s.drop(conn, err)
			return
		}
		var blob []byte
		body := raw
		if len(raw) > 0 && raw[0] == 0x00 {
			n := int(binary.BigEndian.Uint32(raw[1:5]))
			body, blob = raw[5:5+n], raw[5+n:]
		}
		var f planeFrame
		if err := json.Unmarshal(body, &f); err != nil {
			s.t.Errorf("git stream: bad frame: %v", err)
			continue
		}
		s.mu.Lock()
		w := s.waiters[f.ID]
		s.mu.Unlock()
		if w != nil {
			w.ch <- frameIn{planeFrame: f, blob: blob, raw: raw}
		}
	}
}

// drop ends every stream of a plane that ended.
func (s *GitStream) drop(plane sidecar.Stream, cause error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.lost[plane] = cause
	for id, w := range s.waiters {
		if w.plane == plane {
			endLost(id, w.ch, cause)
		}
	}
}

// endLost queues the end of stream id behind the frames it has not read.
func endLost(id int, ch chan frameIn, cause error) {
	end := frameIn{planeFrame: planeFrame{T: "end", ID: id, Error: &WireError{
		Code: string(wireipc.CodeInternal), Message: "graph stream: connection ended: " + cause.Error(),
	}}}
	go func() { ch <- end }()
}

// opened records the plane stream id rides, which may have ended already.
func (s *GitStream) opened(id int, plane sidecar.Stream) {
	s.mu.Lock()
	defer s.mu.Unlock()
	w := s.waiters[id]
	if w == nil || w.plane == plane {
		return
	}
	w.plane = plane
	if cause := s.lost[plane]; cause != nil {
		endLost(id, w.ch, cause)
	}
}

func (s *GitStream) send(f planeFrame) {
	body, err := json.Marshal(f)
	if err != nil {
		s.t.Fatal(err)
	}
	s.t.Helper()
	if conn := s.openPlane(); conn != nil {
		if err := conn.Send(body); err != nil {
			s.t.Errorf("git stream: send: %v", err)
		}
		if f.T == "open" {
			s.opened(f.ID, conn)
		}
	}
}

func (s *GitStream) register() (int, chan frameIn) {
	s.mu.Lock()
	defer s.mu.Unlock()
	id := s.nextID
	s.nextID++
	ch := make(chan frameIn, 256)
	s.waiters[id] = &gitWaiter{ch: ch}
	return id, ch
}

func (s *GitStream) unregister(id int) {
	s.mu.Lock()
	delete(s.waiters, id)
	s.mu.Unlock()
}

func rawParams(t testing.TB, params any) json.RawMessage {
	t.Helper()
	if params == nil {
		return json.RawMessage(`{}`)
	}
	b, err := json.Marshal(params)
	if err != nil {
		t.Fatalf("marshal params: %v", err)
	}
	return b
}

const requestTimeout = 60 * time.Second

func (s *GitStream) mustKnow(method string) {
	s.t.Helper()
	if !s.deps.Calls.Has(method) {
		s.t.Fatalf("%s: not a GitService method", method)
	}
}

// Request sends one request through GitService and decodes into out (nil discards); a refusal
// returns *WireError.
func (s *GitStream) Request(method string, params, out any) error {
	s.t.Helper()
	s.mustKnow(method)
	ctx, cancel := context.WithTimeout(context.Background(), requestTimeout)
	defer cancel()
	res, err := s.deps.Calls.Call(ctx, s.key, method, rawParams(s.t, params))
	if err != nil {
		var ie *ipcerr.Error
		if errors.As(err, &ie) {
			return &WireError{Code: ie.Code, Message: ie.Message}
		}
		return &WireError{Code: string(wireipc.CodeInternal), Message: err.Error()}
	}
	if out == nil && method != "repo.open" {
		return nil
	}
	raw, err := json.Marshal(res)
	if err != nil {
		return fmt.Errorf("%s: encode result: %w", method, err)
	}
	if out != nil {
		if err := json.Unmarshal(raw, out); err != nil {
			return fmt.Errorf("%s: decode result %s: %w", method, raw, err)
		}
	}
	if method == "repo.open" {
		s.hold(raw)
	}
	return nil
}

// hold records an opened repo, which Close closes again.
func (s *GitStream) hold(result []byte) {
	s.t.Helper()
	var opened struct {
		Kind string `json:"kind"`
		Repo *struct {
			RepoID string `json:"repoId"`
		} `json:"repo"`
	}
	if err := json.Unmarshal(result, &opened); err != nil {
		s.t.Fatalf("repo.open: %v", err)
	}
	if opened.Kind == "ok" && opened.Repo != nil {
		s.mu.Lock()
		s.held = append(s.held, opened.Repo.RepoID)
		s.mu.Unlock()
	}
}

func (s *GitStream) MustRequest(method string, params, out any) {
	s.t.Helper()
	if err := s.Request(method, params, out); err != nil {
		s.t.Fatalf("%s: %v", method, err)
	}
}

// GitCall sends a request and decodes the result into T, failing t on a wire error.
func GitCall[T any](t testing.TB, gs *GitStream, method string, params any) T {
	t.Helper()
	var out T
	gs.MustRequest(method, params, &out)
	return out
}

func ErrorCode(err error) string {
	var we *WireError
	if errors.As(err, &we) {
		return we.Code
	}
	return ""
}

// StreamCall is one open stream.
type StreamCall struct {
	s  *GitStream
	id int
	ch chan frameIn
}

func (s *GitStream) Stream(method string, params any, credit int) *StreamCall {
	s.t.Helper()
	if method != "graph.stream" {
		s.t.Fatalf("%s: only graph.stream rides the data plane", method)
	}
	id, ch := s.register()
	s.send(planeFrame{T: "open", ID: id, WindowKey: s.key, Params: rawParams(s.t, params), Credit: credit})
	return &StreamCall{s: s, id: id, ch: ch}
}

// Credit grants n more chunks.
func (c *StreamCall) Credit(n int) { c.s.send(planeFrame{T: "credit", ID: c.id, N: n}) }

// Cancel aborts the stream.
func (c *StreamCall) Cancel() {
	c.s.send(planeFrame{T: "cancel", ID: c.id})
	c.s.unregister(c.id)
}

// Next returns the next chunk; ok is false once the stream ended, err its failure.
func (c *StreamCall) Next() (chunk Chunk, ok bool, err error) {
	c.s.t.Helper()
	f, ok, err := c.nextFrame()
	if !ok {
		return Chunk{}, false, err
	}
	return Chunk{JSON: f.Chunk, Blob: f.blob}, true, nil
}

// NextRaw is Next returning the frame as sent, blob header included.
func (c *StreamCall) NextRaw() (raw []byte, ok bool, err error) {
	c.s.t.Helper()
	f, ok, err := c.nextFrame()
	if !ok {
		return nil, false, err
	}
	return f.raw, true, nil
}

func (c *StreamCall) nextFrame() (frameIn, bool, error) {
	c.s.t.Helper()
	select {
	case f := <-c.ch:
		if f.T == "end" {
			c.s.unregister(c.id)
			if f.Error != nil {
				return frameIn{}, false, f.Error
			}
			return frameIn{}, false, nil
		}
		return f, true, nil
	case <-time.After(requestTimeout):
		c.s.t.Fatalf("stream %d: no frame within %s", c.id, requestTimeout)
		return frameIn{}, false, nil
	}
}

// Quiet reports whether no frame arrives within d; arriving frames stay unread.
func (c *StreamCall) Quiet(d time.Duration) bool {
	c.s.t.Helper()
	select {
	case f := <-c.ch:
		c.ch <- f
		return false
	case <-time.After(d):
		return true
	}
}

// OpenAgain sends a second open with this stream's id and returns the plane's end error.
func (c *StreamCall) OpenAgain(params any) error {
	c.s.t.Helper()
	c.s.send(planeFrame{T: "open", ID: c.id, WindowKey: c.s.key, Params: rawParams(c.s.t, params), Credit: 1})
	select {
	case f := <-c.ch:
		if f.T != "end" || f.Error == nil {
			c.s.t.Fatalf("duplicate open answered %+v, want an end error", f.planeFrame)
		}
		return f.Error
	case <-time.After(requestTimeout):
		c.s.t.Fatalf("stream %d: no answer to the duplicate open within %s", c.id, requestTimeout)
		return nil
	}
}

func (c *StreamCall) Drain() []Chunk {
	c.s.t.Helper()
	var out []Chunk
	for {
		ch, ok, err := c.Next()
		if err != nil {
			c.s.t.Fatalf("stream %d ended with error: %v", c.id, err)
		}
		if !ok {
			return out
		}
		out = append(out, ch)
		c.Credit(1)
	}
}

// Events returns git events pushed to this stream's window since it opened for method; "" returns
// all.
func (s *GitStream) Events(method string) []flowtest.Event {
	var out []flowtest.Event
	for _, e := range s.deps.Events.Since(s.mark, "") {
		name, ok := s.eventName(e)
		if ok && (method == "" || name == method) {
			out = append(out, flowtest.Event{Seq: len(out), Channel: name, Data: s.rawData(e)})
		}
	}
	return out
}

func (s *GitStream) eventName(e flowtest.Event) (string, bool) {
	if e.Window != s.key || !strings.HasPrefix(e.Channel, bridge.GitEventPrefix) {
		return "", false
	}
	return strings.TrimPrefix(e.Channel, bridge.GitEventPrefix), true
}

func (s *GitStream) rawData(e flowtest.Event) json.RawMessage {
	raw, err := json.Marshal(e.Data)
	if err != nil {
		s.t.Fatalf("git event %s: marshal: %v", e.Channel, err)
	}
	return raw
}

func (s *GitStream) WaitEvent(method string, pred func(json.RawMessage) bool, timeout time.Duration) json.RawMessage {
	s.t.Helper()
	e := s.deps.Events.WaitAfter(s.t, s.mark, bridge.GitEventPrefix+method, func(e flowtest.Event) bool {
		return e.Window == s.key && (pred == nil || pred(s.rawData(e)))
	}, timeout)
	return s.rawData(e)
}
