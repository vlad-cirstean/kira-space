package ade

import (
	"context"
	"fmt"
	"log/slog"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
)

// maxDenialEvents bounds timeline events one session writes; the badge counts every denial.
const maxDenialEvents = 10

// recordDenial writes a sandbox refusal to the task timeline, which makes the task wait on the
// owner.
func (b *TaskBoard) recordDenial(taskID, sessionID string, sr *sandboxRun, d agentsandbox.Denial) {
	if taskID == "" || sr.denialEvents.Add(1) > maxDenialEvents {
		return
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	err := b.appendEvent(taskID, adewire.EventSandboxDenied, eventActor{role: model.AdeActorKira, session: sessionID},
		eventData{Op: d.Op, Target: d.Target})
	if err != nil {
		slog.Warn("ade: record sandbox denial", "scope", "ade", "task", taskID, "err", err)
	}
}

// recordSandboxSet writes the owner's sandbox change; it clears a standing denial.
func (b *TaskBoard) recordSandboxSet(taskID string, o agentsandbox.Owner) error {
	sd := wireSandbox(o)
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	return b.appendEvent(taskID, adewire.EventSandboxSet, eventActor{role: model.AdeActorUser}, eventData{Sandbox: &sd})
}

// AckSandboxDenial clears the task's standing sandbox denial.
func (b *TaskBoard) AckSandboxDenial(_ context.Context, taskID string) error {
	standing, err := b.deps.Tasks.SandboxDenials([]string{taskID})
	if err != nil {
		return fmt.Errorf("ade: sandbox denials: %w", err)
	}
	if _, ok := standing[taskID]; !ok {
		return nil
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	return b.appendEvent(taskID, adewire.EventSandboxAck, eventActor{role: model.AdeActorUser}, eventData{})
}

// applySandboxDenial sets each task's standing denial with one grouped query.
func (b *TaskBoard) applySandboxDenial(tasks []adewire.Task) {
	if len(tasks) == 0 {
		return
	}
	taskIDs := make([]string, len(tasks))
	for i, t := range tasks {
		taskIDs[i] = t.ID
	}
	standing, err := b.deps.Tasks.SandboxDenials(taskIDs)
	if err != nil {
		slog.Warn("ade board: sandbox denials", "scope", "ade", "err", err)
		return
	}
	for i := range tasks {
		if e, ok := standing[tasks[i].ID]; ok {
			ev := decodeEvent(e)
			tasks[i].SandboxDenial = &adewire.SandboxDenial{SessionID: ev.Actor.SessionID, Op: ev.Op, Target: ev.Target, At: ev.At}
		}
	}
}

// sandboxCoverage is how this machine applies each sandbox setting.
func (b *TaskBoard) sandboxCoverage() adewire.SandboxCoverage {
	var sup agentsandbox.Support
	if b.deps.Sandbox != nil {
		sup = b.deps.Sandbox.Support()
	}
	c := sup.Coverage()
	return adewire.SandboxCoverage{Access: c.Access, Network: c.Network, Harden: c.Harden}
}

func sameOwner(a, b agentsandbox.Owner) bool {
	a, b = a.Normalized(), b.Normalized()
	return a.Access == b.Access && a.Harden == b.Harden && a.Network == b.Network && slices.Equal(a.Hosts, b.Hosts)
}
