package harness

import (
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"strings"
	"sync"
	"unicode/utf8"
)

// HookHost is a provider with a session-event listener for interactive sessions; without it a
// provider reports no activity.
type HookHost interface {
	StartHooks(o HookOptions) (HookListener, error)
}

type HookOptions struct {
	// OnEvent runs once per accepted event through Hooks on a per-terminal lane, in arrival order,
	// never after Hooks.Stop returns (the hub guarantees that).
	OnEvent func(AgentEvent)
	// OnUsage gets a usage reading (EventUsage) instead of OnEvent.
	OnUsage    func(terminalID string, rl RateLimits)
	StatusLine func() bool
	// Answer runs synchronously for an Answerable event; non-empty text goes back to the agent
	// through the provider's codec. nil or "" answers nothing.
	Answer func(AgentEvent) string
	// Dir, when set, holds a provider's generated files that running agents execute or read (the
	// hook shim, its settings), under Dir/<provider id>, so they outlive the desktop. "" keeps them
	// in the listener's temp dir, removed at Close.
	Dir string
}

// SettingsPruner is a HookListener that keeps generated per-terminal files in HookOptions.Dir.
type SettingsPruner interface {
	PruneSettings(keep []string)
}

// HookCodec is a provider whose hook bodies the desktop decodes itself, so a runner can relay them,
// and whose answers it encodes. Only such a provider runs its terminals on a runner. ok false: an
// event not tracked.
type HookCodec interface {
	DecodeHook(terminalID string, body []byte) (ev AgentEvent, ok bool, err error)
	// EncodeAnswer is the reply body that hands text to the agent for ev, an Answerable event.
	EncodeAnswer(ev AgentEvent, text string) []byte
}

type HookListener interface {
	// The env can carry a secret: never return it from a bound method. addDirs are extra dirs
	// granted through the settings the listener composes.
	Compose(terminalID, cwd, command string, addDirs []string) (string, []string)
	Status() HookStatus
	Close() error
}

// ConfigMerger is a HookListener that can extend a provider config file Kira already wrote, instead
// of adding a second settings source.
type ConfigMerger interface {
	// ComposeInto adds Kira's hooks to configFile in place and returns command unchanged with the
	// launch env; a failure fails the launch.
	ComposeInto(terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error)
}

type HookStatus struct {
	Running      bool
	SettingsPath string
}

// EventKind is a session event's neutral kind; the values are the wire strings the bridge and
// frontend read.
type EventKind string

const (
	EventSessionStart EventKind = "SessionStart"
	EventSessionEnd   EventKind = "SessionEnd"
	EventPrompt       EventKind = "UserPromptSubmit"
	EventToolStart    EventKind = "PreToolUse"
	EventToolEnd      EventKind = "PostToolUse"
	EventNotification EventKind = "Notification"
	EventTurnEnd      EventKind = "Stop"
	EventSubagentEnd  EventKind = "SubagentStop"
	// EventReadRequest is a provider asking before it reads ReadPath. It ends at Answer: never
	// delivered, stored or logged.
	EventReadRequest EventKind = "PermissionRequest"
	// EventUsage is Kira's own name, never a provider hook name: the status line shim carries a
	// rate-limit reading through the hook endpoint.
	EventUsage EventKind = "KiraUsage"
)

