package flowharness

import (
	"context"
	"fmt"
	"io"
	"sync"
	"sync/atomic"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// The git and engine streams are wirestream's, here over in-memory connections to the bridge's own
// stream servers.
type (
	GitStream  = wirestream.GitStream
	StreamCall = wirestream.StreamCall
	Chunk      = wirestream.Chunk
	GraphMeta  = wirestream.GraphMeta
	GraphRow   = wirestream.GraphRow
	GraphRef   = wirestream.GraphRef
	WireError  = wirestream.WireError
)

func ErrorCode(err error) string { return wirestream.ErrorCode(err) }

// GitCall sends a request and decodes the result into T, failing t on a wire error.
func GitCall[T any](t testing.TB, gs *GitStream, method string, params any) T {
	t.Helper()
	return wirestream.GitCall[T](t, gs, method, params)
}

// pipeConn is the in-memory twin of application.StreamConn: whole frames both ways.
type pipeConn struct {
	in, out chan []byte
	mu      sync.RWMutex
	closed  bool
}

// Send drops the frame once Close ran, as a write to a dead socket would.
func (c *pipeConn) Send(frame []byte) error {
	c.mu.RLock()
	defer c.mu.RUnlock()
	if c.closed {
		return nil
	}
	c.out <- append([]byte(nil), frame...)
	return nil
}

// Close ends what the peer receives.
func (c *pipeConn) Close() error {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.closed {
		c.closed = true
		close(c.out)
	}
	return nil
}

func (c *pipeConn) Receive() ([]byte, error) {
	b, ok := <-c.in
	if !ok {
		return nil, io.EOF
	}
	return b, nil
}

// servePipe returns the client end of a connection serve runs on. The client reads EOF once serve
// returned.
func servePipe(serve func(sidecar.Stream)) *pipeConn {
	client := &pipeConn{in: make(chan []byte, 64), out: make(chan []byte, 64)}
	server := &pipeConn{in: client.out, out: client.in}
	go func() {
		serve(server)
		_ = server.Close()
	}()
	return client
}

var gitStreamSeq atomic.Int64

func (a *App) OpenGitStream() *GitStream {
	return a.OpenGitStreamFor(fmt.Sprintf("flow-git-%d", gitStreamSeq.Add(1)))
}

// OpenGitStreamFor opens a stream on windowKey's connection; streams on one key share it.
func (a *App) OpenGitStreamFor(windowKey string) *GitStream {
	a.t.Helper()
	return wirestream.OpenGit(a.t, nil, wirestream.GitDeps{
		Window: windowKey,
		Events: a.Events,
		Calls:  boundGit{a},
		Dial: func() (sidecar.Stream, error) {
			return servePipe(func(s sidecar.Stream) {
				bridge.ServeGitGraph(context.Background(), a.W.GitWindows, s, true)
			}), nil
		},
		Closed: func() { a.W.GitWindows.Close(windowKey) },
	})
}
