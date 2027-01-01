package wireapp

import (
	"encoding/base64"
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// TerminalOutput returns the decoded output and exit of one session, recorded on channel since
// mark for window.
func (a *App) TerminalOutput(t testing.TB, mark int, channel, window, id string) (text string, exited bool, code int) {
	t.Helper()
	var sb strings.Builder
	for _, ev := range a.Events.Since(mark, channel) {
		var te terminal.Event
		ev.Decode(t, &te)
		if te.TerminalID != id || ev.Window != window {
			continue
		}
		if te.Data != "" {
			raw, err := base64.StdEncoding.DecodeString(te.Data)
			if err != nil {
				t.Fatalf("terminal %s data: %v", id, err)
			}
			sb.Write(raw)
		}
		if te.Exited {
			exited = true
			if te.ExitCode != nil {
				code = *te.ExitCode
			}
		}
	}
	return sb.String(), exited, code
}

// ErrorFields is the parts of a wire error a contract records.
func ErrorFields(ie *ipcerr.Error) (map[string]any, error) {
	out := map[string]any{"code": ie.Code, "message": ie.Message}
	if len(ie.Details) > 0 {
		var d any
		if err := json.Unmarshal(ie.Details, &d); err != nil {
			return nil, err
		}
		out["details"] = d
	}
	return out, nil
}
