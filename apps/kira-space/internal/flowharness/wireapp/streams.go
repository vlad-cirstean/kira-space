package wireapp

import (
	"context"
	"fmt"
	"sync/atomic"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

var gitStreamSeq atomic.Int64

// OpenGitStream opens a git stream on a key of its own.
func (a *App) OpenGitStream() *wirestream.GitStream {
	a.t.Helper()
	return a.OpenGitStreamFor(fmt.Sprintf("flow-git-%d", gitStreamSeq.Add(1)))
}

// OpenGitStreamFor opens a stream on windowKey's connection; streams on one key share it. The
// backend keeps a window's connection until the window closes or the backend ends; on a key with
// no window, closing the stream releases it.
func (a *App) OpenGitStreamFor(windowKey string) *wirestream.GitStream {
	a.t.Helper()
	backend := a.current()
	return wirestream.OpenGit(a.t, nil, wirestream.GitDeps{
		Closed: func() {
			// A later backend has nothing of this stream's.
			if a.current() != backend || a.WindowMgr.Live(windowKey) {
				return
			}
			args := testseam.CloseGitWindowArgs{Key: windowKey}
			if err := a.Test.CloseGitWindow(context.Background(), args); err != nil {
				a.t.Errorf("close the git connection of %s: %v", windowKey, err)
			}
		},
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
