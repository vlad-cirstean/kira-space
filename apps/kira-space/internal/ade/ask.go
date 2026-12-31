package ade

import (
	"context"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// ask.go: a Kira request is a mailbox message to the orchestrator. Kira checks and plans the
// operation, the orchestrator does it with its own tools; Kira starts no agent for it.

// AskOrchestrator posts a rebase, queue or base-change request to the task's orchestrator mailbox.
// A no-op base change returns without posting.
func (b *TaskBoard) AskOrchestrator(ctx context.Context, args adewire.AskArgs) (adewire.AskResult, error) {
	switch args.Request {
	case adewire.RequestRebase, adewire.RequestQueue, adewire.RequestChangeBase:
	default:
		return adewire.AskResult{}, invalid("unknown request %q", args.Request)
	}
	onto := adewire.OntoArgs{BranchID: args.BranchID, Onto: args.Onto, QueueWith: args.QueueWith, Push: args.Push, Autostash: args.Autostash}
	root, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return adewire.AskResult{}, err
	}
	if err := b.refuseOnHost(root.TaskID, "Rebase"); err != nil {
		return adewire.AskResult{}, err
	}
	if err := b.gateForeignStack(ctx, root); err != nil {
		return adewire.AskResult{}, err
	}
	mu := b.taskMu(root.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(root.TaskID)
	if err != nil {
		return adewire.AskResult{}, err
	}
	p, err := b.planRebase(ctx, tc, onto, true)
	if err != nil {
		return adewire.AskResult{}, err
	}
	if err := p.refusal(args.Autostash); err != nil {
		return adewire.AskResult{}, err
	}
	// Checked before any base write: a refused duplicate, no-op or not, must not rewrite the base
	// the queued request still targets.
	if open, err := b.openRequest(tc.task.ID, mailOrchestrator, p.root.ID, args.Request, false); err != nil || open {
		if err != nil {
			return adewire.AskResult{}, err
		}
		return adewire.AskResult{}, invalid("the orchestrator already has this request")
	}
	if p.noOp {
		if err := b.storeRebaseBase(p, true); err != nil {
			return adewire.AskResult{}, err
		}
		b.notifyBoard()
		return adewire.AskResult{NoOp: true}, nil
	}
	if err := b.storeRebaseBase(p, false); err != nil {
		return adewire.AskResult{}, err
	}
	body := args.Message
	if body == "" {
		body = rebasePromptText(b.prompts(), p.spec)
	} else {
		for _, st := range p.spec.Stack { // predicted path for a not-yet-created worktree
			if pred := p.predicted[st.BranchID]; pred != "" && pred != st.Worktree {
				body = strings.ReplaceAll(body, pred, st.Worktree)
			}
		}
	}
	text, err := b.requestText(ctx, tc.task.ID, p, args.Request, body)
	if err != nil {
		return adewire.AskResult{}, err
	}
	sessions, err := b.deps.Sessions.ListRunning(tc.task.ID)
	if err != nil {
		return adewire.AskResult{}, err
	}
	targets := mailTargets(sessions, mailOrchestrator)
	d := eventData{Text: text, Request: args.Request, BranchID: p.root.ID, Branch: p.root.Name}
	delivered, err := b.postMessage(tc.task.ID, kiraActor, mailOrchestrator, d, targets)
	if err != nil {
		return adewire.AskResult{}, err
	}
	return adewire.AskResult{Delivered: len(delivered) > 0}, nil
}

// openRequest reports an undelivered request of the same kind for the branch, waiting for `to`;
// unsentOnly ignores one already pasted.
func (b *TaskBoard) openRequest(taskID, to, branchID, request string, unsentOnly bool) (bool, error) {
	rows, err := b.deps.Tasks.UndeliveredMessages(taskID, to)
	if err != nil {
		return false, err
	}
	for _, r := range rows {
		if ev := decodeEvent(r); ev.Request == request && ev.BranchID == branchID && (!unsentOnly || ev.SentAt == 0) {
			return true, nil
		}
	}
	return false, nil
}

// requestText wraps the operation text with what git shows now and what earlier requests for the
// branch asked.
func (b *TaskBoard) requestText(ctx context.Context, taskID string, p *rebasePlan, request, body string) (string, error) {
	vars := llmprompts.KiraRequestVars{Request: requestVerb(request), Branch: p.root.Name, Body: body}
	var conflicts []string
	if entry, err := b.openRepo(ctx, p.spec.CodeRepoID); err == nil {
		for _, st := range p.spec.Stack {
			status, err := entry.WorktreeStatus(ctx, st.Worktree)
			if err != nil {
				continue
			}
			if op := entry.WorktreeInProgress(st.Worktree, status); op != nil {
				vars.Operation = string(op.Kind)
				conflicts = append(conflicts, op.ConflictedPaths...)
			} else {
				conflicts = append(conflicts, gitpreflight.UnmergedPaths(porcelain.StatusResult{Entries: status})...)
			}
		}
	}
	for _, c := range conflicts {
		vars.Conflicts += "- " + c + "\n"
	}
	vars.Conflicts = strings.TrimRight(vars.Conflicts, "\n")
	rows, err := b.deps.Tasks.Events(taskID)
	if err != nil {
		return "", err
	}
	for _, r := range rows {
		if r.Kind != adewire.EventMessage || r.ActorRole != model.AdeActorKira {
			continue
		}
		if ev := decodeEvent(r); ev.Request != "" && ev.BranchID == p.root.ID {
			vars.Tried += fmt.Sprintf("- %s\n", requestVerb(ev.Request))
		}
	}
	vars.Tried = strings.TrimRight(vars.Tried, "\n")
	return llmprompts.AdeKiraRequest.Text(b.prompts(), vars), nil
}

func requestVerb(request string) string {
	switch request {
	case adewire.RequestQueue:
		return "queue after the review of"
	case adewire.RequestChangeBase:
		return "change the base of"
	}
	return request
}
