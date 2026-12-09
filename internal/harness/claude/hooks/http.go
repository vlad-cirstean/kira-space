package hooks

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// Over this, 413 and the event is dropped; a dropped PostToolUse is tolerated, as Stop or the
// session leaving resets the reducer.
const maxHookPayloadBytes = 4 * 1024 * 1024

// maxHookMessageBytes truncates Notification's message field before it reaches HookOptions.OnEvent,
// on a rune boundary so a multi-byte character is never split.
const maxHookMessageBytes = 200

type hookRequest struct {
	HookEventName        string           `json:"hook_event_name"`
	SessionID            string           `json:"session_id"`
	Cwd                  string           `json:"cwd"`
	ToolName             string           `json:"tool_name"`
	ToolUseID            string           `json:"tool_use_id"`
	NotificationType     string           `json:"notification_type"`
	Message              string           `json:"message"`
	Source               string           `json:"source"`
	Reason               string           `json:"reason"`
	LastAssistantMessage string           `json:"last_assistant_message"`
	AgentID              string           `json:"agent_id"`
	BackgroundTasks      []backgroundTask `json:"background_tasks"`
}

// backgroundTask decodes id, type and status only. command and description can carry user text:
// never decode them.
type backgroundTask struct {
	ID     string `json:"id"`
	Type   string `json:"type"`
	Status string `json:"status"`
}

// liveBackground counts running or pending tasks. A stopping subagent still lists itself as
// running: skip its own entry.
func liveBackground(req hookRequest, kind harness.EventKind) int {
	if kind != harness.EventTurnEnd && kind != harness.EventSubagentEnd {
		return 0
	}
	n := 0
	for _, t := range req.BackgroundTasks {
		if t.Status != "running" && t.Status != "pending" {
			continue
		}
		if kind == harness.EventSubagentEnd && t.ID == req.AgentID {
			continue
		}
		n++
	}
	return n
}

var eventKinds = map[string]harness.EventKind{
	"SessionStart":     harness.EventSessionStart,
	"SessionEnd":       harness.EventSessionEnd,
	"UserPromptSubmit": harness.EventPrompt,
	"PreToolUse":       harness.EventToolStart,
	"PostToolUse":      harness.EventToolEnd,
	"Notification":     harness.EventNotification,
	"Stop":             harness.EventTurnEnd,
	"SubagentStop":     harness.EventSubagentEnd,
}

// wakeTools are the tools that arm a wake-up: a session that armed one waits, so its Stop is not
// "finished". Mirrors workbench agentActivity.ts WAKE_TOOLS.
var wakeTools = map[string]bool{"Monitor": true, "ScheduleWakeup": true}

func needsInput(req hookRequest) bool {
	switch req.NotificationType {
	case "permission_prompt", "elicitation_dialog":
		return true
	case "":
		return req.Message != ""
	}
	return false
}

func (s *Server) mux() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/hook", s.handleHook)
	mux.HandleFunc("/statusline", s.handleStatusLine)
	return mux
}

func (s *Server) handleHook(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		w.WriteHeader(http.StatusMethodNotAllowed)
		return
	}
	terminalID := r.Header.Get("X-Kira-Terminal")
	if terminalID == "" {
		// An unknown or empty X-Kira-Terminal is a 400, dropped — the listener never invents
		// a terminal to attribute an orphaned hook to.
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	// The token is bound to the terminal id: one agent cannot post events for another's terminal.
	if !s.ln.ValidFor(bearerToken(r), terminalID) {
		w.WriteHeader(http.StatusUnauthorized)
		return
	}

	raw, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxHookPayloadBytes))
	if err != nil {
		var tooLarge *http.MaxBytesError
		if errors.As(err, &tooLarge) {
			w.WriteHeader(http.StatusRequestEntityTooLarge)
			return
		}
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	ev, err := DecodeEvent(terminalID, raw)
	switch {
	case errors.Is(err, ErrUnknownEvent):
		w.WriteHeader(http.StatusOK)
	case err != nil:
		w.WriteHeader(http.StatusBadRequest)
	default:
		if s.onEvent != nil {
			s.onEvent(ev)
		}
		w.WriteHeader(http.StatusOK)
	}
}

// ErrUnknownEvent: the hook names an event Kira does not track; accepted and dropped.
var ErrUnknownEvent = errors.New("claude hooks: unknown hook event")

// DecodeEvent turns one hook body into the event for terminalID. The local HTTP listener and the
// runner relay both call it, so the event shape lives here once.
func DecodeEvent(terminalID string, body []byte) (harness.AgentEvent, error) {
	var req hookRequest
	if err := json.Unmarshal(body, &req); err != nil {
		return harness.AgentEvent{}, fmt.Errorf("claude hooks: decode hook: %w", err)
	}
	kind, known := eventKinds[req.HookEventName]
	if !known {
		return harness.AgentEvent{}, ErrUnknownEvent
	}
	return harness.AgentEvent{
		TerminalID:           terminalID,
		Event:                kind,
		SessionID:            req.SessionID,
		Cwd:                  req.Cwd,
		ToolName:             req.ToolName,
		ToolUseID:            req.ToolUseID,
		NotificationType:     req.NotificationType,
		Message:              truncateMessage(req.Message),
		Source:               req.Source,
		Reason:               req.Reason,
		LastAssistantMessage: truncateMessage(req.LastAssistantMessage),
		AgentID:              req.AgentID,
		Background:           liveBackground(req, kind),
		Wakes:                req.AgentID == "" && kind == harness.EventToolStart && wakeTools[req.ToolName],
		NeedsInput:           kind == harness.EventNotification && needsInput(req),
	}, nil
}

func bearerToken(r *http.Request) string {
	const prefix = "Bearer "
	h := r.Header.Get("Authorization")
	if !strings.HasPrefix(h, prefix) {
		return ""
	}
	return strings.TrimPrefix(h, prefix)
}

// truncateMessage bounds s to maxHookMessageBytes, backing off to the nearest earlier rune boundary
// so a multi-byte UTF-8 character is never split in half.
func truncateMessage(s string) string {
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
