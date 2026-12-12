package ade

import (
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// stopgate.go: the text a session's hooks answer with, the Tracker's OnStop and OnCompact targets.

// OnCompact is Tracker.OnCompact's target: the task folder and the live steps, for any session of
// a task that has a folder. "" for a session with none.
func (b *TaskBoard) OnCompact(recordID string) string {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.TaskID == "" {
		return ""
	}
	dir, err := b.filesDir(rec.TaskID)
	if err != nil || dir == "" {
		return ""
	}
	return llmprompts.SpaceCompactReminder.Text(b.prompts(), llmprompts.ReminderVars{Folder: dir, Steps: b.stepsBlock(rec.TaskID)})
}