// AgentEvent is one session event: TerminalID from the launch, the rest from the agent's payload.
type AgentEvent struct {
	TerminalID           string    `json:"terminalId"`
	Event                EventKind `json:"event"`
	SessionID            string    `json:"sessionId"`
	Cwd                  string    `json:"cwd"`
	ToolName             string    `json:"toolName"`
	ToolUseID            string    `json:"toolUseId"`
	NotificationType     string    `json:"notificationType"`
	Message              string    `json:"message"`
	Source               string    `json:"source"`
	Reason               string    `json:"reason"`
	LastAssistantMessage string    `json:"lastAssistantMessage"`
	// PromptSeen reports that a prompt event's payload held the prompt; MailRefs are the delivery
	// refs found in it. The prompt text itself is never kept.
	PromptSeen bool     `json:"-"`
	MailRefs   []string `json:"-"`
	// AgentID is set when a subagent fired the event; "" for the main session.
	AgentID string `json:"agentId"`
	// Background is the live background task count after a Stop or SubagentStop, else 0.
	Background int `json:"background"`
	// Wakes: a tool start that arms a self-wake, so the next turn end is not "finished".
	Wakes      bool `json:"-"`
	NeedsInput bool `json:"-"`
	// Usage is the reading of an EventUsage.
	Usage *RateLimits `json:"-"`
	// ReadPath is the absolute path an EventReadRequest asks about.
	ReadPath string `json:"-"`
}

// IsShellTool reports whether a hook's tool name is the agent's shell: Claude `Bash`, OpenCode
// `bash`.
func IsShellTool(name string) bool { return strings.EqualFold(name, "bash") }

// Answerable reports whether the agent can take something back from ev: a main-session turn end (it
// continues instead of stopping), the start of a new, cleared or compacted session (the text joins
// its context and starts no turn; a resumed session keeps what it was told), or a read request (the
// answer allows that one call).
func Answerable(ev AgentEvent) bool {
	switch ev.Event {
	case EventTurnEnd:
		return ev.AgentID == ""
	case EventSessionStart:
		return ev.Source == "compact" || ev.Source == "startup" || ev.Source == "clear"
	case EventReadRequest:
		return true
	}
	return false
}

// Hooks runs one listener per registered HookHost provider and routes a launch to its listener.
type Hooks struct {
	reg  *Registry
	opts HookOptions

	mu        sync.Mutex
	listeners map[string]HookListener
	q         *eventQueue
}

func NewHooks(reg *Registry, opts HookOptions) *Hooks {
	return &Hooks{reg: reg, opts: opts, listeners: map[string]HookListener{}}
}

// Start starts every host not running; one failing does not stop the others, failures return joined
// and that provider's sessions report no activity.
func (h *Hooks) Start() error {
	h.mu.Lock()
	defer h.mu.Unlock()
	var errs []error
	if h.q == nil && h.opts.OnEvent != nil {
		h.q = newEventQueue(h.opts.OnEvent)
	}
	for _, id := range h.reg.IDs() {
		p, _ := h.reg.Get(id)
		host, ok := p.(HookHost)
		if !ok || h.listeners[id] != nil {
			continue
		}
		opts := h.queued()
		if opts.Dir != "" {
			opts.Dir = filepath.Join(opts.Dir, id)
		}
		l, err := host.StartHooks(opts)
		if err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", id, err))
			continue
		}
		h.listeners[id] = l
	}
	return errors.Join(errs...)
}

// queued returns the options handed to listeners: OnEvent routes through accept; caller holds h.mu.
// The lane queue is captured, so a handler running during Stop never takes h.mu.
func (h *Hooks) queued() HookOptions {
	opts := h.opts
	opts.OnUsage = nil
	q := h.q
	opts.OnEvent = func(ev AgentEvent) { h.accept(q, ev) }
	return opts
}

// accept routes one event: a usage reading goes to OnUsage, anything else to the per-terminal
// lanes.
func (h *Hooks) accept(q *eventQueue, ev AgentEvent) {
	if ev.Event == EventUsage {
		if ev.Usage != nil && h.opts.OnUsage != nil {
			h.opts.OnUsage(ev.TerminalID, *ev.Usage)
		}
		return
	}
	if q != nil {
		q.enqueue(ev)
	}
}

// PruneSettings drops the per-terminal files of every terminal not in keep from the stable dir.
func (h *Hooks) PruneSettings(keep []string) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, l := range h.listeners {
		if p, ok := l.(SettingsPruner); ok {
			p.PruneSettings(keep)
		}
	}
}

