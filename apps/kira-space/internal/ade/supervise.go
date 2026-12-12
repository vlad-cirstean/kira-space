package ade

import (
	"context"
	"fmt"
	"log/slog"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// maxOrchestratorRestarts is how many times Kira relaunches a crashed orchestrator before it
// hands the task to the user.
const maxOrchestratorRestarts = 3

// restartTimelineLines is how many of the newest events a restart brief carries.
const restartTimelineLines = 30

func (b *TaskBoard) restartCount(taskID string) int {
	b.restartMu.Lock()
	defer b.restartMu.Unlock()
	return b.restarts[taskID]
}

func (b *TaskBoard) bumpRestarts(taskID string) int {
	b.restartMu.Lock()
	defer b.restartMu.Unlock()
	if b.restarts == nil {
		b.restarts = map[string]int{}
	}
	b.restarts[taskID]++
	return b.restarts[taskID]
}

func (b *TaskBoard) resetRestarts(taskID string) {
	b.restartMu.Lock()
	defer b.restartMu.Unlock()
	delete(b.restarts, taskID)
}

// OnTUICrashed is Tracker's crash handler: an orchestrator that exited non-zero on its own is
// relaunched up to maxOrchestratorRestarts times, then the task asks the user.
func (b *TaskBoard) OnTUICrashed(recordID string, code int) {
	if !b.track() {
		return
	}
	go func() {
		defer b.untrack()
		b.superviseCrash(recordID, code)
	}()
}

func (b *TaskBoard) superviseCrash(recordID string, code int) {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || !orchestratorSession(*rec) {
		return
	}
	taskID := rec.TaskID
	// The window opens the terminal, which takes the task lock: hold it only to prepare.
	mu := b.taskMu(taskID)
	mu.Lock()
	unlock := sync.OnceFunc(mu.Unlock)
	defer unlock()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return
	}
	if running, err := b.deps.Sessions.ListRunning(taskID); err == nil {
		for _, r := range running {
			if orchestratorSession(r) {
				return // the user already started another
			}
		}
	}
	reason := fmt.Sprintf("exit code %d", code)
	open := b.launchOpener()
	tr, terr := b.tracker()
	n := b.bumpRestarts(taskID)
	if open == nil || terr != nil || n > maxOrchestratorRestarts {
		b.giveUpOrchestrator(taskID, reason)
		return
	}
	if err := b.appendEvent(taskID, adewire.EventRestart, kiraActor, eventData{Attempt: n, Reason: reason}); err != nil {
		slog.Warn("ade: log orchestrator restart", "scope", "ade", "task", taskID, "err", err)
		return
	}
	ctx := context.Background()
	pa := PrepareArgs{TaskID: taskID, BranchID: rec.BranchID, Cwd: rec.Cwd, Provider: rec.Provider, Message: b.restartBrief(tc, n, reason)}
	launch, err := b.prepareWithGrant(ctx, tr, tc, pa, opRestart, "", "", nil)
	unlock()
	if err == nil {
		if err = open(ctx, launch, taskID, rec.BranchID); err != nil {
			tr.Abort(launch.TerminalID)
		}
	}
	if err != nil {
		slog.Warn("ade: restart orchestrator", "scope", "ade", "task", taskID, "err", err)
		b.giveUpOrchestrator(taskID, err.Error())
	}
}

// giveUpOrchestrator asks the user to take over; the message makes the task need them.
func (b *TaskBoard) giveUpOrchestrator(taskID, reason string) {
	text := "The orchestrator stopped and Kira could not restart it (" + reason + "). Start it again or check its terminal."
	if _, err := b.postMessage(taskID, kiraActor, mailUser, eventData{Text: text}, nil); err != nil {
		slog.Warn("ade: post orchestrator give-up", "scope", "ade", "task", taskID, "err", err)
	}
}

func (b *TaskBoard) restartBrief(tc *taskCtx, attempt int, reason string) string {
	vars := llmprompts.OrchestratorRestartVars{Attempt: attempt, Max: maxOrchestratorRestarts, Reason: reason}
	v, err := b.timelineOf(tc.task.ID)
	if err == nil {
		if pb, ok := b.pickedPlaybook(v.picked); ok {
			vars.Playbook = pb.Name + ": " + strings.Join(pb.Phases, ", ")
		}
		if len(v.steps) > 0 {
			vars.Steps = FormatSteps(v.steps)
		}
		vars.Timeline = timelineSummary(v.events, restartTimelineLines)
	}
	return llmprompts.AdeOrchestratorRestart.Text(b.prompts(), vars)
}

// timelineSummary is the newest n events as one short line each, oldest first.
func timelineSummary(events []adewire.TimelineEvent, n int) string {
	if len(events) > n {
		events = events[len(events)-n:]
	}
	lines := make([]string, len(events))
	for i, ev := range events {
		line := "- " + ev.Kind
		if who := cmpNonEmpty(ev.Actor.Name, ev.Actor.Role); who != "" {
			line += " by " + who
		}
		if detail := cmpNonEmpty(ev.Step, cmpNonEmpty(ev.Status, cmpNonEmpty(ev.Workflow, ev.To))); detail != "" {
			line += " " + detail
		}
		if ev.Outcome != "" {
			line += " (" + ev.Outcome + ")"
		}
		if ev.Text != "" {
			line += ": " + shortText(ev.Text, 120)
		}
		lines[i] = line
	}
	return strings.Join(lines, "\n")
}

func shortText(s string, n int) string {
	s = strings.Join(strings.Fields(s), " ")
	if r := []rune(s); len(r) > n {
		return string(r[:n]) + "..."
	}
	return s
}
