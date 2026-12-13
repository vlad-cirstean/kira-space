// Package hooks sits in root internal/, so it cannot import apps/<app>/internal/bridge: a host's
// bridge turns Options.OnEvent into push events and errors into ipcerr.
package hooks

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"time"

	"github.com/google/renameio/v2"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/localsock"
)

const closeHTTPGraceTimeout = 5 * time.Second

// Server owns for its lifetime a 0700 temp directory, hooks.json, the shim script, a 0600 unix
// socket and the http.Server on it.
type Server struct {
	hooksPath       string
	quotedHooksPath string
	shimPath        string
	quotedShim      string
	onEvent         func(harness.AgentEvent)
	onStatusLine    func(string, harness.RateLimits)
	answer          func(harness.AgentEvent) string
	statusLine      func() bool
	curlPath        string
	// fileDir holds the shim and the generated settings: the listener temp dir, or HookOptions.Dir.
	fileDir string

	ln   *localsock.Listener
	http *http.Server
}

// A failure here is never fatal to the caller — AgentHooksService.
func New(opts harness.HookOptions) (*Server, error) {
	curlPath, err := exec.LookPath("curl")
	if err != nil {
		return nil, errors.New("curl not found; hooks cannot report")
	}

	// localsock.Listen is the security boundary: no other OS user can read the shim or token or
	// reach the socket.
	ln, err := localsock.Listen(localsock.Options{DirPrefix: "kira-agent-", TokenBytes: 32})
	if err != nil {
		return nil, fmt.Errorf("claude hooks: %w", err)
	}

	// Files a reattached agent still runs outlive this listener: opts.Dir, when set, holds them.
	fileDir := ln.Dir
	if opts.Dir != "" {
		if err := fileservice.HostPrivate().MkdirAll(opts.Dir); err != nil {
			_ = ln.Close()
			return nil, fmt.Errorf("claude hooks: %w", err)
		}
		fileDir = opts.Dir
	}
	shimPath := filepath.Join(fileDir, "hook")
	if err := renameio.WriteFile(shimPath, []byte(shimScript), 0o700); err != nil {
		_ = ln.Close()
		return nil, fmt.Errorf("claude hooks: write shim: %w", err)
	}

	quotedShim, err := shellSingleQuote(shimPath)
	if err != nil {
		_ = ln.Close()
		return nil, err
	}
	hooksDoc, err := buildHooksDocument(quotedShim, nil, nil)
	if err != nil {
		_ = ln.Close()
		return nil, err
	}
	hooksPath := filepath.Join(fileDir, "hooks.json")
	if err := renameio.WriteFile(hooksPath, hooksDoc, 0o600); err != nil {
		_ = ln.Close()
		return nil, fmt.Errorf("claude hooks: write hooks.json: %w", err)
	}
	quotedHooksPath, err := shellSingleQuote(hooksPath)
	if err != nil {
		_ = ln.Close()
		return nil, err
	}

	s := &Server{
		hooksPath: hooksPath, quotedHooksPath: quotedHooksPath, shimPath: shimPath,
		quotedShim: quotedShim, onEvent: opts.OnEvent, onStatusLine: opts.OnStatusLine, answer: opts.Answer, statusLine: opts.StatusLine,
		curlPath: curlPath, fileDir: fileDir, ln: ln,
	}
	s.http = &http.Server{
		Handler:           s.mux(),
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}
	go func() {
		if err := s.http.Serve(s.ln); err != nil && !errors.Is(err, http.ErrServerClosed) {
			_ = err // Serve's error after Close is expected; nothing to log.
		}
	}()

	return s, nil
}

func (s *Server) Status() harness.HookStatus {
	return harness.HookStatus{Running: true, SettingsPath: s.hooksPath}
}

// MCPToolTimeoutEnv lifts the CLI's 60 s limit on one MCP tool call: a tool awaiting user approval
// holds its call up to 10 minutes.
var MCPToolTimeoutEnv = "MCP_TOOL_TIMEOUT=" + strconv.FormatInt(harness.MCPCallTimeout.Milliseconds(), 10)

// The env carries KIRA_AGENT_HOOK_TOKEN in plain text, never to return from a bound method; the
// host decides which launches get hooks (agent launches only).
func (s *Server) Compose(terminalID, _, command string, addDirs []string) (string, []string) {
	env := s.Env(terminalID)
	statusLine := s.statusLine != nil && s.statusLine()
	if statusLine || len(addDirs) > 0 {
		quoted, err := s.composeTerminalSettings(terminalID, addDirs, statusLine)
		if err == nil {
			return command + " --settings " + quoted, env
		}
		slog.Warn("agent hooks: terminal settings; statusline and dirs not applied", "scope", "ade", "dirs", addDirs, "err", err)
	}
	return command + " --settings " + s.quotedHooksPath, env
}

