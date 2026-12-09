// Package localsock bootstraps a 0700 temp dir holding unix socket "s" (macOS caps sun_path at 104
// bytes) plus a random hex token; callers build their server on top.
package localsock

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"fmt"
	"net"
	"os"
	"path/filepath"
	"sync"
)

// minTokenBytes rejects an empty or guessable token: an empty one would match a missing bearer
// header.
const minTokenBytes = 16

type Options struct {
	// DirPrefix is os.MkdirTemp's pattern prefix, kept per caller so a stray temp dir is traceable
	// to its subsystem.
	DirPrefix string
	// TokenBytes is RandHex's own byte count (the Claude hooks listener and gitaskpass both use
	// 32).
	TokenBytes int
}

// Listener owns a temp directory and its unix socket, both removed by Close; it embeds net.Listener
// for callers serving their own protocol.
type Listener struct {
	net.Listener
	// Dir is the temp directory's own path — callers write a shim script or other files beside the
	// socket inside it.
	Dir      string
	SockPath string
	// Token is a fresh random hex string, TokenBytes long: a shared secret, constant-time checked
	// against every request.
	Token string

	mu     sync.Mutex // guards closed and wg.Add against Close's wg.Wait
	closed bool
	wg     sync.WaitGroup
}

// TokenFor is the per-launch bearer for id: an HMAC of id under Token. A launch's env carries only
// this, so one agent's token authenticates its own id and no other.
func (l *Listener) TokenFor(id string) string {
	mac := hmac.New(sha256.New, []byte(l.Token))
	mac.Write([]byte(id))
	return hex.EncodeToString(mac.Sum(nil))
}

// ValidFor reports whether bearer is TokenFor(id), in constant time.
func (l *Listener) ValidFor(bearer, id string) bool {
	return subtle.ConstantTimeCompare([]byte(bearer), []byte(l.TokenFor(id))) == 1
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

// Accept returning an error ends the loop: callers stop a listener only by closing it.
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

// Close stops accepting, waits for in-flight Serve handlers and removes Dir, including whatever the
// caller wrote beside the socket (shim script, generated document).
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

func RandHex(n int) (string, error) {
	buf := make([]byte, n)
	if _, err := rand.Read(buf); err != nil {
		return "", err
	}
	return hex.EncodeToString(buf), nil
}
