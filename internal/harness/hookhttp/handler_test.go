package hookhttp

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/harness"
)

func TestBlockedStopIsNotDelivered(t *testing.T) {
	var delivered []harness.EventKind
	answer := "go on"
	h := Handler(Config{
		Valid:   func(string, string) bool { return true },
		MaxBody: 1 << 10,
		Decode: func(terminal string, b []byte) (harness.AgentEvent, bool, error) {
			return harness.AgentEvent{TerminalID: terminal, Event: harness.EventKind(b)}, true, nil
		},
		Encode:  func(_ harness.AgentEvent, text string) []byte { return []byte("said " + text) },
		OnEvent: func(ev harness.AgentEvent) { delivered = append(delivered, ev.Event) },
		Answer:  func(harness.AgentEvent) string { return answer },
	})
	do := func(kind string) (int, string) {
		r := httptest.NewRequest(http.MethodPost, "/hook", strings.NewReader(kind))
		r.Header.Set(HeaderTerminal, "t1")
		w := httptest.NewRecorder()
		h.ServeHTTP(w, r)
		return w.Code, w.Body.String()
	}
	if code, body := do("Stop"); code != 200 || body != "said go on" || len(delivered) != 0 {
		t.Fatalf("blocked stop: %d %q delivered %v", code, body, delivered)
	}
	answer = ""
	if code, body := do("Stop"); code != 200 || body != "" || len(delivered) != 1 {
		t.Fatalf("passing stop: %d %q delivered %v", code, body, delivered)
	}
	answer = "ctx"
	if _, body := do("PreToolUse"); body != "" || len(delivered) != 2 {
		t.Fatalf("tool start is not answerable: %q delivered %v", body, delivered)
	}
	if _, body := do("PermissionRequest"); body != "said ctx" || len(delivered) != 2 {
		t.Fatalf("allowed read: %q delivered %v", body, delivered)
	}
	answer = ""
	if code, body := do("PermissionRequest"); code != 200 || body != "" || len(delivered) != 2 {
		t.Fatalf("unanswered read: %d %q delivered %v", code, body, delivered)
	}
}
