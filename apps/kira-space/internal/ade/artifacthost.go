package ade

import (
	"context"
	"log/slog"
	"reflect"
	"slices"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Task Artifacts answer from caches; a background job per task confirms with the host.

// artifactHostRefreshTimeout bounds one confirm job; host lookups block there, never in the call.
const artifactHostRefreshTimeout = 30 * time.Second

// artifactSlowLog is the call time above which one Info line reports per-source times.
const artifactSlowLog = 250 * time.Millisecond

// artifactHost tracks last host lookup kinds per repo and tasks with a confirm job.
type artifactHost struct {
	mu      sync.Mutex
	kind    map[string]string // per repo id: ok, disabled, unavailable
	running map[string]struct{}
	dirty   map[string]confirmJob // call that arrived during the job
}

func (h *artifactHost) lastKind(repoID string) string {
	h.mu.Lock()
	defer h.mu.Unlock()
	return h.kind[repoID]
}

func (h *artifactHost) setKind(repoID, kind string) {
	h.mu.Lock()
	defer h.mu.Unlock()
	if h.kind == nil {
		h.kind = map[string]string{}
	}
	h.kind[repoID] = kind
}

// confirmJob is one Artifacts call's scope, repos, facts and served share.
type confirmJob struct {
	sc         ArtifactScope
	set        repoShareSet
	facts      *artifactFacts
	servedArts []adewire.Artifact
	servedGaps []adewire.ArtifactGap
}

// begin claims the job; while one runs, job is kept dirty and false returned.
func (h *artifactHost) begin(taskID string, job confirmJob) bool {
	h.mu.Lock()
	defer h.mu.Unlock()
	if _, busy := h.running[taskID]; busy {
		h.dirty[taskID] = job
		return false
	}
	if h.running == nil {
		h.running, h.dirty = map[string]struct{}{}, map[string]confirmJob{}
	}
	h.running[taskID] = struct{}{}
	return true
}

// end releases the job or returns the call kept meanwhile; the job stays claimed.
func (h *artifactHost) end(taskID string) (confirmJob, bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	if job, dirty := h.dirty[taskID]; dirty {
		delete(h.dirty, taskID)
		return job, true
	}
	delete(h.running, taskID)
	return confirmJob{}, false
}

type repoShareSet struct {
	repoIDs []string
	byRepo  map[string][]model.AdeTaskBranch
	nicks   map[string]string
}

// confirmArtifacts rebuilds the share against the host and pushes {refs, task} if it differs.
func (b *TaskBoard) confirmArtifacts(sc ArtifactScope, set repoShareSet, facts *artifactFacts, servedArts []adewire.Artifact, servedGaps []adewire.ArtifactGap) {
	job := confirmJob{sc: sc, set: set, facts: facts, servedArts: servedArts, servedGaps: servedGaps}
	b.goTracked(func() {
		if !b.artHost.begin(sc.Task.ID, job) {
			return
		}
		for more := true; more; job, more = b.artHost.end(sc.Task.ID) {
			b.confirmOnce(job)
		}
	})
}

func (b *TaskBoard) confirmOnce(job confirmJob) {
	taskID, facts := job.sc.Task.ID, job.facts
	ctx, cancel := context.WithTimeout(b.ctx, artifactHostRefreshTimeout)
	defer cancel()
	if facts != nil && !facts.current {
		board, err := b.Board(ctx)
		if err != nil {
			slog.Debug("ade artifacts: confirm board", "scope", "ade", "task", taskID, "err", err)
			return
		}
		facts = factsOfBoard(board, job.sc.Rows, true)
	}
	arts, gaps := b.repoShares(ctx, job.sc, job.set, facts, true)
	if ctx.Err() != nil || sameShare(job.servedArts, arts, job.servedGaps, gaps) {
		return
	}
	b.notifyBoardWith(adewire.BoardChangedEvent{Refs: true, TaskIDs: []string{taskID}})
}

// sameShare compares repo shares, ignoring a deployment's CreatedAt, which moves with every facts
// build.
func sameShare(a, b []adewire.Artifact, ag, bg []adewire.ArtifactGap) bool {
	if !slices.Equal(ag, bg) {
		return false
	}
	return slices.EqualFunc(a, b, func(x, y adewire.Artifact) bool {
		if x.Kind == model.AdeArtifactDeployment {
			x.CreatedAt, y.CreatedAt = 0, 0
		}
		return reflect.DeepEqual(x, y)
	})
}
