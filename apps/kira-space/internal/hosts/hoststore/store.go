// Package hoststore is the task folder store of a task that lives in a host: file ops on the
// runner behind the store.Store seam, plus an offline copy. Online it reads and writes the host's
// folder with version checks, so an agent editing the same files yields a conflict, never a lost
// update. Offline it serves the last copy it saw with Info.Stale set and refuses writes with
// store.ErrUnavailable.
package hoststore

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

// Config configures a Store.
type Config struct {
	// Client is the link to the runner that holds the folder.
	Client *client.Client
	// Root is the task folder on the host, an absolute path such as /kira/work/tasks/<taskId>.
	Root string
	// Cache is the local folder of the offline copy, <KiraSpaceHome>/hosts/<id>/taskcache/<taskId>.
	Cache string
	// ScanEvery is how often Watch lists the folder when the runner cannot watch it. Default 5 s.
	ScanEvery time.Duration
	// SmallFile is the size up to which Watch refreshes a changed file's cached bytes at once;
	// larger files are fetched on the next read. Default 1 MiB.
	SmallFile int64
	Log       *slog.Logger
}

// Store implements store.Store over the runner's file ops.
type Store struct {
	cfg   Config
	files *client.Files
	cache *offlineCopy
}

var _ store.Follower = (*Store)(nil)

// New returns the store of cfg.Root, opening its offline cache.
func New(cfg Config) (*Store, error) {
	if cfg.ScanEvery <= 0 {
		cfg.ScanEvery = 5 * time.Second
	}
	if cfg.SmallFile <= 0 {
		cfg.SmallFile = 1 << 20
	}
	if cfg.Log == nil {
		cfg.Log = slog.Default()
	}
	c, err := openCopy(cfg.Cache)
	if err != nil {
		return nil, err
	}
	return &Store{cfg: cfg, files: cfg.Client.Files(cfg.Root), cache: c}, nil
}

// HostPath is the task folder on the host. It is no local path, so Store is not a store.Rooted.
func (s *Store) HostPath() string { return s.cfg.Root }

// unreachable reports an error that means the runner cannot be asked: no live link, or the link
// died mid-request.
func unreachable(err error) bool {
	return errors.Is(err, client.ErrNotLinked) || errors.Is(err, client.ErrLinkLost) || errors.Is(err, client.ErrClosed)
}

func infoOf(i proto.FileInfo) store.Info {
	return store.Info{Size: i.Size, Version: store.Version(i.Version), Dir: i.Dir}
}

// mapErr turns a runner error into the store's sentinels, keeping the runner's text.
func mapErr(err error) error {
	var pe *proto.Error
	if err == nil || !errors.As(err, &pe) {
		return err
	}
	var kind error
	switch pe.Code {
	case proto.CodeNotExist:
		kind = store.ErrNotExist
	case proto.CodeExist:
		kind = store.ErrExist
	case proto.CodeInvalidPath:
		kind = store.ErrInvalidPath
	case proto.CodeUnsafe:
		kind = store.ErrUnsafe
	case proto.CodeTooLarge:
		kind = store.ErrTooLarge
	case proto.CodeVersion:
		kind = store.ErrConflict
	default:
		return err
	}
	return fmt.Errorf("%w: %s", kind, pe.Message)
}

func refuse(err error) error {
	return fmt.Errorf("%w: host unreachable (%v)", store.ErrUnavailable, err)
}

func (s *Store) Stat(ctx context.Context, rel string) (store.Info, error) {
	if err := store.ValidRel(rel); err != nil {
		return store.Info{}, err
	}
	i, err := s.files.Stat(ctx, rel)
	switch {
	case err == nil:
		out := infoOf(i)
		s.note(s.cache.putInfo(rel, out, i.Refused))
		return out, nil
	case unreachable(err):
		if out, ok := s.cache.info(rel); ok {
			return out, nil
		}
		return store.Info{}, refuse(err)
	}
	return store.Info{}, s.absent(rel, mapErr(err))
}

func (s *Store) Read(ctx context.Context, rel string, max int64) ([]byte, store.Info, error) {
	if err := store.ValidRel(rel); err != nil {
		return nil, store.Info{}, err
	}
	data, i, err := s.files.Read(ctx, rel, max)
	switch {
	case err == nil:
		out := infoOf(i)
		s.note(s.cache.putFile(rel, data, out))
		return data, out, nil
	case unreachable(err):
		b, out, known, kept := s.cache.read(rel)
		switch {
		case !known || !kept:
			return nil, store.Info{}, refuse(err)
		case max > 0 && int64(len(b)) > max:
			return nil, store.Info{}, fmt.Errorf("%w: %s is %d bytes, the cap is %d", store.ErrTooLarge, rel, len(b), max)
		}
		return b, out, nil
	}
	return nil, store.Info{}, s.absent(rel, mapErr(err))
}

func (s *Store) List(ctx context.Context, opt store.ListOptions) ([]store.Entry, error) {
	entries, over, err := s.files.List(ctx, opt.MaxDepth, opt.MaxFiles)
	switch {
	case err == nil:
		out := make([]store.Entry, len(entries))
		for k, e := range entries {
			out[k] = store.Entry{Rel: e.Rel, Info: infoOf(e.FileInfo), Refused: e.Refused}
		}
		s.note(s.cache.applyList(out, max(opt.MaxDepth, 1), !over))
		if over {
			return out, fmt.Errorf("%w: more than %d entries", store.ErrTooManyFiles, len(out))
		}
		return out, nil
	case unreachable(err):
		return s.cache.list(opt)
	}
	return nil, mapErr(err)
}

func (s *Store) WriteAtomic(ctx context.Context, rel string, data []byte, ifVersion *store.Version) (store.Info, error) {
	if err := store.ValidRel(rel); err != nil {
		return store.Info{}, err
	}
	var iv *string
	if ifVersion != nil {
		v := string(*ifVersion)
		iv = &v
	}
	i, err := s.files.Write(ctx, rel, data, iv)
	switch {
	case err == nil:
		out := infoOf(i)
		s.note(s.cache.putFile(rel, data, out))
		return out, nil
	case unreachable(err):
		return store.Info{}, refuse(err)
	}
	return store.Info{}, mapErr(err)
}

func (s *Store) Remove(ctx context.Context, rel string) error {
	if err := store.ValidRel(rel); err != nil {
		return err
	}
	if err := s.files.Remove(ctx, rel); err != nil {
		if unreachable(err) {
			return refuse(err)
		}
		return mapErr(err)
	}
	s.note(s.cache.forget(rel))
	return nil
}

func (s *Store) Rename(ctx context.Context, from, to string) error {
	if err := store.ValidRel(from); err != nil {
		return err
	}
	if err := store.ValidRel(to); err != nil {
		return err
	}
	if err := s.files.Rename(ctx, from, to); err != nil {
		if unreachable(err) {
			return refuse(err)
		}
		return s.absent(from, mapErr(err))
	}
	s.note(s.cache.rename(from, to))
	return nil
}

// absent drops the cached copy of a path the host says is gone, then returns err.
func (s *Store) absent(rel string, err error) error {
	if errors.Is(err, store.ErrNotExist) {
		s.note(s.cache.forget(rel))
	}
	return err
}

// note logs a cache failure: the cache is a convenience, so a failed save never fails the op.
func (s *Store) note(err error) {
	if err != nil {
		s.cfg.Log.Warn("host task cache", "root", s.cfg.Root, "err", err.Error())
	}
}
