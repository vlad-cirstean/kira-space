package daemon

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io/fs"
	"net"
	"os"
	"path/filepath"
	"strings"
	"syscall"
)

// Files of a daemon's state dir.
const (
	SockFile      = "sock"       // unix socket, 0600
	LockFile      = "lock"       // flock, one daemon per state dir
	StateFile     = "state.json" // pid, version, socket paths
	LogFile       = "runner.log" // rotated at LogMax, LogKeep files
	sockPathFile  = "sockpath"   // real socket path when SockFile would exceed sun_path
	hooksSockFile = "hooks.sock"
)

// maxSockPath is the longest unix socket path that binds everywhere: macOS caps sun_path at 104
// bytes including the NUL.
const maxSockPath = 103

// SockPath is where the daemon of state dir state listens: the sockpath file when the socket
// had to move, else <state>/sock.
func SockPath(state string) string {
	if b, err := os.ReadFile(filepath.Join(state, sockPathFile)); err == nil {
		if p := strings.TrimSpace(string(b)); p != "" {
			return p
		}
	}
	return filepath.Join(state, SockFile)
}

// shortDir is the 0700 fallback dir for sockets whose state path is too long, keyed by the state
// dir so one daemon always lands in the same place.
func shortDir(state string) (string, error) {
	sum := sha256.Sum256([]byte(state))
	dir := filepath.Join(os.TempDir(), "kira-run-"+hex.EncodeToString(sum[:4]))
	if err := os.Mkdir(dir, 0o700); err != nil && !errors.Is(err, fs.ErrExist) {
		return "", err
	}
	// A pre-existing dir is only ours when it is a real directory, owned by us, closed to others.
	fi, err := os.Lstat(dir)
	if err != nil {
		return "", err
	}
	st, ok := fi.Sys().(*syscall.Stat_t)
	if !fi.IsDir() || !ok || int(st.Uid) != os.Getuid() {
		return "", fmt.Errorf("runner: socket dir %s is not ours", dir)
	}
	if err := os.Chmod(dir, 0o700); err != nil {
		return "", err
	}
	return dir, nil
}

// listenUnix binds a 0600 unix socket for state dir state. name is the file inside the state dir,
// short the file inside the fallback dir. The caller holds the daemon lock, so a socket file that
// is already there is stale.
func listenUnix(state, name, short string) (net.Listener, string, error) {
	path := filepath.Join(state, name)
	if len(path) > maxSockPath {
		dir, err := shortDir(state)
		if err != nil {
			return nil, "", err
		}
		path = filepath.Join(dir, short)
		if len(path) > maxSockPath {
			return nil, "", fmt.Errorf("runner: socket path %q too long", path)
		}
	}
	if err := os.Remove(path); err != nil && !errors.Is(err, fs.ErrNotExist) {
		return nil, "", err
	}
	ln, err := net.Listen("unix", path)
	if err != nil {
		return nil, "", err
	}
	if err := os.Chmod(path, 0o600); err != nil {
		_ = ln.Close()
		return nil, "", err
	}
	return ln, path, nil
}
