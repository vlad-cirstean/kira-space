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

var restartReason = runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndRestart, App: appName}).Reason

// Recover settles the last process life's leftovers: running setups become failed, sessions
// stopped; cut TUI rows become the restore offer. keep lists session ids whose agents survived on
// the runner: they stay running, as do the setups ReattachRuns adopted, which Recover then follows.
func (b *TaskBoard) Recover(keep ...string) error {
	now := b.deps.Now().UnixMilli()
	failed, err := b.deps.Tasks.FailRunningSetups(now, restartReason, b.adopted.setupBranchIDs()...)
	if err != nil {
		return fmt.Errorf("ade: recover: %w", err)
	}
	for _, sb := range failed {
		line := []repos.AdeLogChunk{{At: now, Stream: logEvent, Text: restartReason}}
		if _, err := b.deps.Logs.Append(repos.AdeLogSetup, sb.ID, line); err != nil {
			slog.Warn("ade: recover: setup log", "scope", "ade", "branch", sb.ID, "err", err)
		}
	}
	if err := b.deps.Sessions.StopAllTaskRunning(now, keep...); err != nil {
		return fmt.Errorf("ade: recover: %w", err)
	}
	b.fillRestoreOffer()
	if b.deps.AgentDir != "" {
		stale, _ := fileservice.Host().Glob(filepath.Join(b.deps.AgentDir, "*.mcp.json"))
		// A brief's reader is never on the runner, so no surviving agent holds one.
		briefs, _ := fileservice.Host().Glob(filepath.Join(b.deps.AgentDir, "*"+briefSuffix))
		kept := b.keptTaskConfigs(keep)
		for _, f := range slices.Concat(stale, briefs) {
			if slices.ContainsFunc(kept, func(p string) bool { return strings.HasPrefix(filepath.Base(f), p) }) {
				continue // a surviving agent may still read its config
			}
			if err := fileservice.Host().Remove(f); err != nil && !os.IsNotExist(err) {
				slog.Warn("ade: recover: remove launch file", "scope", "ade", "file", f, "err", err)
			}
		}
	}
	b.notifySessions()
	b.notifyBoard()
	b.startAdoptedSetups()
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
