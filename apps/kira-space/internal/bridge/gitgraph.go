package bridge

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/graphplane"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// GitGraphStreamName is the named stream carrying graph chunks (graphplane's wire).
const GitGraphStreamName = "gitgraph"

// maxGitGraphFrameBytes caps one frame (32 MiB); a graph-chunk blob must fit in one.
const maxGitGraphFrameBytes = 32 << 20

// ServeGitGraph runs the graph data plane for one renderer connection; Open frames name their
// window and share GitService's Conn. strict refuses unknown request fields.
func ServeGitGraph(ctx context.Context, windows *GitWindows, conn StreamSession, strict bool) {
	graphplane.Serve(ctx, conn, func(ctx context.Context, windowKey string, params json.RawMessage, emit func(payload any, blob []byte) error) error {
		if strict {
			if err := jsonx.Strict(params, &gitrpc.GraphStreamParams{}); err != nil {
				return ipcerr.BadRequest("graph.stream: " + err.Error())
			}
		}
		w, ok := windows.lookup(windowKey)
		if !ok {
			return ipcerr.T(ipcerr.CodeConflict, "backend.space.gitrpc.repoNotOpen.body", nil)
		}
		return w.handlers.GraphStream(ctx, params, emit)
	}, maxGitGraphFrameBytes, strict)
}
