package ade

import (
	"context"
	"fmt"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// maxOrchestratorRestarts is how many times Kira relaunches a crashed orchestrator within
// restartWindow before it hands the task to the user. A turn end clears nothing: a restarted
// orchestrator always ends its brief turn, so a crash loop would never reach the cap.
const maxOrchestratorRestarts = 3

const restartWindow = 30 * time.Minute

// maxRestartsSinceStart caps restarts between two user starts, so a crash every few minutes, never
// three in one window, still ends.
const maxRestartsSinceStart = 6

// restartTimelineLines is how many of the newest events a restart brief carries.
const restartTimelineLines = 30

// recentRestarts drops restarts older than the window and returns the rest; restartMu held.
func (b *TaskBoard) recentRestarts(taskID string) []time.Time {
	cut := b.deps.Now().Add(-restartWindow)
	kept := slices.DeleteFunc(slices.Clone(b.restarts[taskID]), func(at time.Time) bool { return at.Before(cut) })
	if len(kept) == 0 {
		delete(b.restarts, taskID)
	} else {
		b.restarts[taskID] = kept
	}
	return kept
}

func (b *TaskBoard) bumpRestarts(taskID string) int {
	b.restartMu.Lock()
	defer b.restartMu.Unlock()
	if b.restarts == nil {
		b.restarts = map[string][]time.Time{}
	}
	if b.restartTotal == nil {
		b.restartTotal = map[string]int{}
	}
	b.restarts[taskID] = append(b.recentRestarts(taskID), b.deps.Now())
	b.restartTotal[taskID]++
	return len(b.restarts[taskID])
}

// restartsExhausted reports the since-start cap is spent.
func (b *TaskBoard) restartsExhausted(taskID string) bool {
	b.restartMu.Lock()
	defer b.restartMu.Unlock()
	return b.restartTotal[taskID] > maxRestartsSinceStart
}

// resetRestarts clears the counts when the user starts or takes over the orchestrator by hand.
func (b *TaskBoard) resetRestarts(taskID string) {
	b.restartMu.Lock()
	defer b.restartMu.Unlock()
	delete(b.restarts, taskID)
	delete(b.restartTotal, taskID)
}

// OnTUICrashed is Tracker's crash handler: an orchestrator that exited non-zero on its own is
// relaunched up to maxOrchestratorRestarts times, then the task asks the user.
func (b *TaskBoard) OnTUICrashed(recordID string, code int) {
	if !b.track() {
		return
	}
	go func() {
		defer b.untrack()
		// Tracker queued the end fact before calling here: write it first, outside the task lock
		// the fact worker takes, so the timeline reads end, then restart.
		b.SettleFacts()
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
	tr, terr := b.tracker()
	if terr == nil && b.checkSingleOrchestrator(tr, tc, taskID) != nil {
		return // the user already started another, or one is starting
	}
	reason := fmt.Sprintf("exit code %d", code)
	open := b.launchOpener()
	n := b.bumpRestarts(taskID)
	if open == nil || terr != nil || n > maxOrchestratorRestarts || b.restartsExhausted(taskID) {
		b.giveUpOrchestrator(taskID, reason)
		return
	}
	if err := b.appendEvent(taskID, adewire.EventRestart, kiraActor, eventData{Attempt: n, Reason: reason}); err != nil {
		slog.Warn("ade: log orchestrator restart", "scope", "ade", "task", taskID, "err", err)
		return
	}
	ctx := context.Background()
	pa := PrepareArgs{TaskID: taskID, BranchID: rec.BranchID, Cwd: rec.Cwd, Provider: rec.Provider, Model: rec.Model, Effort: rec.Effort, Message: b.restartBrief(tc, n, reason)}
	launch, err := b.prepareWithGrant(ctx, tr, tc, pa, opRestart)
	unlock()
	if err == nil {
		if err = open(b.quit, launch, taskID, rec.BranchID); err != nil {
			tr.Abort(launch.TerminalID)
		}
	}
	if err == nil {
		return
	}
	// A quit takes services and windows away under the restart: nothing was given up on, and the
	// next start offers the crashed session instead.
	if b.quit.Err() != nil {
		if err := b.deps.Sessions.MarkRestoreCrashed(recordID); err != nil {
			slog.Warn("ade: offer crashed orchestrator", "scope", "ade", "task", taskID, "err", err)
		}
		return
	}
	slog.Warn("ade: restart orchestrator", "scope", "ade", "task", taskID, "err", err)
	b.giveUpOrchestrator(taskID, err.Error())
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
			line += ": " + taskfiles.OneLine(ev.Text, 120)
		}
		lines[i] = line
	}
	return strings.Join(lines, "\n")
}
