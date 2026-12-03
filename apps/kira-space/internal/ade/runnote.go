package ade

import (
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// The note an ADE run shows while an MCP call waits on the user.

// runWait counts a run's calls waiting on the user; prev is the note before the first hold.
type runWait struct {
	prev, set string
	n         int
}

type runNotes struct {
	mu    sync.Mutex
	holds map[string]*runWait
}

// holdRunNote shows note while any call waits; false for a non-ADE run.
func (b *TaskBoard) holdRunNote(runID, note string) bool {
	if runID == "" {
		return false
	}
	q := &b.runNotes
	q.mu.Lock()
	defer q.mu.Unlock()
	if w := q.holds[runID]; w != nil {
		w.n++
		return true
	}
	prev, ok := b.setRunNote(runID, note)
	if !ok {
		return false
	}
	if q.holds == nil {
		q.holds = map[string]*runWait{}
	}
	q.holds[runID] = &runWait{prev: prev, set: note, n: 1}
	return true
}

// releaseRunNote restores the note when the last waiting call ends.
func (b *TaskBoard) releaseRunNote(taskID, runID string) {
	q := &b.runNotes
	q.mu.Lock()
	defer q.mu.Unlock()
	w := q.holds[runID]
	if w == nil {
		return
	}
	if w.n--; w.n > 0 {
		return
	}
	delete(q.holds, runID)
	b.restoreRunNote(taskID, runID, w.set, w.prev)
}

// setRunNote sets an ADE run's note and returns the old one.
func (b *TaskBoard) setRunNote(runID, note string) (prev string, ok bool) {
	if runID == "" {
		return "", false
	}
	run, err := b.deps.Tasks.GetRun(runID)
	if err != nil {
		return "", false
	}
	updated, err := b.deps.Tasks.UpdateRun(runID, model.AdeRunPatch{Note: &note})
	if err != nil {
		slog.Warn("ade: run note", "scope", "ade", "run", runID, "err", err)
		return "", false
	}
	b.emitRuns(updated)
	return run.Note, true
}

// restoreRunNote restores the pre-request note only while the run still shows the hold's note.
func (b *TaskBoard) restoreRunNote(taskID, runID, set, note string) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	run, err := b.deps.Tasks.GetRun(runID)
	if err != nil || run.State != model.AdeRunRunning || run.Note != set {
		return
	}
	updated, err := b.deps.Tasks.UpdateRun(runID, model.AdeRunPatch{Note: &note})
	if err != nil {
		slog.Warn("ade: run note", "scope", "ade", "run", runID, "err", err)
		return
	}
	b.emitRuns(updated)
}
