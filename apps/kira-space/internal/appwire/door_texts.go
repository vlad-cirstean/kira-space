package appwire

import (
	"context"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

// promptTexts is the user's prompt overrides as the block takes them.
func (w *Wired) promptTexts() door.Texts {
	snap := w.promptStore.Snapshot()
	texts := door.Texts{Revision: snap.Revision, Overrides: map[string]string{}}
	for id, st := range snap.States {
		if st.Overridden && st.Invalid == "" {
			texts.Overrides[string(id)] = st.Text
		}
	}
	return texts
}

// pushPromptTexts sends the block the overrides after something may have written their file.
func (w *Wired) pushPromptTexts() {
	if w.blockIn.Texts == nil {
		return
	}
	if _, err := w.blockIn.Texts.Changed(context.Background(), w.promptTexts()); err != nil {
		slog.Warn("send the prompt texts", "scope", "llmprompts", "err", err)
	}
}
