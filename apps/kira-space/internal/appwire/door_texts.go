package appwire

import (
	"context"
	"log/slog"
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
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

// pushPromptTexts sends the block the overrides after something may have written their file. One
// lock spans snapshot and call, so an older snapshot never lands last; revisions are not compared,
// since a restored older file must win.
func (w *Wired) pushPromptTexts() {
	if w.blockIn.Texts == nil {
		return
	}
	w.textsMu.Lock()
	defer w.textsMu.Unlock()
	if _, err := w.blockIn.Texts.Changed(context.Background(), w.promptTexts()); err != nil {
		slog.Warn("send the prompt texts", "scope", "llmprompts", "err", err)
	}
}

// followPromptTexts follows hand edits of the overrides file, which no save or sync announces.
func (w *Wired) followPromptTexts(home string) {
	stop, err := configfs.WatchDir(configfs.ModuleDir(home, llmprompts.Folder), filepath.Ext(llmprompts.File), w.pushPromptTexts)
	if err != nil {
		slog.Warn("watch the prompt texts", "scope", "llmprompts", "err", err)
		return
	}
	w.stopPromptWatch = stop
	// An edit since the block's start has no event.
	w.pushPromptTexts()
}
