package ade

import (
	"context"
	"log/slog"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// Limits of one state.yaml repo row; they keep the file far under taskfiles.MaxKiraFileBytes.
const (
	maxStateConflicts = 20
	maxStateEntries   = 20
	maxStateText      = 200
	maxStateURL       = 2048
)

// stateRepoFacts is what a repos[] row reports beyond its worktree; a missing key means nothing to
// report.
type stateRepoFacts struct {
	BaseState     string             `yaml:"baseState,omitempty"` // missing or inferred
	Merged        bool               `yaml:"merged,omitempty"`
	BranchMissing bool               `yaml:"branchMissing,omitempty"`
	Conflicts     []string           `yaml:"conflictsIfRebased,omitempty,flow"`
	ConflictsMore int                `yaml:"conflictsMore,omitempty"`
	PR            *statePR           `yaml:"pr,omitempty"`
	Integration   []stateIntegration `yaml:"integration,omitempty"`
	Deployments   []stateDeployment  `yaml:"deployments,omitempty"`
	Services      []stateService     `yaml:"services,omitempty"`
}

type statePR struct {
	Number    int    `yaml:"number"`
	State     string `yaml:"state"`
	URL       string `yaml:"url,omitempty"`
	Checks    string `yaml:"checks,omitempty"` // passed, failed or pending
	Review    string `yaml:"review,omitempty"` // approved, changesRequested or required
	Mergeable *bool  `yaml:"mergeable,omitempty"`
	// CheckedAt is stamped after the writer's body comparison, so it never causes a write.
	CheckedAt string    `yaml:"checkedAt,omitempty"`
	at        time.Time // time of the host answer
}

type stateIntegration struct {
	Target string `yaml:"target"`
	Status string `yaml:"status"` // merged or stale
}

type stateDeployment struct {
	Env    string `yaml:"env"`
	Status string `yaml:"status"` // deployed, stale or unknown
	Error  string `yaml:"error,omitempty"`
}

type stateService struct {
	Script  string `yaml:"script"`
	State   string `yaml:"state"` // running, stopped, noWorktree or invalid
	Problem string `yaml:"problem,omitempty"`
}

// rowFacts is one gather of a branch row's facts, with what it could not tell.
type rowFacts struct {
	branch string
	facts  stateRepoFacts
	// boardUnknown: no board facts for the row yet. conflictsUnknown: the check still runs.
	// mergeableUnknown: the host has not said, as after each push to the base.
	boardUnknown     bool
	conflictsUnknown bool
	mergeableUnknown bool
}

// holdFacts is next with what it does not know taken from prev, the facts last written: unknown is
// not a change. Another branch name drops prev.
func holdFacts(prev, next rowFacts) rowFacts {
	if prev.branch != next.branch {
		return next
	}
	out, old := next, prev.facts
	if next.boardUnknown {
		f := &out.facts
		f.BaseState, f.Merged, f.BranchMissing = old.BaseState, old.Merged, old.BranchMissing
		f.Conflicts, f.ConflictsMore = old.Conflicts, old.ConflictsMore
		f.Integration, f.Deployments = old.Integration, old.Deployments
	} else if next.conflictsUnknown {
		out.facts.Conflicts, out.facts.ConflictsMore = old.Conflicts, old.ConflictsMore
	}
	if pr := next.facts.PR; next.mergeableUnknown && pr != nil && old.PR != nil && old.PR.Number == pr.Number {
		held := *pr
		held.Mergeable = old.PR.Mergeable
		out.facts.PR = &held
	}
	return out
}

// stateFacts gathers the facts of the task's rows by branch id, never calling the code host. build
// lets it wait for the shared board build; else only a current snapshot is read.
func (b *TaskBoard) stateFacts(ctx context.Context, taskID string, build bool) map[string]rowFacts {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil || len(tc.branches) == 0 {
		return nil
	}
	branches, updating := b.stateBoardFacts(ctx, taskID, build)
	services, err := b.requiredServices(ctx, tc, b.sharedAttach())
	if err != nil {
		slog.Debug("ade: state services", "scope", "ade", "task", taskID, "err", err)
	}
	out := make(map[string]rowFacts, len(tc.branches))
	for _, sb := range tc.branches {
		row := rowFacts{branch: sb.Name, boardUnknown: true}
		if wb, ok := branches[sb.ID]; ok && wb.Name == sb.Name && (wb.Tip != "" || wb.BranchMissing || !updating[sb.CodeRepoID]) {
			row.boardUnknown = false
			row.conflictsUnknown = wb.ConflictCheck == conflictChecking
			row.facts = boardStateFacts(wb)
		}
		row.facts.Services = stateServices(services, sb)
		b.addStatePR(ctx, &row, sb)
		out[sb.ID] = row
	}
	return out
}

// stateBoardFacts is the board's branches by id and the repos whose facts are still updating.
func (b *TaskBoard) stateBoardFacts(ctx context.Context, taskID string, build bool) (map[string]adewire.Branch, map[string]bool) {
	board, current, ok := b.boardLatest()
	if build && (!ok || !current) {
		var err error
		if board, err = b.Board(ctx); err != nil {
			slog.Debug("ade: state board facts", "scope", "ade", "task", taskID, "err", err)
		}
		current, ok = err == nil, err == nil
	}
	branches, updating := map[string]adewire.Branch{}, map[string]bool{}
	if ok && current {
		for _, wb := range board.Branches {
			branches[wb.ID] = wb
		}
		for _, r := range board.Repos {
			updating[r.CodeRepoID] = r.Updating
		}
	}
	return branches, updating
}

// addStatePR adds the change request already known for the row's branch.
func (b *TaskBoard) addStatePR(ctx context.Context, row *rowFacts, sb model.AdeTaskBranch) {
	if sb.Name == "" {
		return
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		slog.Debug("ade: state repo", "scope", "ade", "repo", sb.CodeRepoID, "err", err)
		return
	}
	if cr, at, ok := entry.CachedBranchChangeRequestAt(ctx, sb.Name); ok {
		row.facts.PR = prState(cr, at)
		row.mergeableUnknown = row.facts.PR.Mergeable == nil && prOpen(cr)
	}
}

// boardStateFacts is a board branch's share of a repos[] row.
func boardStateFacts(wb adewire.Branch) stateRepoFacts {
	f := stateRepoFacts{Merged: wb.MergedIntoMain, BranchMissing: wb.BranchMissing}
	switch {
	case wb.BaseMissing:
		f.BaseState = "missing"
	case wb.BaseInferred:
		f.BaseState = "inferred"
	}
	if wb.ConflictCheck == conflictDone && len(wb.ConflictsIfRebased) > 0 {
		paths := slices.Sorted(slices.Values(wb.ConflictsIfRebased))
		f.ConflictsMore = max(len(paths)-maxStateConflicts, 0)
		f.Conflicts = paths[:len(paths)-f.ConflictsMore]
	}
	for _, i := range wb.Integration {
		if i.Status != "not merged" && len(f.Integration) < maxStateEntries {
			f.Integration = append(f.Integration, stateIntegration{Target: i.Target, Status: i.Status})
		}
	}
	for _, d := range wb.Deployments {
		if d.Status != "not deployed" && len(f.Deployments) < maxStateEntries {
			f.Deployments = append(f.Deployments, stateDeployment{Env: d.Env, Status: d.Status, Error: taskfiles.OneLine(d.Error, maxStateText)})
		}
	}
	return f
}

// stateServices is the row's declared services: its own worktree's and its repo's shared ones.
func stateServices(items []adewire.RequiredService, sb model.AdeTaskBranch) []stateService {
	var out []stateService
	for _, s := range items {
		if s.CodeRepoID != sb.CodeRepoID || (s.BranchID != "" && s.BranchID != sb.ID) || len(out) == maxStateEntries {
			continue
		}
		out = append(out, stateService{Script: s.Script, State: s.State, Problem: taskfiles.OneLine(s.Problem, maxStateText)})
	}
	return out
}

var (
	stateChecks = map[string]string{"SUCCESS": "passed", "FAILURE": "failed", "ERROR": "failed", "PENDING": "pending", "EXPECTED": "pending"}
	stateReview = map[string]string{"APPROVED": "approved", "CHANGES_REQUESTED": "changesRequested", "REVIEW_REQUIRED": "required"}
)

func prOpen(cr githost.ChangeRequest) bool { return cr.State != "merged" && cr.State != "closed" }

// prState is the row's pr entry; a merged or closed one keeps no checks, review or mergeable.
func prState(cr githost.ChangeRequest, at time.Time) *statePR {
	pr := &statePR{Number: cr.Number, State: cr.State, at: at}
	if len(cr.URL) <= maxStateURL {
		pr.URL = cr.URL
	}
	if !prOpen(cr) {
		return pr
	}
	pr.Checks, pr.Review = stateChecks[cr.ChecksState], stateReview[cr.ReviewDecision]
	switch cr.Mergeable {
	case githost.MergeableYes, githost.MergeableConflict:
		yes := cr.Mergeable == githost.MergeableYes
		pr.Mergeable = &yes
	}
	return pr
}
