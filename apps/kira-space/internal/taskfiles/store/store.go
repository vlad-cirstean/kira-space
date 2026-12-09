// Package store is the storage seam of task files: relative slash paths, opaque versions, host
// details only in adapters.
package store

import (
	"context"
	"errors"
)

// Version is an opaque token that changes when a file's content may have: size plus mtime locally,
// an ETag in object storage.
type Version string

type Info struct {
	Size    int64
	Version Version
	Dir     bool
	// Stale marks a view served from an offline cache; Local never sets it.
	Stale bool
}

type Entry struct {
	Rel string
	Info
	// Refused is why an entry is unusable (symlink, hard link, special file), never followed or
	// read; "" if usable.
	Refused string
}

type ListOptions struct {
	// MaxDepth is the deepest listed path in segments; a directory at the limit is listed, not
	// entered.
	MaxDepth int
	// MaxFiles caps the listing; over it returns ErrTooManyFiles with the first MaxFiles.
	MaxFiles int
}

var (
	ErrNotExist = errors.New("taskfiles/store: file does not exist")
	ErrExist    = errors.New("taskfiles/store: file already exists")
	// ErrInvalidPath marks a path that is not a clean relative slash path.
	ErrInvalidPath = errors.New("taskfiles/store: invalid path")
	// ErrUnsafe marks a symlink, a hard-linked file or a special file.
	ErrUnsafe = errors.New("taskfiles/store: unsafe file")
	// ErrTooLarge marks a file over the read cap.
	ErrTooLarge = errors.New("taskfiles/store: file too large")
	// ErrTooManyFiles marks a listing over MaxFiles.
	ErrTooManyFiles = errors.New("taskfiles/store: too many files")
	ErrConflict     = errors.New("taskfiles/store: version conflict")
	// ErrUnavailable marks a store that cannot be reached: a write is refused, a read has no
	// cached copy.
	ErrUnavailable = errors.New("taskfiles/store: unavailable")
)

type Store interface {
	// Stat returns the entry's info without reading it.
	Stat(ctx context.Context, rel string) (Info, error)
	// Read returns the file, ErrTooLarge when it is over max bytes.
	Read(ctx context.Context, rel string, max int64) ([]byte, Info, error)
	// List returns every entry under the root in path order.
	List(ctx context.Context, opt ListOptions) ([]Entry, error)
	// WriteAtomic replaces the file whole; nil ifVersion is unconditional, a pointer to "" requires
	// absence, else it must equal the current version.
	WriteAtomic(ctx context.Context, rel string, data []byte, ifVersion *Version) (Info, error)
	// Remove deletes a file, or a folder with everything in it.
	Remove(ctx context.Context, rel string) error
	// Rename moves a file or folder, ErrExist when the target is there.
	Rename(ctx context.Context, from, to string) error
}

// Rooted is a Store whose files are a folder on this machine; Root is its absolute path. A Store
// that lives elsewhere (a Docker host) is not Rooted: no local path names its files.
type Rooted interface {
	Store
	Root() string
}

// Change is one batch of changed paths under a store's root, slash-separated. Rescan means events
// were lost or the store was away: list everything again.
type Change struct {
	Paths  []string
	Rescan bool
}

// Follower is a Store that reports changes made outside it, such as an agent writing in a host.
type Follower interface {
	Store
	// Follow feeds changes to emit until ctx ends; depth is the deepest watched path in segments,
	// 0 for unlimited. emit runs on the calling goroutine.
	Follow(ctx context.Context, depth int, emit func(Change)) error
}
