package client

import (
	"context"
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"path/filepath"
	"regexp"
	"slices"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// BinName is the runner binary's file name inside a version dir.
const BinName = "kira-runner"

// probeTimeout bounds the handshake of a version scan.
const probeTimeout = 2 * time.Second

var versionName = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._+-]{0,63}$`)

// Launcher installs and starts the local daemon of one runner version. Versions live side by side
// under Home as <Home>/<version>/{kira-runner, sock, lock, journal/...}: a newer desktop starts its
// own daemon and never touches one that holds sessions.
type Launcher struct {
	Home    string // <KiraSpaceHome>/runner
	Version string // this desktop's runner version
	Source  string // bundled binary, Contents/Resources/runner/<os>-<arch>/kira-runner
	Options Options

	once sync.Once
	exe  string
	err  error
}

// Dir is the state dir of version ver.
func (l *Launcher) Dir(ver string) string { return filepath.Join(l.Home, ver) }

// Install copies the bundled binary to <Home>/<Version>/kira-runner (dir and file 0700) through an
// atomic rename. A copy that already matches is left alone. It returns the installed path.
func (l *Launcher) Install() (string, error) {
	if !versionName.MatchString(l.Version) {
		return "", fmt.Errorf("runner version %q is not a valid dir name", l.Version)
	}
	dir := l.Dir(l.Version)
	files := fileservice.HostPrivate()
	if err := files.MkdirAll(dir); err != nil {
		return "", err
	}
	dst := filepath.Join(dir, BinName)
	if same, err := sameFile(l.Source, dst); err != nil {
		return "", err
	} else if same {
		return dst, nil
	}
	src, _, err := files.Open(l.Source)
	if err != nil {
		return "", fmt.Errorf("bundled runner: %w", err)
	}
	defer src.Close()
	pf, err := files.Create(dst, fileservice.WriteOptions{Perm: 0o700, Static: true})
	if err != nil {
		return "", err
	}
	defer func() { _ = pf.Discard() }()
	if _, err := io.Copy(pf, src); err != nil {
		return "", err
	}
	_, err = pf.Commit()
	return dst, err
}

// sameFile reports whether b exists with the content of a.
func sameFile(a, b string) (bool, error) {
	hb, err := fileHash(b)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	ha, err := fileHash(a)
	return err == nil && ha == hb, err
}

func fileHash(path string) ([sha256.Size]byte, error) {
	var sum [sha256.Size]byte
	f, _, err := fileservice.HostPrivate().Open(path)
	if err != nil {
		return sum, err
	}
	defer f.Close()
	h := sha256.New()
	if _, err := io.Copy(h, f); err != nil {
		return sum, err
	}
	copy(sum[:], h.Sum(nil))
	return sum, nil
}

// Transport dials this version's daemon, installing the binary and starting the daemon first
// when none runs. A daemon that died is started again by the next reconnect, and reloads its
// sessions from their journals.
func (l *Launcher) Transport() transport.Transport { return (*localTransport)(l) }

type localTransport Launcher

func (t *localTransport) Name() string { return "local" }

func (t *localTransport) Dial(ctx context.Context) (transport.Link, error) {
	l := (*Launcher)(t)
	l.once.Do(func() { l.exe, l.err = l.Install() })
	if l.err != nil {
		return nil, l.err
	}
	state := l.Dir(l.Version)
	conn, err := daemon.DialDaemon(ctx, daemon.StdioOptions{
		State: state,
		Start: func() error { return daemon.StartProcess(l.exe, state) },
	})
	if err != nil {
		return nil, err
	}
	return conn, nil
}

// Version is one runner version dir on disk.
type Version struct {
	Version string
	Dir     string
	Running bool            // a daemon holds the dir's lock
	Info    *proto.HelloAck // handshake answer of a running daemon; nil when it did not answer
}

// Versions lists the runner dirs under Home. A running daemon is handshaken for its Info.
func (l *Launcher) Versions(ctx context.Context) ([]Version, error) {
	ents, err := fileservice.HostPrivate().ReadDir(l.Home)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	var out []Version
	for _, e := range ents {
		if !e.Dir || !versionName.MatchString(e.Name) {
			continue
		}
		v := Version{Version: e.Name, Dir: l.Dir(e.Name)}
		v.Running = !daemon.LockFree(v.Dir)
		if v.Running {
			v.Info = l.probe(ctx, v.Dir)
		}
		out = append(out, v)
	}
	return out, nil
}

func (l *Launcher) probe(ctx context.Context, dir string) *proto.HelloAck {
	ctx, cancel := context.WithTimeout(ctx, probeTimeout)
	defer cancel()
	c, err := Dial(ctx, transport.UnixSocket{Path: daemon.SockPath(dir)}, l.Options)
	if err != nil {
		return nil
	}
	defer c.Close()
	return c.Info()
}

// GC deletes the dirs of versions whose daemon is not running, except those named in keep.
// Callers keep their own version, the supported previous one and every version a runner_sessions
// row references: a stopped daemon's journals may hold exits nobody applied yet. The dir's lock is
// held while it is deleted, so a daemon cannot start into a half-deleted dir. It returns the
// versions removed.
func (l *Launcher) GC(keep ...string) ([]string, error) {
	ents, err := fileservice.HostPrivate().ReadDir(l.Home)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	var removed []string
	for _, e := range ents {
		if !e.Dir || !versionName.MatchString(e.Name) || slices.Contains(keep, e.Name) {
			continue
		}
		dir := l.Dir(e.Name)
		lock, ok, err := filelock.TryLock(filepath.Join(dir, daemon.LockFile))
		if err != nil {
			return removed, err
		}
		if !ok {
			continue // a daemon runs there
		}
		err = fileservice.HostPrivate().RemoveAll(dir)
		_ = lock.Close()
		if err != nil {
			return removed, err
		}
		removed = append(removed, e.Name)
	}
	return removed, nil
}
