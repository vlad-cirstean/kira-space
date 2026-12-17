// Package agentusage keeps the latest 5-hour and weekly agent rate-limit windows from sessions of
// harness.UsageReporter providers; newest reading wins, only numbers persist.
package agentusage

import (
	"encoding/json"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Snapshot states.
const (
	StateOK      = "ok"
	StateWaiting = "waiting"
	StateOff     = "off"
)

const emitInterval = 10 * time.Second

type Window struct {
	UsedPercent float64 `json:"usedPercent"`
	ResetsAt    int64   `json:"resetsAt"`
}

type Snapshot struct {
	State     string  `json:"state"`
	FiveHour  *Window `json:"fiveHour"`
	SevenDay  *Window `json:"sevenDay"`
	UpdatedAt int64   `json:"updatedAt"`
}

// FromSession converts a reported window: percent 0-100, reset in epoch seconds.
func FromSession(percent float64, resetsAtSeconds int64) *Window {
	return &Window{UsedPercent: clamp(percent), ResetsAt: resetsAtSeconds * 1000}
}

func clamp(p float64) float64 {
	return min(max(p, 0), 100)
}

type Deps struct {
	// Enabled reads the usage setting fresh on every call.
	Enabled func() bool
	// Path is the persisted snapshot file ("" disables persistence).
	Path string
	Now  func() time.Time
	// OnChange fires after a changed reading, at most once per 10 s.
	OnChange func()
}

type Service struct {
	deps Deps

	mu       sync.Mutex
	five     *Window
	seven    *Window
	updated  int64
	lastEmit time.Time
}

func New(deps Deps) *Service {
	if deps.Now == nil {
		deps.Now = time.Now
	}
	if deps.Enabled == nil {
		deps.Enabled = func() bool { return true }
	}
	s := &Service{deps: deps}
	s.load()
	return s
}

// newer reports whether w should replace cur: an older reset time is a stale replay, an equal one
// keeps the higher percent.
func newer(cur, w *Window) bool {
	if cur == nil || w.ResetsAt > cur.ResetsAt {
		return true
	}
	return w.ResetsAt == cur.ResetsAt && w.UsedPercent > cur.UsedPercent
}

// Ingest merges a reading: a non-nil window replaces the stored one unless it is stale.
func (s *Service) Ingest(five, seven *Window) {
	if !s.deps.Enabled() || (five == nil && seven == nil) {
		return
	}
	s.mu.Lock()
	changed := false
	if five != nil && newer(s.five, five) {
		s.five, changed = five, true
	}
	if seven != nil && newer(s.seven, seven) {
		s.seven, changed = seven, true
	}
	if !changed {
		s.mu.Unlock()
		return
	}
	now := s.deps.Now()
	s.updated = now.UnixMilli()
	s.persistLocked()
	emit := s.deps.OnChange != nil && now.Sub(s.lastEmit) >= emitInterval
	if emit {
		s.lastEmit = now
	}
	s.mu.Unlock()
	if emit {
		s.deps.OnChange()
	}
}

// Get returns the snapshot minus windows whose reset time passed, as the CLI does.
func (s *Service) Get() Snapshot {
	if !s.deps.Enabled() {
		return Snapshot{State: StateOff}
	}
	nowMs := s.deps.Now().UnixMilli()
	s.mu.Lock()
	defer s.mu.Unlock()
	snap := Snapshot{UpdatedAt: s.updated}
	if s.five != nil && s.five.ResetsAt > nowMs {
		w := *s.five
		snap.FiveHour = &w
	}
	if s.seven != nil && s.seven.ResetsAt > nowMs {
		w := *s.seven
		snap.SevenDay = &w
	}
	if snap.FiveHour == nil && snap.SevenDay == nil {
		return Snapshot{State: StateWaiting}
	}
	snap.State = StateOK
	return snap
}

type stored struct {
	FiveHour  *Window `json:"fiveHour"`
	SevenDay  *Window `json:"sevenDay"`
	UpdatedAt int64   `json:"updatedAt"`
}

func (s *Service) load() {
	if s.deps.Path == "" {
		return
	}
	raw, err := fileservice.Host().ReadFile(s.deps.Path)
	if err != nil {
		return
	}
	var st stored
	if json.Unmarshal(raw, &st) != nil {
		return
	}
	s.five, s.seven, s.updated = st.FiveHour, st.SevenDay, st.UpdatedAt
}

// persistLocked writes the numbers atomically; a failure only costs the restart carry-over.
func (s *Service) persistLocked() {
	if s.deps.Path == "" {
		return
	}
	raw, err := json.Marshal(stored{FiveHour: s.five, SevenDay: s.seven, UpdatedAt: s.updated})
	if err != nil {
		return
	}
	if err := fileservice.Host().WriteFile(s.deps.Path, raw, 0o600); err != nil {
		slog.Warn("agent usage: persist", "scope", "usage", "err", err)
	}
}
