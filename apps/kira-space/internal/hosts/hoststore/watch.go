package hoststore

import (
	"context"
	"errors"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

// Change is one batch of changed paths under the task folder; Rescan covers events lost while the
// link was away.
type Change = store.Change

// Follow feeds changes of the task folder to emit until ctx ends: the runner's watch while it can
// watch the folder, else a listing every Config.ScanEvery. It keeps the offline cache current
// before each emit, survives link loss by waiting for the next link, and sends a Rescan after
// every (re)connect, since changes may have landed while away. depth is the deepest watched path
// in segments, 0 for unlimited. emit runs on the calling goroutine.
func (s *Store) Follow(ctx context.Context, depth int, emit func(Change)) error {
	for ctx.Err() == nil {
		conn, err := s.cfg.Client.Wait(ctx)
		if err != nil {
			return err
		}
		ws, err := s.files.Changes(ctx, depth)
		var pe *proto.Error
		switch {
		case err == nil:
			s.catchUp(ctx, depth)
			emit(Change{Rescan: true})
			s.forward(ctx, ws, depth, emit)
			_ = ws.Close()
			select {
			case <-conn.Done():
			default: // the stream ended on a live link: do not resubscribe in a tight loop
				s.sleep(ctx)
			}
		case errors.As(err, &pe) && pe.Code == proto.CodeWatchDisabled:
			s.cfg.Log.Warn("host task watch unavailable, scanning", "root", s.cfg.Root, "err", pe.Message)
			s.scan(ctx, depth, emit)
		case unreachable(err), ctx.Err() != nil:
		default:
			s.cfg.Log.Warn("host task watch", "root", s.cfg.Root, "err", err.Error())
			s.sleep(ctx)
		}
	}
	return ctx.Err()
}

func (s *Store) sleep(ctx context.Context) {
	t := time.NewTimer(s.cfg.ScanEvery)
	defer t.Stop()
	select {
	case <-t.C:
	case <-ctx.Done():
	}
}

// forward sends batches until the stream or link ends.
func (s *Store) forward(ctx context.Context, ws *client.WatchStream, depth int, emit func(Change)) {
	defer context.AfterFunc(ctx, func() { _ = ws.Close() })() // Next blocks until the stream closes
	for ctx.Err() == nil {
		ch, err := ws.Next()
		if err != nil {
			return
		}
		if ch.Rescan {
			s.catchUp(ctx, depth)
			emit(Change{Rescan: true})
			continue
		}
		s.refresh(ctx, ch.Paths)
		emit(Change{Paths: ch.Paths})
	}
}

// scan lists on a timer while the runner cannot watch, emitting the paths whose version moved.
func (s *Store) scan(ctx context.Context, depth int, emit func(Change)) {
	first := true
	for ctx.Err() == nil {
		changed, err := s.sync(ctx, depth)
		switch {
		case err == nil && first:
			emit(Change{Rescan: true})
		case err == nil && len(changed) > 0:
			emit(Change{Paths: changed})
		case unreachable(err):
			return
		}
		first = first && err != nil
		s.sleep(ctx)
	}
}

// catchUp lists the folder into the cache after a (re)subscribe or a lost-events notice.
func (s *Store) catchUp(ctx context.Context, depth int) {
	if _, err := s.sync(ctx, depth); err != nil && !unreachable(err) && ctx.Err() == nil {
		s.cfg.Log.Warn("host task listing", "root", s.cfg.Root, "err", err.Error())
	}
}

// sync lists the folder, updates the cache and returns the paths that are new, changed or gone
// compared with what the cache held. Small files whose bytes the cache lacks are fetched, so a
// cold start leaves a readable offline copy.
func (s *Store) sync(ctx context.Context, depth int) ([]string, error) {
	defer s.cache.hold()() // one index write for the whole listing and its fetches
	before := s.cache.snapshot()
	limit := listDepth(depth)
	entries, err := s.List(ctx, store.ListOptions{MaxDepth: limit, MaxFiles: proto.MaxListEntries})
	if err != nil && !errors.Is(err, store.ErrTooManyFiles) {
		return nil, err
	}
	var changed, fetch []string
	for _, e := range entries {
		if old, had := before[e.Rel]; !had || old.Version != e.Version {
			changed = append(changed, e.Rel)
		}
		if !e.Dir && e.Refused == "" && e.Size <= s.cfg.SmallFile && !s.cache.has(e.Rel) {
			fetch = append(fetch, e.Rel)
		}
	}
	s.fetchSmall(ctx, fetch)
	if !errors.Is(err, store.ErrTooManyFiles) {
		changed = append(changed, goneBy(before, entries, limit)...)
	}
	return changed, nil
}

// fetchSmall reads the files a listing just described, which the cache lacks; the listing already
// holds their info, so no Stat goes first.
func (s *Store) fetchSmall(ctx context.Context, rels []string) {
	for _, rel := range rels {
		if ctx.Err() != nil || store.ValidRel(rel) != nil {
			continue
		}
		if _, _, err := s.Read(ctx, rel, s.cfg.SmallFile); err != nil {
			if unreachable(err) {
				return
			}
			s.cfg.Log.Debug("host task fetch", "path", rel, "err", err.Error())
		}
	}
}

// refresh updates the cache for paths a watch event named: gone paths are dropped, small files
// whose cached bytes are stale are read again, the rest keep only their info (a file that grew
// past the small limit loses its bytes).
func (s *Store) refresh(ctx context.Context, rels []string) {
	defer s.cache.hold()()
	for _, rel := range rels {
		if ctx.Err() != nil || store.ValidRel(rel) != nil {
			continue
		}
		i, err := s.files.Stat(ctx, rel)
		switch {
		case err == nil && !i.Dir && i.Refused == "" && i.Size <= s.cfg.SmallFile && !s.cache.current(rel, store.Version(i.Version)):
			// Read stores the bytes; its error is only the cache falling behind.
			if _, _, err := s.Read(ctx, rel, 0); err != nil {
				s.cfg.Log.Debug("host task refresh", "path", rel, "err", err.Error())
			}
		case err == nil:
			s.note(s.cache.putInfo(rel, infoOf(i), i.Refused))
		case unreachable(err):
			return
		default:
			_ = s.absent(rel, mapErr(err))
		}
	}
}

// maxScanDepth stands in for "unlimited" when listing.
const maxScanDepth = 16

func listDepth(depth int) int {
	if depth <= 0 {
		return maxScanDepth
	}
	return depth
}
