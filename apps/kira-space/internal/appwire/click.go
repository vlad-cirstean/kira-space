package appwire

import "github.com/kirathecat/kira-studio/internal/prompts"

// NotificationClick answers a click on a note by the data it was sent with: a prompt note reveals
// its kind, any other one is the agent notifier's.
func (w *Wired) NotificationClick(data map[string]any) {
	if data["source"] == "prompt" {
		if kind, ok := data["kind"].(string); ok {
			w.Prompts.RevealKind(prompts.Kind(kind))
		}
		return
	}
	w.AgentNotify.Click(data)
}

// RaiseWindow brings the main window forward, or opens one when none is: a click on a note this
// process did not send.
func (w *Wired) RaiseWindow() {
	if key, ok := w.Windows.MainKey(); ok {
		w.Windows.Focus(key)
		return
	}
	w.reopenWindow()
}