func (s *Server) ComposeInto(terminalID, _, command, configFile string, addDirs []string) (string, []string, error) {
	raw, err := os.ReadFile(configFile)
	if err != nil {
		return "", nil, fmt.Errorf("claude hooks: read settings: %w", err)
	}
	var doc map[string]json.RawMessage
	if err := json.Unmarshal(raw, &doc); err != nil {
		return "", nil, fmt.Errorf("claude hooks: decode settings: %w", err)
	}
	userHooks := map[string][]json.RawMessage{}
	if h, ok := doc["hooks"]; ok {
		if err := json.Unmarshal(h, &userHooks); err != nil {
			return "", nil, fmt.Errorf("claude hooks: decode settings hooks: %w", err)
		}
	}
	kira, err := json.Marshal(hookMatcherEntry{Hooks: []hookCommand{{Type: "command", Command: s.quotedShim, Timeout: hookCommandTimeoutSeconds}}})
	if err != nil {
		return "", nil, fmt.Errorf("claude hooks: encode hook: %w", err)
	}
	for _, event := range hookEvents {
		userHooks[event] = append([]json.RawMessage{kira}, userHooks[event]...)
	}
	if doc["hooks"], err = json.Marshal(userHooks); err != nil {
		return "", nil, fmt.Errorf("claude hooks: encode hooks: %w", err)
	}
	if len(addDirs) > 0 {
		if doc["permissions"], err = withAdditionalDirectories(doc["permissions"], addDirs); err != nil {
			return "", nil, err
		}
	}
	env := s.Env(terminalID)
	if s.statusLine != nil && s.statusLine() {
		entry, extra := s.wrapStatusLine(userStatusLine(doc["statusLine"]))
		if doc["statusLine"], err = json.Marshal(entry); err != nil {
			return "", nil, fmt.Errorf("claude hooks: encode statusline: %w", err)
		}
		env = append(env, extra...)
	}
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return "", nil, fmt.Errorf("claude hooks: encode settings: %w", err)
	}
	if err := renameio.WriteFile(configFile, out, 0o600); err != nil {
		return "", nil, fmt.Errorf("claude hooks: write settings: %w", err)
	}
	return command, env, nil
}

// SettingsPath is the generated hooks.json's absolute path: the `--settings` flag value and the
// Settings section's "outside your project" proof.
func (s *Server) SettingsPath() string {
	return s.hooksPath
}

// Env is what a launch's shell needs: the tab id, the shim's hook socket and token (a runner
// replaces the pair with its own endpoint), the statusline pair, which always names this listener,
// and the curl the shim runs.
func (s *Server) Env(terminalID string) []string {
	return []string{
		"KIRA_TERMINAL_ID=" + terminalID,
		EnvHookSocket + "=" + s.ln.SockPath,
		EnvHookToken + "=" + s.ln.TokenFor(terminalID),
		"KIRA_AGENT_STATUSLINE_SOCKET=" + s.ln.SockPath,
		"KIRA_AGENT_STATUSLINE_TOKEN=" + s.ln.TokenFor(terminalID),
		"KIRA_AGENT_CURL=" + s.curlPath,
		MCPToolTimeoutEnv,
	}
}

// Env names a launch's hook endpoint takes from the runner relay.
const (
	EnvHookSocket = "KIRA_AGENT_HOOK_SOCKET"
	EnvHookToken  = "KIRA_AGENT_HOOK_TOKEN"
)

// Close shuts the HTTP server down with a bounded context and removes the temp directory (socket;
// shim and settings too without HookOptions.Dir).
func (s *Server) Close() error {
	ctx, cancel := context.WithTimeout(context.Background(), closeHTTPGraceTimeout)
	defer cancel()
	var err error
	if shutdownErr := s.http.Shutdown(ctx); shutdownErr != nil {
		_ = s.http.Close()
		err = shutdownErr
	}
	if rmErr := os.RemoveAll(s.ln.Dir); err == nil {
		err = rmErr
	}
	return err
}

// withAdditionalDirectories unions dirs into the settings permissions' additionalDirectories
// (existing first, no duplicates), leaving other keys.
func withAdditionalDirectories(raw json.RawMessage, dirs []string) (json.RawMessage, error) {
	perms := map[string]json.RawMessage{}
	if len(raw) > 0 {
		if err := json.Unmarshal(raw, &perms); err != nil {
			return nil, fmt.Errorf("claude hooks: decode settings permissions: %w", err)
		}
	}
	var have []string
	if cur, ok := perms["additionalDirectories"]; ok {
		if err := json.Unmarshal(cur, &have); err != nil {
			return nil, fmt.Errorf("claude hooks: decode additionalDirectories: %w", err)
		}
	}
	for _, d := range dirs {
		if !slices.Contains(have, d) {
			have = append(have, d)
		}
	}
	var err error
	if perms["additionalDirectories"], err = json.Marshal(have); err != nil {
		return nil, fmt.Errorf("claude hooks: encode additionalDirectories: %w", err)
	}
	out, err := json.Marshal(perms)
	if err != nil {
		return nil, fmt.Errorf("claude hooks: encode permissions: %w", err)
	}
	return out, nil
}
