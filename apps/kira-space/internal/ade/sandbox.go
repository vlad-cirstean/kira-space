package ade

import (
	"encoding/json"
	"log/slog"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Confines headless agents: resolves each run's policy, applies the sandbox to the process spec,
// records denials.

type sandboxRun struct {
	access  agentsandbox.Access
	prep    agentsandbox.Prepared
	policy  agentsandbox.Policy
	tracker agentsandbox.Tracker
	agent   agentsandbox.Namer
	scratch string
	// taskWorktrees is the task's worktree folder, for the agent's sandbox note.
	taskWorktrees string
	notes         []string
	release       func()
	// denialEvents counts the timeline events the session wrote.
	denialEvents atomic.Int32
}

func (sr *sandboxRun) cleanup() {
	if sr == nil {
		return
	}
	if sr.release != nil {
		sr.release()
	}
	if sr.scratch != "" {
		_ = fileservice.Host().RemoveAll(sr.scratch)
	}
}

const denialFlushEvery = time.Second

func (b *TaskBoard) watchDenials(id string, sr *sandboxRun, pid int, count func(n int, listJSON string), onNew func(agentsandbox.Denial), changed func()) func() {
	var (
		mu      sync.Mutex
		pending int
		flushed time.Time
		timer   *time.Timer
	)
	flush := func(listJSON string) {
		mu.Lock()
		n := pending
		pending, flushed = 0, time.Now()
		if timer != nil {
			timer.Stop()
			timer = nil
		}
		mu.Unlock()
		count(n, listJSON)
	}
	stop := b.deps.Sandbox.Watch(pid, id, func(d agentsandbox.Denial) {
		if !sr.tracker.Add(d) {
			mu.Lock()
			pending++
			wait := denialFlushEvery - time.Since(flushed)
			if wait > 0 && timer == nil {
				timer = time.AfterFunc(wait, func() { flush("") })
			}
			mu.Unlock()
			if wait <= 0 {
				flush("")
			}
			return
		}
		mu.Lock()
		pending++
		mu.Unlock()
		onNew(d)
		list, _ := sr.tracker.Snapshot()
		raw, err := json.Marshal(list)
		if err != nil {
			slog.Warn("ade: encode sandbox denials", "scope", "ade", "sandbox", id, "err", err)
			return
		}
		flush(string(raw))
		changed()
	})
	return func() {
		stop()
		flush("")
	}
}

func badgeFrom(access string, enforced bool, denialCount int, denialsJSON string) *adewire.RunSandboxBadge {
	badge := &adewire.RunSandboxBadge{Access: access, Enforced: enforced, Denials: denialCount}
	var list []agentsandbox.Denial
	if json.Unmarshal([]byte(denialsJSON), &list) == nil && len(list) > 0 {
		last := list[len(list)-1]
		badge.Last = last.Op + " " + last.Target
	}
	return badge
}
