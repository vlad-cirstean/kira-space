package hooks

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/hookhttp"
)

// Over this, 413 and the event is dropped; a dropped PostToolUse is tolerated, as Stop or the
// session leaving resets the reducer.
const maxHookPayloadBytes = 4 * 1024 * 1024

// maxHookMessageBytes truncates Notification's message field before it reaches HookOptions.OnEvent,
// on a rune boundary so a multi-byte character is never split; a cut text ends with "…".
const maxHookMessageBytes = 200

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
	"SessionStart":       harness.EventSessionStart,
	"SessionEnd":         harness.EventSessionEnd,
	"UserPromptSubmit":   harness.EventPrompt,
	"PreToolUse":         harness.EventToolStart,
	"PostToolUse":        harness.EventToolEnd,
	"PostToolUseFailure": harness.EventToolEnd,
	"Notification":       harness.EventNotification,
	"Stop":               harness.EventTurnEnd,
	"SubagentStop":       harness.EventSubagentEnd,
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
// the agent continues; a compacted session starts with it as added context.
func (Codec) EncodeAnswer(ev harness.AgentEvent, text string) []byte {
	var body any
	if ev.Event == harness.EventTurnEnd {
		body = map[string]string{"decision": "block", "reason": text}
	} else {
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

// truncateMessage bounds s to maxHookMessageBytes, ending a cut text with "…", on the nearest
// earlier rune boundary so a multi-byte UTF-8 character is never split in half.
func truncateMessage(s string) string {
	if len(s) <= maxHookMessageBytes {
		return s
	}
	const ellipsis = "…"
	b := s[:maxHookMessageBytes-len(ellipsis)]
	for len(b) > 0 {
		r, size := utf8.DecodeLastRuneInString(b)
		if r != utf8.RuneError || size != 1 {
			break
		}
		b = b[:len(b)-size]
	}
	return b + ellipsis
}
