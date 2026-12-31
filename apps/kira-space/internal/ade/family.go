package ade

import (
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// family.go: messages between a task and its parent or children, and the message a finished child
// leaves its parent. Only the recipient's task lock is taken, so two tasks never wait on each
// other.

// Recipients in another task. ":" is illegal in an agent name, so a child address never collides.
const (
	mailParent      = "parent"
	mailChildPrefix = "child:"
)

// familyDest is another task a message goes to; From is the address its reader answers.
type familyDest struct{ taskID, from string }

// familyOf resolves a parent or child recipient; the zero dest is a recipient of the caller's own
// task. A task without a parent keeps "parent" as an agent name.
func (b *TaskBoard) familyOf(call agentmcp.SpaceCall, to string) (familyDest, error) {
	childID, isChild := strings.CutPrefix(to, mailChildPrefix)
	if to != mailParent && !isChild {
		return familyDest{}, nil
	}
	task, err := b.deps.Tasks.GetTask(call.TaskID)
	if err != nil {
		return familyDest{}, err
	}
	if !isChild && task.ParentID == "" {
		return familyDest{}, nil
	}
	if call.Role != agentmcp.RoleOrchestrator {
		return familyDest{}, agentmcp.ToolError(fmt.Sprintf("only the orchestrator messages another task. Send it with message.send {to: %q}.", mailOrchestrator))
	}
	if !isChild {
		return familyDest{taskID: task.ParentID, from: mailChildPrefix + call.TaskID}, nil
	}
	child, err := b.deps.Tasks.GetTask(childID)
	if err != nil || child.ParentID != call.TaskID {
		names := append([]string{mailOrchestrator, mailUser}, b.familyNames(call, task)...)
		return familyDest{}, agentmcp.ToolError(fmt.Sprintf("no child task %q. Recipients: %s.", childID, strings.Join(names, ", ")))
	}
	return familyDest{taskID: child.ID, from: mailParent}, nil
}

// familyNames are the other-task recipients the caller may use.
func (b *TaskBoard) familyNames(call agentmcp.SpaceCall, task model.AdeTask) []string {
	if call.Role != agentmcp.RoleOrchestrator {
		return nil
	}
	var names []string
	if task.ParentID != "" {
		names = append(names, mailParent)
	}
	children, _, err := b.deps.Tasks.ChildTasks(task.ID, "live", maxChildTasks)
	if err != nil {
		slog.Warn("ade: child tasks", "scope", "ade", "task", task.ID, "err", err)
		return names
	}
	for _, c := range children {
		names = append(names, mailChildPrefix+c.ID)
	}
	return names
}

func (b *TaskBoard) sendToFamily(call agentmcp.SpaceCall, dest familyDest, to, text, branch string) (agentmcp.MessageResult, error) {
	if branch != "" {
		return agentmcp.MessageResult{}, agentmcp.ToolError("branch goes with to: user, to ask them to review it.")
	}
	sender, err := b.deps.Tasks.GetTask(call.TaskID)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	own, err := b.deps.Sessions.ListRunning(call.TaskID)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	d := eventData{Text: text, From: dest.from, FromTaskID: call.TaskID, FromTitle: taskTitle(sender, nil)}
	a := b.actorOf(call)

	mu := b.taskMu(dest.taskID)
	mu.Lock()
	defer mu.Unlock()
	sessions, err := b.deps.Sessions.ListRunning(dest.taskID)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	delivered, err := b.postMessage(dest.taskID, a, mailOrchestrator, d, mailTargets(sessions, mailOrchestrator))
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	res := agentmcp.MessageResult{Delivered: delivered}
	if len(delivered) == 0 {
		res.Queued = []string{to}
	}
	if to == mailParent && len(mailTargets(own, mailParent)) > 0 {
		res.Note = "Sent to the parent task, not your agent named parent."
	}
	return res, nil
}

// childFinished is the message a child's finish leaves its parent's orchestrator, nil without a
// parent. It carries paths, not contents.
func (b *TaskBoard) childFinished(taskID string) (*model.AdeTaskEvent, error) {
	task, err := b.deps.Tasks.GetTask(taskID)
	if err != nil || task.ParentID == "" {
		return nil, err
	}
	vars := llmprompts.ChildFinishedVars{Title: oneLine(taskTitle(task, nil)), ID: taskID}
	if dir, err := b.filesDir(taskID); err != nil {
		slog.Warn("ade: child folder", "scope", "ade", "task", taskID, "err", err)
	} else if dir != "" {
		vars.Folder = dir
		last, err := b.deps.Tasks.LatestHandovers([]string{taskID})
		if err != nil {
			return nil, err
		}
		if h, ok := last[taskID]; ok && h.RelPath != "" {
			vars.Handover = filepath.Join(dir, h.RelPath)
		}
	}
	d := eventData{
		From: model.AdeActorKira, To: mailOrchestrator, Text: llmprompts.AdeChildFinished.Text(b.prompts(), vars),
		FromTaskID: taskID, FromTitle: taskTitle(task, nil),
	}
	ev, err := newEvent(task.ParentID, adewire.EventMessage, kiraActor, d, b.deps.Now().UnixMilli())
	if err != nil {
		return nil, err
	}
	return &ev, nil
}

// wakeTask delivers a task's waiting mail to the named idle sessions, off the caller's locks. A
// done or archived task keeps its mail and wakes nobody; Kira starts no session.
func (b *TaskBoard) wakeTask(taskID string, names ...string) {
	if !b.track() {
		return
	}
	go func() {
		defer b.untrack()
		mu := b.taskMu(taskID)
		mu.Lock()
		defer mu.Unlock()
		task, err := b.deps.Tasks.GetTask(taskID)
		if err != nil || task.DoneAt != nil || task.ArchivedAt != nil {
			return
		}
		sessions, err := b.deps.Sessions.ListRunning(taskID)
		if err != nil {
			slog.Warn("ade: wake task", "scope", "ade", "task", taskID, "err", err)
			return
		}
		for _, rec := range sessions {
			if rec.Mode == model.AdeSessionModeTUI && slices.ContainsFunc(names, func(n string) bool { return len(mailTargets([]model.AdeSession{rec}, n)) > 0 }) {
				b.deliverIfIdle(rec)
			}
		}
	}()
}
