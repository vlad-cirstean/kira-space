// Package fileservice is the one file seam: every read, write, copy, listing and watch of a file
// goes through a Service, and guard G8 bans direct os, filepath-walk and renameio calls elsewhere.
// Leaf package: stdlib, renameio and internal/fswatch only.
//
// A Service is a Policy plus, for a rooted one, the resolved root. It holds no file descriptor:
// a rooted operation opens os.Root(root) per call. Rules:
//
//  1. Names. Rooted: relative slash path, no ".." segment. Contain cleans the name first and
//     an absolute or ".." name is ErrEscapes; Refuse requires it clean (else ErrInvalidPath).
//     Host-wide: absolute, else ErrInvalidPath. Untrusted names (agent, UI, import archive,
//     shared config repo) always go through a rooted Service.
//  2. Contain. EvalSymlinks of the joined path must stay under the resolved root; a dangling
//     symlink on the path is ErrEscapes; a missing tail resolves through its deepest existing
//     parent. The operation runs on the resolved name through os.Root, so a link swapped in
//     after the check cannot escape. Remove, RemoveAll, Rename and Lstat act on a leaf link
//     itself.
//  3. Refuse. Every component is Lstat-ed through the os.Root; a symlink is ErrUnsafe. Reads
//     open O_NOFOLLOW|O_NONBLOCK and fail ErrUnsafe unless os.SameFile(lstat, fstat).
//  4. PlainOnly. A hard link (nlink > 1) or special file is ErrUnsafe on Stat, Read and Write;
//     ReadDir, Walk and Lstat report it through Info.Refused and never read it.
//  5. Atomic write. Hidden temp file in the target dir (renameio), fsync, rename, then fsync
//     of the parent; a dir-fsync failure returns the error but the content is in place. Parents
//     are created first. IfVersion is compared before the write, so a racing writer still wins.
//     Exclusive links the temp file to the name, so a racing writer is never replaced.
//  6. Perms. Files 0644, dirs 0755; Private 0600 and 0700. WriteOptions.Perm overrides, Static
//     ignores the umask and re-tightens a looser file, KeepPerm copies the existing mode.
//  7. Caps. Read(name, max): max 0 means Policy.MaxRead, else DefaultMaxRead. A file over the
//     cap, or growing past it while read, is ErrTooLarge. Walk past MaxFiles is ErrTooManyFiles
//     with the first entries returned. WalkOptions.SkipUnreadable skips a denied subfolder.
//  8. Errors. A *fs.PathError whose Path is the rel name (rooted) or absolute name (host-wide);
//     OS failures keep their errno. Policy failures carry a *PolicyError. Remove of a missing
//     name is nil.
//  9. Rename. Same Service only; target parents are created; both parent dirs are fsynced.
//     NoReplace checks then renames (that race is documented, not closed). Cross-Service moves
//     use Copy then RemoveAll.
//  10. Copy. Dirs, regular files and symlinks (kept as links) with source modes, through
//     to+".tmp", verified (type, size, sha256, link target), then renamed.
//  11. Watch. Each name is checked, then watched through internal/fswatch with absolute roots;
//     events keep the caller's absolute spelling.
package fileservice

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"time"
)

const DefaultMaxRead = 64 << 20

// Sentinels. ErrNotExist and ErrExist are the io/fs ones.
var (
	ErrNotExist = fs.ErrNotExist
	ErrExist    = fs.ErrExist
	// ErrInvalidPath marks a name that breaks rule 1, or a file where a folder is needed.
	ErrInvalidPath = errors.New("fileservice: invalid path")
	ErrEscapes     = errors.New("fileservice: path escapes root")
	ErrUnsafe      = errors.New("fileservice: unsafe file")
	// ErrTooLarge marks a read over the cap.
	ErrTooLarge = errors.New("fileservice: file too large")
	// ErrTooManyFiles marks a walk over MaxFiles.
	ErrTooManyFiles = errors.New("fileservice: too many files")
	ErrConflict     = errors.New("fileservice: version conflict")
)

type PolicyError struct {
	Kind   error
	Detail string
}

func (e *PolicyError) Error() string { return e.Kind.Error() + ": " + e.Detail }
func (e *PolicyError) Unwrap() error { return e.Kind }

