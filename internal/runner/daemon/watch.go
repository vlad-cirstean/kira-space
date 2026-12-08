package daemon

import (
	"bufio"
	"context"
	"errors"
	"io"
	"path/filepath"
	"sort"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Watch events coalesce for watchQuiet, and a steady stream still flushes every watchMax.
const (
	watchQuiet = 100 * time.Millisecond
	watchMax   = 500 * time.Millisecond
	// maxChangePaths keeps a FileChange under proto.MaxFrame; a larger batch becomes a Rescan.
	maxChangePaths = 2000
)

// changes collects watch events between flushes.
type changes struct {
	mu     sync.Mutex
	paths  map[string]struct{}
	rescan bool
}

func (g *changes) add(rel string) {
	g.mu.Lock()
	defer g.mu.Unlock()
	if len(g.paths) >= maxChangePaths {
		g.rescan = true
		return
	}
	g.paths[rel] = struct{}{}
}

func (g *changes) markRescan() {
	g.mu.Lock()
	g.rescan = true
	g.mu.Unlock()
}

func newChanges() *changes { return &changes{paths: map[string]struct{}{}} }

// take returns the batch and empties it; nil when nothing changed.
func (g *changes) take() *proto.FileChange {
	g.mu.Lock()
	defer g.mu.Unlock()
	if len(g.paths) == 0 && !g.rescan {
		return nil
	}
	out := &proto.FileChange{Rescan: g.rescan}
	if !g.rescan {
		for p := range g.paths {
			out.Paths = append(out.Paths, p)
		}
		sort.Strings(out.Paths)
	}
	g.paths, g.rescan = map[string]struct{}{}, false
	return out
}

// serveChanges serves one watch stream: confirm, then send coalesced FileChange frames until the
// client closes the stream. A watch that cannot start answers Error{watchUnavailable} and ends,
// and the desktop lists on a timer instead.
func (c *clientConn) serveChanges(st io.Writer, br *bufio.Reader, w *proto.FileWatch) {
	svc, err := fileService(w.Root)
	if err != nil {
		_ = proto.WriteFrame(st, fileError(err))
		return
	}
	depth := fileservice.Unlimited
	if w.MaxDepth > 0 {
		depth = w.MaxDepth - 1 // FileWatch counts listed segments, the watcher counts folders below the root
	}
	wt, err := svc.Watch(fileservice.WatchOptions{Names: []string{"."}, MaxDepth: depth})
	if err != nil {
		_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeWatchDisabled, Message: err.Error()})
		return
	}
	defer func() { _ = wt.Close() }()
	if err := proto.WriteFrame(st, &proto.FileWatching{Backend: fileservice.WatchBackend()}); err != nil {
		return
	}
	ctx, cancel := context.WithCancel(c.ctx)
	defer cancel()
	go func() { // the client sends nothing after FileWatch; a read error is its close
		defer cancel()
		for {
			_, err := proto.ReadFrame(br)
			var unknown *proto.UnknownTypeError
			if err != nil && !errors.As(err, &unknown) {
				return
			}
		}
	}()
	pending := newChanges()
	var wmu sync.Mutex
	flush := fileservice.NewDebouncer(watchQuiet, watchMax, func() {
		ch := pending.take()
		if ch == nil {
			return
		}
		wmu.Lock()
		defer wmu.Unlock()
		if proto.WriteFrame(st, ch) != nil {
			cancel()
		}
	})
	defer flush.Stop()
	root := svc.Root()
	for {
		select {
		case <-ctx.Done():
			return
		case ev, ok := <-wt.Events():
			if !ok {
				return
			}
			switch rel, err := filepath.Rel(root, ev.Path); {
			case ev.Rescan:
				pending.markRescan()
			case err != nil || rel == ".":
				continue
			default:
				pending.add(filepath.ToSlash(rel))
			}
			flush.Schedule()
		}
	}
}
