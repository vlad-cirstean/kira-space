package hooks

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/hookhttp"
)

// Over this, 413 and the event is dropped; a dropped PostToolUse is tolerated, as Stop or the
// session leaving resets the reducer.
const maxHookPayloadBytes = 4 * 1024 * 1024

// rateWindow is one Claude Code rate-limit window as its statusline reports it.
type rateWindow struct {
	UsedPercentage float64 `json:"used_percentage"`
	ResetsAt       int64   `json:"resets_at"`
}

// rateLimits is the only statusline payload part decoded; a window is absent when Claude Code has
// no data for it.
type rateLimits struct {
	FiveHour *rateWindow `json:"five_hour"`
	SevenDay *rateWindow `json:"seven_day"`
}

func (w *rateWindow) window() *harness.RateWindow {
	if w == nil {
		return nil
	}
	return &harness.RateWindow{UsedPercent: w.UsedPercentage, ResetsAt: w.ResetsAt}
}

// usageRequest is the body the statusline shim posts: Kira's own event name around the statusline
// payload.
type usageRequest struct {
	Statusline struct {
		RateLimits *rateLimits `json:"rate_limits"`
	} `json:"statusline"`
}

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
	Prompt               *promptRefs      `json:"prompt"`
	AgentID              string           `json:"agent_id"`
	BackgroundTasks      []backgroundTask `json:"background_tasks"`
}

// promptRefs decodes the prompt field into its delivery refs only: the user's text is never kept,
// logged or passed on.
type promptRefs struct{ refs []string }

func (p *promptRefs) UnmarshalJSON(b []byte) error {
	var text string
	if json.Unmarshal(b, &text) != nil {
		return nil // another shape never fails the whole hook
	}
	p.refs = harness.MailRefs(text)
	return nil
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
	"SessionStart":       harness.EventSessionStart,
	"SessionEnd":         harness.EventSessionEnd,
	"UserPromptSubmit":   harness.EventPrompt,
	"PreToolUse":         harness.EventToolStart,
	"PostToolUse":        harness.EventToolEnd,
	"PostToolUseFailure": harness.EventToolEnd,
	"Notification":       harness.EventNotification,
	"Stop":               harness.EventTurnEnd,
	"SubagentStop":       harness.EventSubagentEnd,
	"PermissionRequest":  harness.EventReadRequest,
}

// readInput decodes the one path a permission request reads, per tool; the rest of tool_input stays
// undecoded.
type readInput struct {
	ToolInput struct {
		FilePath string `json:"file_path"`
		Path     string `json:"path"`
	} `json:"tool_input"`
}

// readPath is the absolute path a permission request for Read or Grep names; "" for any other.
func readPath(tool string, body []byte) string {
	var in readInput
	if json.Unmarshal(body, &in) != nil {
		return ""
	}
	var p string
	switch tool {
	case "Read":
		p = in.ToolInput.FilePath
	case "Grep":
		p = in.ToolInput.Path
	}
	if !filepath.IsAbs(p) {
		return ""
	}
	return p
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
	mux.Handle("/hook", s.hookHandler())
	return mux
}

func (s *Server) hookHandler() http.Handler {
	return hookhttp.Handler(hookhttp.Config{
		Valid: s.ln.ValidFor, MaxBody: maxHookPayloadBytes, Decode: Codec{}.DecodeHook, Encode: Codec{}.EncodeAnswer,
		Answer: s.answer,
		OnEvent: func(ev harness.AgentEvent) {
			if s.onEvent != nil {
				s.onEvent(ev)
			}
		},
	})
}

// Codec is Claude's hook body codec: the local listener and the runner relay both use it, so the
// event shape lives here once.
type Codec struct{}

// EncodeAnswer is the reply that hands text to Claude: a Stop is blocked with it as the reason, so
// the agent continues; a compacted session starts with it as added context. A read request is only
// ever allowed: no updated permissions, as an added directory would also open edits.
func (Codec) EncodeAnswer(ev harness.AgentEvent, text string) []byte {
	var body any
	switch ev.Event {
	case harness.EventReadRequest:
		body = map[string]any{"hookSpecificOutput": map[string]any{
			"hookEventName": string(harness.EventReadRequest), "decision": map[string]string{"behavior": "allow"},
		}}
	case harness.EventTurnEnd:
		body = map[string]string{"decision": "block", "reason": text}
	default:
		body = map[string]any{"hookSpecificOutput": map[string]string{
			"hookEventName": string(harness.EventSessionStart), "additionalContext": text,
		}}
	}
	b, err := json.Marshal(body)
	if err != nil {
		panic(err) // plain maps of strings: cannot fail
	}
	return b
}

// DecodeHook turns one hook body into the event for terminalID; ok is false for an event Kira does
// not track.
func (Codec) DecodeHook(terminalID string, body []byte) (harness.AgentEvent, bool, error) {
	ev, err := DecodeEvent(terminalID, body)
	if errors.Is(err, ErrUnknownEvent) {
		return harness.AgentEvent{}, false, nil
	}
	return ev, err == nil, err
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
	if req.HookEventName == string(harness.EventUsage) {
		var u usageRequest
		if err := json.Unmarshal(body, &u); err != nil {
			return harness.AgentEvent{}, fmt.Errorf("claude hooks: decode usage: %w", err)
		}
		rl := u.Statusline.RateLimits
		if rl == nil || (rl.FiveHour == nil && rl.SevenDay == nil) {
			return harness.AgentEvent{}, ErrUnknownEvent
		}
		return harness.AgentEvent{
			TerminalID: terminalID,
			Event:      harness.EventUsage,
			Usage:      &harness.RateLimits{FiveHour: rl.FiveHour.window(), SevenDay: rl.SevenDay.window()},
		}, nil
	}
	kind, known := eventKinds[req.HookEventName]
	if !known {
		return harness.AgentEvent{}, ErrUnknownEvent
	}
	var path string
	if kind == harness.EventReadRequest {
		if path = readPath(req.ToolName, body); path == "" {
			return harness.AgentEvent{}, ErrUnknownEvent
		}
	}
	var mailRefs []string
	seen := kind == harness.EventPrompt && req.Prompt != nil
	if seen {
		mailRefs = req.Prompt.refs
	}
	// The reply is trimmed before the cut, so WasCut still holds after the tracker trims.
	return harness.AgentEvent{
		PromptSeen:           seen,
		MailRefs:             mailRefs,
		ReadPath:             path,
		TerminalID:           terminalID,
		Event:                kind,
		SessionID:            req.SessionID,
		Cwd:                  req.Cwd,
		ToolName:             req.ToolName,
		ToolUseID:            req.ToolUseID,
		NotificationType:     req.NotificationType,
		Message:              harness.TruncateMessage(req.Message),
		Source:               req.Source,
		Reason:               req.Reason,
		LastAssistantMessage: harness.TruncateTo(strings.TrimSpace(req.LastAssistantMessage), harness.MaxReplyBytes),
		AgentID:              req.AgentID,
		Background:           liveBackground(req, kind),
		Wakes:                req.AgentID == "" && kind == harness.EventToolStart && wakeTools[req.ToolName],
		NeedsInput:           kind == harness.EventNotification && needsInput(req),
	}, nil
}
