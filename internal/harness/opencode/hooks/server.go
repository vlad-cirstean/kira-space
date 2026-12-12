// Package hooks is the OpenCode session-event listener: an HTTP-over-unix-socket server that a Kira
// plugin loaded through opencode's config reports into.
package hooks

import (
	"context"
	_ "embed"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"time"
	"unicode/utf8"

	"github.com/google/renameio/v2"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/hookhttp"
	"github.com/kirathecat/kira-studio/internal/localsock"
)

//go:embed plugin.js
var pluginJS []byte

const (
	closeHTTPGraceTimeout = 5 * time.Second
	maxHookPayloadBytes   = 64 * 1024
	maxHookMessageBytes   = 200
)

// hookEvents maps the plugin's event type to the neutral kind (U12, UNVERIFIED); a type not listed
// is dropped.
var hookEvents = map[string]harness.EventKind{
	"session.created":     harness.EventSessionStart,
	"session.compacting":  harness.EventSessionStart,
	"session.idle":        harness.EventTurnEnd,
	"session.deleted":     harness.EventSessionEnd,
	"tool.execute.before": harness.EventToolStart,
	"tool.execute.after":  harness.EventToolEnd,
	"permission.updated":  harness.EventNotification,
	"message.updated":     harness.EventPrompt,
}

type hookRequest struct {
	Type      string `json:"type"`
	SessionID string `json:"sessionID"`
	Tool      string `json:"tool"`
	Message   string `json:"message"`
}

// Server owns a 0700 temp dir with the plugin and 0600 socket and the http.Server; Wakes is never
// set: OpenCode has no self-wake tool.
type Server struct {
	dir        string
	pluginPath string
	ln         *localsock.Listener
	http       *http.Server
}

// New writes the plugin and the config dir's opencode.json loading it, binds the socket and starts
// serving.
func New(opts harness.HookOptions) (*Server, error) {
	ln, err := localsock.Listen(localsock.Options{DirPrefix: "kira-agent-", TokenBytes: 32})
	if err != nil {
		return nil, fmt.Errorf("opencode hooks: %w", err)
	}
	pluginPath := filepath.Join(ln.Dir, "plugin.js")
	if err := renameio.WriteFile(pluginPath, pluginJS, 0o600); err != nil {
		_ = ln.Close()
		return nil, fmt.Errorf("opencode hooks: write plugin: %w", err)
	}
	cfg, _ := json.Marshal(map[string]any{"plugin": []string{"file://" + pluginPath}})
	if err := renameio.WriteFile(filepath.Join(ln.Dir, "opencode.json"), cfg, 0o600); err != nil {
		_ = ln.Close()
		return nil, fmt.Errorf("opencode hooks: write config: %w", err)
	}
	s := &Server{dir: ln.Dir, pluginPath: pluginPath, ln: ln}
	mux := http.NewServeMux()
	mux.Handle("/hook", hookhttp.Handler(hookhttp.Config{
		Valid: ln.ValidFor, MaxBody: maxHookPayloadBytes, Decode: Codec{}.DecodeHook, Encode: Codec{}.EncodeAnswer,
		OnEvent: opts.OnEvent, Answer: opts.Answer,
	}))
	s.http = &http.Server{Handler: mux, ReadHeaderTimeout: 10 * time.Second, IdleTimeout: 120 * time.Second}
	go func() { _ = s.http.Serve(s.ln) }()
	return s, nil
}

func (s *Server) Status() harness.HookStatus {
	return harness.HookStatus{Running: true, SettingsPath: s.pluginPath}
}

// The env carries the token: never return it from a bound method. opencode grants extra dirs in its
// own config, so addDirs is ignored.
func (s *Server) Compose(terminalID, _, command string, _ []string) (string, []string) {
	return command, []string{
		"KIRA_TERMINAL_ID=" + terminalID,
		"KIRA_AGENT_HOOK_SOCKET=" + s.ln.SockPath,
		"KIRA_AGENT_HOOK_TOKEN=" + s.ln.TokenFor(terminalID),
		"OPENCODE_CONFIG_DIR=" + s.dir,
	}
}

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

// Codec is OpenCode's hook body codec; a type not in hookEvents is not tracked.
type Codec struct{}

// EncodeAnswer is the reply the plugin reads: text to hand the agent, as a prompt after a turn
// end or as compaction context.
func (Codec) EncodeAnswer(_ harness.AgentEvent, text string) []byte {
	b, err := json.Marshal(map[string]string{"text": text})
	if err != nil {
		panic(err) // plain map of strings: cannot fail
	}
	return b
}

func (Codec) DecodeHook(terminalID string, body []byte) (harness.AgentEvent, bool, error) {
	var req hookRequest
	if err := json.Unmarshal(body, &req); err != nil {
		return harness.AgentEvent{}, false, fmt.Errorf("opencode hooks: decode hook: %w", err)
	}
	kind, known := hookEvents[req.Type]
	if !known {
		return harness.AgentEvent{}, false, nil
	}
	source := ""
	if req.Type == "session.compacting" {
		source = "compact"
	}
	return harness.AgentEvent{Source: source,
		TerminalID: terminalID, Event: kind, SessionID: req.SessionID, ToolName: req.Tool,
		Message: truncate(req.Message), NeedsInput: kind == harness.EventNotification,
	}, true, nil
}

func truncate(s string) string {
	if len(s) <= maxHookMessageBytes {
		return s
	}
	b := s[:maxHookMessageBytes]
	for len(b) > 0 {
		r, size := utf8.DecodeLastRuneInString(b)
		if r != utf8.RuneError || size != 1 {
			break
		}
		b = b[:len(b)-size]
	}
	return b
}
