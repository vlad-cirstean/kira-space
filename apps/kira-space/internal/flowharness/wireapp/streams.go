package wireapp

import (
	"fmt"
	"sync/atomic"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

var gitStreamSeq atomic.Int64

// OpenGitStream opens a git stream on a key of its own.
func (a *App) OpenGitStream() *wirestream.GitStream {
	a.t.Helper()
	return a.OpenGitStreamFor(fmt.Sprintf("flow-git-%d", gitStreamSeq.Add(1)))
}

// OpenGitStreamFor opens a stream on windowKey's connection; streams on one key share it. The
// backend keeps that connection until the window closes or the backend ends.
func (a *App) OpenGitStreamFor(windowKey string) *wirestream.GitStream {
	a.t.Helper()
	return wirestream.OpenGit(a.t, nil, wirestream.GitDeps{
		Window: windowKey,
		Events: a.Events,
		Calls:  wirestream.BoundCalls(a),
		Dial: func() (sidecar.Stream, error) {
			return a.OpenStream(bridge.GitGraphStreamName)
		},
	})
}

// DataStream opens a client of the engine stream; it dies with the running backend.
func (a *App) DataStream(t testing.TB) *wirestream.DataStream {
	t.Helper()
	conn, err := a.OpenStream(bridge.StreamName)
	if err != nil {
		t.Fatalf("engine stream: %v", err)
	}
	return wirestream.OpenData(t, conn)
}
