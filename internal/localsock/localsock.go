// Package localsock is the shared mkdtemp-then-unix-socket bootstrap of the Claude hooks listener and gitaskpass.New: a fresh
// 0700 temp dir, a unix socket "s" inside it (macOS caps sun_path at 104 bytes), chmod 0600, and a random hex token. Callers
// build their own server on top; this package owns only the directory, socket and token.
package localsock

import (
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"net"
	"os"
	"path/filepath"
	"sync"
)

// minTokenBytes rejects an empty or guessable token: an empty one would match a missing bearer header.
const minTokenBytes = 16

// Options configures Listen.
type Options struct {
	// DirPrefix is os.MkdirTemp's own pattern prefix (e.g. "kira-agent-", "kira-askpass-"), kept
	// per caller so a stray temp directory in a bug report is traceable to its subsystem.
	DirPrefix string
	// TokenBytes is RandHex's own byte count (the Claude hooks listener and gitaskpass both use 32).
	TokenBytes int
}

// Listener owns a temp directory and the unix socket inside it; Close removes both. It embeds net.Listener so a caller serving
// its own protocol (the hooks http.Server) can use it directly; Serve is for a plain accept loop (gitaskpass).
type Listener struct {
	net.Listener
	// Dir is the temp directory's own path — callers write a shim script or other files beside the
	// socket inside it.
	Dir string
	// SockPath is the unix socket's own path, inside Dir.
	SockPath string
	// Token is a fresh random hex string, TokenBytes long — a shared secret callers hand to
	// whatever they spawn, checked (constant-time) against every request this socket receives.
	Token string

	mu     sync.Mutex // guards closed and wg.Add against Close's wg.Wait
	closed bool
	wg     sync.WaitGroup
}

// Listen creates opts.DirPrefix's own 0700 temp directory, a unix socket named "s" inside it (chmod
// 0600), and a fresh opts.TokenBytes-byte token.
func Listen(opts Options) (*Listener, error) {
	if opts.TokenBytes < minTokenBytes {
		return nil, fmt.Errorf("localsock: TokenBytes %d below minimum %d", opts.TokenBytes, minTokenBytes)
	}
	dir, err := os.MkdirTemp("", opts.DirPrefix)
	if err != nil {
		return nil, fmt.Errorf("localsock: mkdtemp: %w", err)
	}

	sockPath := filepath.Join(dir, "s")
	ln, err := net.Listen("unix", sockPath)
	if err != nil {
		_ = os.RemoveAll(dir)
		return nil, fmt.Errorf("localsock: listen: %w", err)
	}
	if err := os.Chmod(sockPath, 0o600); err != nil {
		_ = ln.Close()
		_ = os.RemoveAll(dir)
		return nil, fmt.Errorf("localsock: chmod socket: %w", err)
	}

	token, err := RandHex(opts.TokenBytes)
	if err != nil {
		_ = ln.Close()
		_ = os.RemoveAll(dir)
		return nil, fmt.Errorf("localsock: token: %w", err)
	}

	return &Listener{Listener: ln, Dir: dir, SockPath: sockPath, Token: token}, nil
}

// Accept returning an error ends the loop unconditionally: callers only stop a listener by closing it, so no other error is
// worth telling apart from "closed".
func (l *Listener) Serve(handle func(net.Conn)) {
	for {
		conn, err := l.Accept()
		if err != nil {
			return
		}
		l.mu.Lock()
		if l.closed {
			l.mu.Unlock()
			_ = conn.Close()
			return
		}
		l.wg.Add(1)
		l.mu.Unlock()
		go func() {
			defer l.wg.Done()
			handle(conn)
		}()
	}
}

// Close stops accepting, waits for in-flight Serve handlers and removes Dir, including whatever the caller wrote beside the
// socket (shim script, generated document).
func (l *Listener) Close() error {
	l.mu.Lock()
	l.closed = true
	l.mu.Unlock()
	err := l.Listener.Close()
	l.wg.Wait()
	if rmErr := os.RemoveAll(l.Dir); err == nil {
		err = rmErr
	}
	return err
}

// RandHex returns n random bytes, hex-encoded.
func RandHex(n int) (string, error) {
	buf := make([]byte, n)
	if _, err := rand.Read(buf); err != nil {
		return "", err
	}
	return hex.EncodeToString(buf), nil
}
