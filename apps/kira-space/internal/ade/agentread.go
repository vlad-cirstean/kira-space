package ade

import (
	"cmp"
	"context"
	"fmt"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// agentread.go: agent.read reports an agent of the task, or a parent or child task's orchestrator,
// from stored and tracked facts only; it reads no terminal and leaves no event.

// ReadAgent implements agentmcp.SpaceTools.
func (b *TaskBoard) ReadAgent(_ context.Context, call agentmcp.SpaceCall, name string, limit int) (string, error) {
	taskID, orch, err := b.readTarget(call, name)
	if err != nil {
		return "", err
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	sessions, err := b.sessionsOfTask(taskID)
	if err != nil {
		return "", err
	}
	i := slices.IndexFunc(sessions, func(rec model.AdeSession) bool {
		if orch {
			return orchestratorSession(rec)
		}
		return sessionName(rec) == name
	})
	if i < 0 {
		return "", b.unreadable(call, name)
	}
	return b.describeAgent(taskID, name, sessions[i], limit)
}

// sessionsOfTask are the task's agent sessions, running ones first, then newest first.
func (b *TaskBoard) sessionsOfTask(taskID string) ([]model.AdeSession, error) {
	all, err := b.deps.Sessions.ListTask()
	if err != nil {
		return nil, err
	}
	all = slices.DeleteFunc(all, func(r model.AdeSession) bool { return r.TaskID != taskID || r.Mode != model.AdeSessionModeTUI })
	slices.SortStableFunc(all, func(x, y model.AdeSession) int {
		running := func(r model.AdeSession) int {
			if r.State == model.AdeSessionStateRunning {
				return 0
			}
			return 1
		}
		return cmp.Or(running(x)-running(y), cmp.Compare(y.StartedAt, x.StartedAt))
	})
	return all, nil
}

// readTarget is the task a name is read from and whether it means that task's orchestrator.
func (b *TaskBoard) readTarget(call agentmcp.SpaceCall, name string) (taskID string, orch bool, err error) {
	childID, isChild := strings.CutPrefix(name, mailChildPrefix)
	if name != mailParent && !isChild {
		return call.TaskID, name == mailOrchestrator, nil
	}
	task, err := b.deps.Tasks.GetTask(call.TaskID)
	if err != nil {
		return "", false, err
	}
	if !isChild && task.ParentID == "" {
		return call.TaskID, false, nil
	}
	if call.Role != agentmcp.RoleOrchestrator {
		return "", false, b.unreadable(call, name)
	}
	if !isChild {
		return task.ParentID, true, nil
	}
	if child, err := b.deps.Tasks.GetTask(childID); err != nil || child.ParentID != task.ID {
		return "", false, b.unreadable(call, name)
	}
	return childID, true, nil
}

// unreadable refuses a name with the ones the caller may read.
func (b *TaskBoard) unreadable(call agentmcp.SpaceCall, name string) error {
	task, err := b.deps.Tasks.GetTask(call.TaskID)
	if err != nil {
		return err
	}
	sessions, err := b.sessionsOfTask(call.TaskID)
	if err != nil {
		return err
	}
	names := []string{mailOrchestrator}
	for _, rec := range sessions {
		if n := sessionName(rec); !orchestratorSession(rec) && !slices.Contains(names, n) {
			names = append(names, n)
		}
	}
	names = append(names, b.familyNames(call, task)...)
	return agentmcp.ToolError(fmt.Sprintf("no agent %q to read. Names: %s.", name, strings.Join(names, ", ")))
}

// describeAgent renders one session; the task mutex is held.
func (b *TaskBoard) describeAgent(taskID, name string, rec model.AdeSession, limit int) (string, error) {
	now := b.deps.Now()
	vars := llmprompts.AgentReadVars{Name: name, State: "stopped"}
	if tr, err := b.tracker(); err == nil && rec.State == model.AdeSessionStateRunning {
		vars.State = tr.TurnState(rec.ID)
		if tool, _ := tr.LastTool(rec.ID); tool != "" && vars.State == "working" {
			if at := tr.ToolAt(rec.ID); !at.IsZero() {
				vars.Tool, vars.ToolAge = tool, waitText(now.Sub(at))
			}
		}
	}
	var err error
	if vars.Folder, err = b.filesDir(taskID); err != nil {
		return "", err
	}
	v, err := b.timelineOf(taskID)
	if err != nil {
		return "", err
	}
	vars.Step = v.current
	if rec.Name != "" {
		vars.Step = railStepNamed(v, rec.Name)
	}
	rows, err := b.deps.Tasks.Handovers(taskID)
	if err != nil {
		return "", err
	}
	if i := slices.IndexFunc(rows, func(h model.AdeHandover) bool { return h.SessionID == rec.ID && h.RelPath != "" }); i >= 0 && vars.Folder != "" {
		vars.Handover = filepath.Join(vars.Folder, rows[i].RelPath)
	}
	for _, to := range mailNames(rec) {
		waiting, err := b.deps.Tasks.UndeliveredMessages(taskID, to)
		if err != nil {
			return "", err
		}
		vars.Waiting += len(waiting)
	}
	text, at, found, err := b.deps.Sessions.LastMessage(rec.ID)
	if err != nil {
		return "", err
	}
	if found && text != "" {
		vars.Message, vars.Cut = harness.KeepEnd(text, limit)
		vars.Age = waitText(now.Sub(time.UnixMilli(at)))
	}
	return llmprompts.AdeAgentRead.Text(b.prompts(), vars), nil
}
