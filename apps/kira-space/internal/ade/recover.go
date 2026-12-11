package ade

import (
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
)

const appName = "Space"

var restartOutcome = model.AdeRunOutcome{Outcome: runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndRestart, App: appName})}

// Recover settles the last process life's leftovers: running runs become stuck, setups failed,
// sessions stopped; cut runs become the restore offer. keep lists session ids whose agents survived
// on the runner: they stay running, as do the runs ReattachRuns adopted, which Recover then
// follows.
func (b *TaskBoard) Recover(keep ...string) error {
	now := b.deps.Now().UnixMilli()
	adoptedRuns, adoptedSessions := b.adopted.ids()
	keep = append(slices.Clone(keep), adoptedSessions...)
	runs, err := b.deps.Tasks.RecoverRunning(now, restartOutcome, adoptedRuns...)
	if err != nil {
		return fmt.Errorf("ade: recover: %w", err)
	}
	failed, err := b.deps.Tasks.FailRunningSetups(now, restartOutcome.Reason, b.adopted.setupBranchIDs()...)
	if err != nil {
		return fmt.Errorf("ade: recover: %w", err)
	}
	for _, sb := range failed {
		line := []repos.AdeLogChunk{{At: now, Stream: logEvent, Text: restartOutcome.Reason}}
		if _, err := b.deps.Logs.Append(repos.AdeLogSetup, sb.ID, line); err != nil {
			slog.Warn("ade: recover: setup log", "scope", "ade", "branch", sb.ID, "err", err)
		}
		b.setPendingNote(sb.ID, noteSetupFailed)
	}
	if err := b.deps.Sessions.StopAllTaskRunning(now, keep...); err != nil {
		return fmt.Errorf("ade: recover: %w", err)
	}
	b.fillRestoreOffer(runs)
	if b.deps.AgentDir != "" {
		stale, _ := fileservice.Host().Glob(filepath.Join(b.deps.AgentDir, "*.mcp.json"))
		kept := b.keptTaskConfigs(keep)
		for _, f := range stale {
			if followed(filepath.Base(f), adoptedRuns) || slices.ContainsFunc(kept, func(p string) bool { return strings.HasPrefix(filepath.Base(f), p) }) {
				continue // a surviving agent may still read its config
			}
			if err := fileservice.Host().Remove(f); err != nil && !os.IsNotExist(err) {
				slog.Warn("ade: recover: remove mcp config", "scope", "ade", "file", f, "err", err)
			}
		}
	}
	for _, r := range runs {
		if r.Purpose == model.AdeRunPurposeRebase {
			b.recoveredRebases = append(b.recoveredRebases, r)
		}
	}
	b.syncLiveStatuses()
	b.emitRuns(runs...)
	b.notifySessions()
	b.notifyBoard()
	b.startAdopted()
	return nil
}

// keptTaskConfigs are the file name prefixes of the task-scoped MCP configs of kept sessions: a
// reattached TUI session reloads its config on a /mcp reconnect.
func (b *TaskBoard) keptTaskConfigs(sessionIDs []string) []string {
	var prefixes []string
	for _, id := range sessionIDs {
		rec, err := b.deps.Sessions.Get(id)
		if err != nil || rec == nil || rec.TaskID == "" || rec.Mode != model.AdeSessionModeTUI {
			continue
		}
		prefixes = append(prefixes, "task-"+rec.TaskID+"-")
	}
	return prefixes
}

// followed says a run-scoped file (named "<run id>-...") belongs to one of the runs.
func followed(name string, runIDs []string) bool {
	return slices.ContainsFunc(runIDs, func(id string) bool { return strings.HasPrefix(name, id+"-") })
}

// syncLiveStatuses applies each live task's position status once, correcting migration 0051's
// coarse backfill.
func (b *TaskBoard) syncLiveStatuses() {
	tasks, err := b.deps.Tasks.ListLive()
	if err != nil {
		slog.Warn("ade: recover: list tasks", "scope", "ade", "err", err)
		return
	}
	cfg, err := b.loadStatusConfig()
	if err != nil {
		slog.Warn("ade: recover: sync statuses", "scope", "ade", "err", err)
		return
	}
	for _, t := range tasks {
		mu := b.taskMu(t.ID)
		mu.Lock()
		b.syncStatusWith(t.ID, &cfg)
		mu.Unlock()
	}
}
