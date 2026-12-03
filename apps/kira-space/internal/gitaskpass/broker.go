package gitaskpass

import (
	"bufio"
	"context"
	"crypto/subtle"
	"encoding/json"
	"fmt"
	"net"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/localsock"
)

// DefaultTimeout bounds one credential wait: long enough for a passphrase, short enough that a
// broker bug never hangs a remote op.
const DefaultTimeout = 120 * time.Second

// Options configures a Broker; HelperCommand is the test seam, defaulting to {os.Executable(),
// "askpass"}.
type Options struct {
	Timeout time.Duration
	// HelperCommand is the shim's fixed argv before git's prompt argument; empty selects this
	// binary plus "askpass".
	HelperCommand []string
}

type opEntry struct {
	ctx      context.Context
	prompter Prompter
}

// Broker owns the shim file, the private socket and every in-flight op's registration; one per
// process.
type Broker struct {
	shimPath            string
	timeout             time.Duration
	inheritedGitAskpass string

	ln *localsock.Listener

	mu  sync.Mutex
	ops map[string]*opEntry
}

// New builds the temp directory, shim and socket and starts accepting; a nil *Broker runs remote
// ops without interposition.
func New(opts Options) (*Broker, error) {
	timeout := opts.Timeout
	if timeout <= 0 {
		timeout = DefaultTimeout
	}

	helperCommand := opts.HelperCommand
	if len(helperCommand) == 0 {
		exe, err := os.Executable()
		if err != nil {
			return nil, fmt.Errorf("gitaskpass: resolve executable: %w", err)
		}
		helperCommand = []string{exe, "askpass"}
	}
	shimBody, err := buildShim(helperCommand)
	if err != nil {
		return nil, err
	}

	// localsock.Listen is the Claude hooks listener's precedent (the security boundary): no other
	// OS user can read the shim or reach the socket.
	ln, err := localsock.Listen(localsock.Options{DirPrefix: "kira-askpass-", TokenBytes: 32})
	if err != nil {
		return nil, fmt.Errorf("gitaskpass: %w", err)
	}

	shimPath := filepath.Join(ln.Dir, "shim")
	if err := fileservice.Host().WriteFile(shimPath, []byte(shimBody), 0o700); err != nil {
		_ = ln.Close()
		return nil, fmt.Errorf("gitaskpass: write shim: %w", err)
	}

	b := &Broker{
		shimPath: shimPath, timeout: timeout,
		inheritedGitAskpass: os.Getenv("GIT_ASKPASS"),
		ln:                  ln, ops: make(map[string]*opEntry),
	}
	go b.ln.Serve(b.handleConn)
	return b, nil
}

// buildShim renders the shim script: one `exec` of helperCommand's argv, each element
// single-quoted, then "$1" (git's prompt, never attacker-controlled).
func buildShim(helperCommand []string) (string, error) {
	var b strings.Builder
	b.WriteString("#!/bin/sh\nexec")
	for _, arg := range helperCommand {
		b.WriteString(" ")
		b.WriteString(shellQuoteSingle(arg))
	}
	b.WriteString(` "$1"` + "\n")
	return b.String(), nil
}

// shellQuoteSingle wraps s in single quotes, escaping an embedded quote as '\” (POSIX); no other
// character, a newline included, needs refusing.
func shellQuoteSingle(s string) string {
	return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'"
}

// Env returns the constant env every remote-op spawn needs: GIT_ASKPASS and SSH_ASKPASS at the
// shim, SSH_ASKPASS_REQUIRE=force (OpenSSH >= 8.4), the socket and token.
func (b *Broker) Env() []string {
	return []string{
		"GIT_ASKPASS=" + b.shimPath,
		"SSH_ASKPASS=" + b.shimPath,
		"SSH_ASKPASS_REQUIRE=force",
		"KIRA_ASKPASS_SOCK=" + b.ln.SockPath,
		"KIRA_ASKPASS_TOKEN=" + b.ln.Token,
	}
}

// ShouldInterpose reports whether the shim overrides coreAskPass for one spawn: never a user's
// core.askPass or inherited GIT_ASKPASS.
func (b *Broker) ShouldInterpose(coreAskPass string) bool {
	return ShouldInterpose(coreAskPass, b.inheritedGitAskpass)
}

// WithOp registers prompter under a fresh op id, runs fn with its env and unregisters on every
// exit; ctx bounds every prompt.
func (b *Broker) WithOp(ctx context.Context, prompter Prompter, fn func(opEnv []string) error) error {
	opID, err := localsock.RandHex(16)
	if err != nil {
		return err
	}
	b.mu.Lock()
	b.ops[opID] = &opEntry{ctx: ctx, prompter: prompter}
	b.mu.Unlock()
	defer func() {
		b.mu.Lock()
		delete(b.ops, opID)
		b.mu.Unlock()
	}()

	opEnv := []string{
		"KIRA_ASKPASS_OPID=" + opID,
		"KIRA_ASKPASS_TIMEOUT_MS=" + strconv.FormatInt(b.timeout.Milliseconds(), 10),
	}
	return fn(opEnv)
}

// Close stops accepting, waits for in-flight connections and removes the broker's temp directory.
func (b *Broker) Close() error {
	return b.ln.Close()
}

// handleConn answers one request, bounded by b.timeout plus a small grace so a slow helper never
// races the close.
func (b *Broker) handleConn(conn net.Conn) {
	defer conn.Close()
	_ = conn.SetDeadline(time.Now().Add(b.timeout + 5*time.Second))

	line, err := bufio.NewReader(conn).ReadString('\n')
	if err != nil {
		return
	}
	var req socketRequest
	if err := json.Unmarshal([]byte(line), &req); err != nil {
		writeResponse(conn, socketResponse{OK: false})
		return
	}

	if subtle.ConstantTimeCompare([]byte(req.Token), []byte(b.ln.Token)) != 1 {
		writeResponse(conn, socketResponse{OK: false})
		return
	}

	b.mu.Lock()
	entry, ok := b.ops[req.OpID]
	b.mu.Unlock()
	if !ok {
		writeResponse(conn, socketResponse{OK: false})
		return
	}

	askCtx, cancel := context.WithTimeout(entry.ctx, b.timeout)
	defer cancel()
	answer, answered := entry.prompter.Ask(askCtx, Request{
		Prompt: req.Prompt, Masked: !req.Confirm && DeriveMasked(req.Prompt), Confirm: req.Confirm,
	})
	if !answered {
		writeResponse(conn, socketResponse{OK: false})
		return
	}
	writeResponse(conn, socketResponse{OK: true, Answer: answer})
}

func writeResponse(conn net.Conn, resp socketResponse) {
	b, err := json.Marshal(resp)
	if err != nil {
		return
	}
	b = append(b, '\n')
	_, _ = conn.Write(b)
}