func policy(kind error, format string, args ...any) error {
	return &PolicyError{Kind: kind, Detail: fmt.Sprintf(format, args...)}
}

type SymlinkRule uint8

const (
	Contain SymlinkRule = iota
	Refuse
)

type Policy struct {
	Root      string      // "" = host-wide (absolute names); else clean relative slash names under Root
	Symlinks  SymlinkRule // rooted only
	PlainOnly bool        // refuse hard-linked and special files
	Private   bool
	MaxRead   int64
	Existing  bool // rooted: Root must already exist; New fails instead of creating it
}

type Service struct {
	p    Policy
	root string // resolved Root, "" host-wide
}

var (
	host        = &Service{}
	hostPrivate = &Service{p: Policy{Private: true}}
)

func Host() *Service { return host }

func HostPrivate() *Service { return hostPrivate }

// New returns the Service of p; a rooted Policy creates Root and resolves its own symlinks once.
func New(p Policy) (*Service, error) {
	if p.Root == "" {
		return &Service{p: p}, nil
	}
	s := &Service{p: p}
	if !p.Existing {
		if err := os.MkdirAll(p.Root, s.dirPerm()); err != nil {
			return nil, fmt.Errorf("fileservice: create root: %w", err)
		}
	}
	real, err := filepath.EvalSymlinks(p.Root)
	if err != nil {
		return nil, fmt.Errorf("fileservice: resolve root: %w", err)
	}
	if real, err = filepath.Abs(real); err != nil {
		return nil, fmt.Errorf("fileservice: resolve root: %w", err)
	}
	s.root = real
	return s, nil
}

func (s *Service) Root() string { return s.root }

func (s *Service) dirPerm() fs.FileMode {
	if s.p.Private {
		return 0o700
	}
	return 0o755
}

func (s *Service) filePerm() fs.FileMode {
	if s.p.Private {
		return 0o600
	}
	return 0o644
}

func (s *Service) maxRead(max int64) int64 {
	switch {
	case max > 0:
		return max
	case s.p.MaxRead > 0:
		return s.p.MaxRead
	}
	return DefaultMaxRead
}

type Version string

type Info struct {
	Size    int64
	Mode    fs.FileMode
	ModTime time.Time
	Dir     bool
	Version Version
	// Refused is why the entry is unusable ("symlink", "hard link", "special file").
	Refused string
}

// Entry is one listed path: Name is the base name (ReadDir) or the slash path under the walked dir
// (Walk).
type Entry struct {
	Name string
	Info
}

type WriteOptions struct {
	Perm      fs.FileMode // 0 = policy default
	KeepPerm  bool        // keep the existing file's mode
	Static    bool
	IfVersion *Version // nil unconditional; "" must be absent; else must equal the current version
	// Exclusive creates the file only if absent, atomically via a hard-linked temp file; ErrExist
	// otherwise.
	Exclusive bool
}

type RenameOptions struct{ NoReplace bool }

type WalkOptions struct {
	MaxDepth int // deepest listed path in segments; a dir at the limit is listed, not entered; 0 = none
	MaxFiles int
	SkipDir  func(rel string) bool
	// SkipUnreadable skips a subfolder whose readdir is denied; the walked root still fails.
	SkipUnreadable bool
}

func versionOf(fi fs.FileInfo) Version {
	return Version(fmt.Sprintf("%d-%d", fi.Size(), fi.ModTime().UnixNano()))
}

func (s *Service) infoOf(fi fs.FileInfo) Info {
	return Info{Size: fi.Size(), Mode: fi.Mode(), ModTime: fi.ModTime(), Dir: fi.IsDir(), Version: versionOf(fi), Refused: s.refusal(fi)}
}

func (s *Service) refusal(fi fs.FileInfo) string {
	if !s.p.PlainOnly && s.p.Symlinks != Refuse {
		return ""
	}
	switch {
	case fi.Mode()&fs.ModeSymlink != 0:
		return "symlink"
	case fi.IsDir() || !s.p.PlainOnly:
		return ""
	case !fi.Mode().IsRegular():
		return "special file"
	case linkCount(fi) > 1:
		return "hard link"
	}
	return ""
}
