package appwire

import (
	"context"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

// promptTexts is the user's prompt overrides as the block takes them.
func (w *Wired) promptTexts() door.Texts {
	revision, overrides := w.promptStore.Overrides()
	texts := door.Texts{Revision: revision, Overrides: make(map[string]string, len(overrides))}
	for id, text := range overrides {
		texts.Overrides[string(id)] = text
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