// Deliver feeds an event that did not arrive at a listener (a runner relayed it) into the same
// per-terminal lane; dropped once Stop ran.
func (h *Hooks) Deliver(ev AgentEvent) {
	h.mu.Lock()
	q := h.q
	h.mu.Unlock()
	if q == nil {
		return
	}
	h.accept(q, ev)
}

// Flush returns once every accepted event is handled; tests use it as a sync point.
func (h *Hooks) Flush() {
	h.mu.Lock()
	q := h.q
	h.mu.Unlock()
	if q != nil {
		q.barrierAll()
	}
}

// Stop closes every listener, then drains the terminal lanes; listeners close first since their
// shutdown waits for handlers that may still enqueue.
func (h *Hooks) Stop() error {
	h.mu.Lock()
	defer h.mu.Unlock()
	var errs []error
	for id, l := range h.listeners {
		if err := l.Close(); err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", id, err))
		}
		delete(h.listeners, id)
	}
	if h.q != nil {
		h.q.close()
		h.q = nil
	}
	return errors.Join(errs...)
}

// Hooks go into configFile via a ConfigMerger, else a listener settings flag; addDirs ride it,
// ungranted without a listener, since a command-line grant brings back the trust dialog.
func (h *Hooks) Compose(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error) {
	h.mu.Lock()
	l := h.listeners[provider]
	h.mu.Unlock()
	if l == nil {
		if len(addDirs) > 0 {
			slog.Warn("agent hooks: dirs not granted", "scope", "ade", "provider", provider, "dirs", addDirs)
		}
		return command, nil, nil
	}
	if m, ok := l.(ConfigMerger); ok && configFile != "" {
		return m.ComposeInto(terminalID, cwd, command, configFile, addDirs)
	}
	composed, env := l.Compose(terminalID, cwd, command, addDirs)
	return composed, env, nil
}

// Status is the provider's listener state; zero while stopped or hookless.
func (h *Hooks) Status(provider string) HookStatus {
	h.mu.Lock()
	l := h.listeners[provider]
	h.mu.Unlock()
	if l == nil {
		return HookStatus{}
	}
	return l.Status()
}

type UsageReporter interface {
	UsageWindows() bool
}

// ReportsUsage reports whether p feeds usage limits.
func ReportsUsage(p Provider) bool {
	u, ok := p.(UsageReporter)
	return ok && u.UsageWindows()
}

// MaxHookMessageBytes bounds an agent message a hook event carries.
const MaxHookMessageBytes = 200

// MaxReplyBytes bounds the reply a Stop hook keeps for reading in full.
const MaxReplyBytes = 32 << 10

const ellipsis = "…"

// TruncateMessage bounds s to MaxHookMessageBytes, as TruncateTo does.
func TruncateMessage(s string) string { return TruncateTo(s, MaxHookMessageBytes) }

// TruncateTo bounds s to limit bytes, ending a cut text with "…", on the nearest earlier rune
// boundary so a multi-byte UTF-8 character is never split in half.
func TruncateTo(s string, limit int) string {
	if len(s) <= limit {
		return s
	}
	b := s[:limit-len(ellipsis)]
	for len(b) > 0 {
		r, size := utf8.DecodeLastRuneInString(b)
		if r != utf8.RuneError || size != 1 {
			break
		}
		b = b[:len(b)-size]
	}
	return b + ellipsis
}

// KeepEnd bounds s to limit bytes keeping its end, on a rune boundary, and returns how many bytes
// were dropped from the start.
func KeepEnd(s string, limit int) (string, int) {
	if len(s) <= limit {
		return s, 0
	}
	from := len(s) - limit
	for from < len(s) && !utf8.RuneStart(s[from]) {
		from++
	}
	return s[from:], from
}

// WasCut reports whether TruncateTo(_, limit) cut s: it ends in "…" within one rune of limit.
func WasCut(s string, limit int) bool {
	return len(s) > limit-utf8.UTFMax && strings.HasSuffix(s, ellipsis)
}
