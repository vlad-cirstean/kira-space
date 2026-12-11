package hooks

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"strings"

	"github.com/google/renameio/v2"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// maxStatusLineBytes bounds one /statusline body; a statusline payload is a few KiB.
const maxStatusLineBytes = 64 * 1024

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

type statusLineRequest struct {
	RateLimits *rateLimits `json:"rate_limits"`
}

// statusLineEntry is the settings `statusLine` object.
type statusLineEntry struct {
	Type            string `json:"type"`
	Command         string `json:"command"`
	Padding         *int   `json:"padding,omitempty"`
	RefreshInterval *int   `json:"refreshInterval,omitempty"`
}

// handleStatusLine is POST /statusline: same token and terminal checks as /hook, then a bounded
// body of which only rate_limits is kept.
func (s *Server) handleStatusLine(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		w.WriteHeader(http.StatusMethodNotAllowed)
		return
	}
	terminalID := r.Header.Get("X-Kira-Terminal")
	if terminalID == "" {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	// The token is bound to the terminal id: one agent cannot post events for another's terminal.
	if !s.ln.ValidFor(bearerToken(r), terminalID) {
		w.WriteHeader(http.StatusUnauthorized)
		return
	}

	var req statusLineRequest
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, maxStatusLineBytes)).Decode(&req); err != nil {
		var tooLarge *http.MaxBytesError
		if errors.As(err, &tooLarge) {
			w.WriteHeader(http.StatusRequestEntityTooLarge)
			return
		}
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	if s.onStatusLine != nil && req.RateLimits != nil && (req.RateLimits.FiveHour != nil || req.RateLimits.SevenDay != nil) {
		s.onStatusLine(terminalID, harness.RateLimits{FiveHour: req.RateLimits.FiveHour.window(), SevenDay: req.RateLimits.SevenDay.window()})
	}
	w.WriteHeader(http.StatusOK)
}

// wrapStatusLine is the statusLine Kira installs: a usage-feed wrapper around the user's own, nil
// for none; the extra env carries the user's command.
func (s *Server) wrapStatusLine(user *statusLineEntry) (*statusLineEntry, []string) {
	entry := &statusLineEntry{Type: "command", Command: s.quotedShim + " statusline"}
	var extra []string
	if user != nil {
		entry.Padding, entry.RefreshInterval = user.Padding, user.RefreshInterval
		if !strings.ContainsRune(user.Command, 0) {
			extra = []string{"KIRA_USER_STATUSLINE=" + user.Command}
		}
	}
	return entry, extra
}

func (s *Server) composeTerminalSettings(terminalID string, addDirs []string, statusLine bool) (string, error) {
	var entry *statusLineEntry
	if statusLine {
		entry, _ = s.wrapStatusLine(nil)
	}
	doc, err := buildHooksDocument(s.quotedShim, entry, addDirs)
	if err != nil {
		return "", err
	}
	path := filepath.Join(s.fileDir, settingsName(terminalID))
	if err := renameio.WriteFile(path, doc, 0o600); err != nil {
		return "", fmt.Errorf("claude hooks: write settings: %w", err)
	}
	return shellSingleQuote(path)
}

func settingsName(terminalID string) string {
	sum := sha256.Sum256([]byte(terminalID))
	return "settings-" + hex.EncodeToString(sum[:])[:12] + ".json"
}

// PruneSettings removes the per-terminal settings files of terminals not in keep, so a stable
// HookOptions.Dir holds files of live agents only.
func (s *Server) PruneSettings(keep []string) {
	have := make(map[string]bool, len(keep))
	for _, id := range keep {
		have[settingsName(id)] = true
	}
	files, err := filepath.Glob(filepath.Join(s.fileDir, "settings-*.json"))
	if err != nil {
		return
	}
	for _, f := range files {
		if !have[filepath.Base(f)] {
			_ = os.Remove(f)
		}
	}
}

// userStatusLine is the app-supplied statusLine of a settings document, nil unless it is a command.
func userStatusLine(raw json.RawMessage) *statusLineEntry {
	var e statusLineEntry
	if json.Unmarshal(raw, &e) != nil || e.Type != "command" || e.Command == "" {
		return nil
	}
	return &e
}
