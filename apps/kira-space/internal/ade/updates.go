package ade

import (
	"context"
	"log/slog"
	"slices"
	"sync"
	"time"

	"golang.org/x/sync/errgroup"
	"golang.org/x/sync/singleflight"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/updates"
)

// Defaults for UpdatesConfig's zero fields.
const (
	defaultUpdatesMinGap   = 30 * time.Second
	defaultUpdatesInterval = 5 * time.Minute
)

// UpdatesConfig tunes the change request watcher; zero durations take defaults.
type UpdatesConfig struct {
	// Disabled turns off board-change and timer triggers; Refresh still observes.
	Disabled bool
	// MinGap is the least time between board-change passes.
	MinGap time.Duration
	// Interval is the timer period.
	Interval time.Duration
}

func (c UpdatesConfig) withDefaults() UpdatesConfig {
	if c.MinGap <= 0 {
		c.MinGap = defaultUpdatesMinGap
	}
	if c.Interval <= 0 {
		c.Interval = defaultUpdatesInterval
	}
	return c
}

// updateWatcher compares each task branch's change request against its last snapshot in
// ade_tracked_items.
type updateWatcher struct {
	b   *TaskBoard
	cfg UpdatesConfig

	runMu sync.Mutex // serializes passes
	sf    singleflight.Group

	mu      sync.Mutex // guards the fields below
	lastRun time.Time
	timer   *time.Timer
	pending *time.Timer // the board-change trigger waiting out MinGap
}

func newUpdateWatcher(b *TaskBoard, cfg UpdatesConfig) *updateWatcher {
	return &updateWatcher{b: b, cfg: cfg.withDefaults()}
}

func (w *updateWatcher) start() {
	if w.cfg.Disabled || w.b.deps.TrackedItems == nil {
		return
	}
	w.b.goTracked(func() { w.run(w.b.ctx) })
	w.mu.Lock()
	defer w.mu.Unlock()
	w.timer = time.AfterFunc(w.cfg.Interval, w.tick)
}

func (w *updateWatcher) tick() {
	w.b.runTracked(func() { w.run(w.b.ctx) })
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.b.ctx.Err() == nil {
		w.timer = time.AfterFunc(w.cfg.Interval, w.tick)
	}
}

func (w *updateWatcher) close() {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.timer != nil {
		w.timer.Stop()
	}
	if w.pending != nil {
		w.pending.Stop()
	}
}

func (w *updateWatcher) boardChanged() {
	if w.cfg.Disabled || w.b.deps.TrackedItems == nil {
		return
	}
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.pending != nil {
		return
	}
	wait := max(w.cfg.MinGap-time.Since(w.lastRun), 0)
	w.pending = time.AfterFunc(wait, func() {
		w.mu.Lock()
		w.pending = nil
		w.mu.Unlock()
		w.b.runTracked(func() { w.run(w.b.ctx) })
	})
}

// run observes once; concurrent passes share a result.
func (w *updateWatcher) run(ctx context.Context) {
	if err := w.observe(ctx); err != nil && ctx.Err() == nil {
		slog.Warn("ade updates: observe", "scope", "ade", "err", err)
	}
}

func (w *updateWatcher) observe(ctx context.Context) error {
	_, err, _ := w.sf.Do("observe", func() (any, error) {
		w.runMu.Lock()
		defer w.runMu.Unlock()
		err := w.pass(ctx)
		w.mu.Lock()
		w.lastRun = time.Now()
		w.mu.Unlock()
		return nil, err
	})
	return err
}

type observation struct {
	taskID, key string
	snap        string
}

func (w *updateWatcher) pass(ctx context.Context) error {
	b := w.b
	store := b.deps.TrackedItems
	if store == nil {
		return nil
	}
	tasks, err := b.deps.Tasks.ListLive()
	if err != nil {
		return err
	}
	branches, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	existing, err := store.List()
	if err != nil {
		return err
	}
	prev := make(map[model.AdeTrackedKey]model.AdeTrackedItem, len(existing))
	for _, it := range existing {
		prev[model.AdeTrackedKey{TaskID: it.TaskID, ItemKey: it.ItemKey}] = it
	}

	live := make(map[string]model.AdeTask, len(tasks))
	for _, t := range tasks {
		live[t.ID] = t
	}
	created := make([]model.AdeTaskBranch, 0, len(branches))
	for _, br := range branches {
		if _, ok := live[br.TaskID]; ok && br.Name != "" {
			created = append(created, br)
		}
	}

	// wanted is every item to keep; observed the subset readable this pass.
	wanted := map[model.AdeTrackedKey]bool{}
	for _, br := range created {
		wanted[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "cr:" + br.ID}] = true
	}
	observed := w.crObservations(ctx, created, prev)

	obs := make([]model.AdeTrackedObservation, len(observed))
	for i, o := range observed {
		obs[i] = model.AdeTrackedObservation{TaskID: o.taskID, ItemKey: o.key, Snap: o.snap}
	}
	var deletes []model.AdeTrackedKey
	for k := range prev {
		if !wanted[k] {
			deletes = append(deletes, k)
		}
	}
	// The merge closure runs in a transaction and only collects; events follow after Observe.
	transitions := map[model.AdeTrackedKey]crTransition{}
	err = store.Observe(obs, deletes, func(old model.AdeTrackedItem, had bool, o model.AdeTrackedObservation) (model.AdeTrackedItem, bool) {
		if had && old.CurrentJSON == o.Snap {
			return old, false
		}
		if had {
			transitions[model.AdeTrackedKey{TaskID: o.TaskID, ItemKey: o.ItemKey}] = crTransition{prev: old.CurrentJSON, cur: o.Snap}
		}
		return model.AdeTrackedItem{TaskID: o.TaskID, ItemKey: o.ItemKey, CurrentJSON: o.Snap}, true
	})
	if err != nil {
		return err
	}
	b.recordCRTransitions(created, transitions)
	return nil
}

// crTransition is a tracked change request's snapshots before and after a pass.
type crTransition struct{ prev, cur string }

// recordCRTransitions writes pr.open, pr.merge and ci.change events for the change requests whose
// snapshot moved; a first observation is a baseline and has no transition.
func (b *TaskBoard) recordCRTransitions(created []model.AdeTaskBranch, transitions map[model.AdeTrackedKey]crTransition) {
	moved := map[string]bool{}
	for _, br := range created {
		tr, ok := transitions[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "cr:" + br.ID}]
		if !ok {
			continue
		}
		if !moved[br.CodeRepoID] {
			// A new or retargeted change request may name the row's base.
			moved[br.CodeRepoID] = true
			b.scheduleReconcile(br.CodeRepoID, "watch")
		}
		var snap updates.CRSnap
		if !updates.DecodeCR(tr.cur, &snap) {
			continue
		}
		d := eventData{BranchID: br.ID, Branch: br.Name, Number: snap.Number, Title: snap.Title}
		for _, concept := range updates.Transitions(tr.prev, tr.cur) {
			switch concept {
			case "opened":
				b.appendKiraEvent(br.TaskID, model.AdeEventPROpen, kiraActor, d, nil)
			case "merged":
				b.appendKiraEvent(br.TaskID, model.AdeEventPRMerge, kiraActor, d, nil)
			case "checksFailed", "checksPassed":
				ci := d
				ci.Status = adewire.CIPassed
				if concept == "checksFailed" {
					ci.Status = adewire.CIFailed
				}
				b.appendKiraEvent(br.TaskID, model.AdeEventCIChange, kiraActor, ci, func(p adewire.TimelineEvent) bool {
					return p.BranchID == br.ID && p.Status == ci.Status
				})
			}
		}
	}
}

// crObservations resolves change requests per repo; a host lookup not ok keeps previous snapshots.
func (w *updateWatcher) crObservations(ctx context.Context, created []model.AdeTaskBranch, prev map[model.AdeTrackedKey]model.AdeTrackedItem) []observation {
	repoIDs, byRepo := branchesByRepo(created)
	var mu sync.Mutex
	var out []observation
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, id := range repoIDs {
		g.Go(func() error {
			entry, err := w.b.openRepo(gctx, id)
			if err != nil {
				slog.Warn("ade updates: open repo", "scope", "ade", "repo", id, "err", err)
				return nil
			}
			rows := make([]observation, 0, len(byRepo[id]))
			for _, br := range byRepo[id] {
				if o, ok := crObservation(gctx, entry, br, prev); ok {
					rows = append(rows, o)
				}
			}
			mu.Lock()
			out = append(out, rows...)
			mu.Unlock()
			return nil
		})
	}
	_ = g.Wait() // per-repo failures keep the previous snapshots
	return out
}

// crObservation resolves one branch's change request; ok is false on a host lookup not ok.
func crObservation(ctx context.Context, entry *gitsession.RepoEntry, br model.AdeTaskBranch, prev map[model.AdeTrackedKey]model.AdeTrackedItem) (observation, bool) {
	res := entry.ResolveBranchChangeRequest(ctx, br.Name)
	if res.Kind != "ok" {
		return observation{}, false
	}
	snap := updates.CRSnap{}
	if len(res.ChangeRequests) > 0 {
		cr := res.ChangeRequests[0]
		snap = updates.CRSnap{
			Present: true, Number: cr.Number, State: cr.State, Title: cr.Title, HeadSha: cr.HeadSha,
			ReviewDecision: cr.ReviewDecision, ChecksState: cr.ChecksState,
			CommentCount: cr.CommentCount, Assignees: slices.Clone(cr.Assignees),
		}
		if old, ok := prev[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "cr:" + br.ID}]; ok {
			keepCRCounts(&snap, old)
		}
	}
	return observation{taskID: br.TaskID, key: "cr:" + br.ID, snap: snap.Encode()}, true
}

// keepCRCounts fills counts the fallback omits from the same CR's previous snapshot.
func keepCRCounts(snap *updates.CRSnap, old model.AdeTrackedItem) {
	var was updates.CRSnap
	if !updates.DecodeCR(old.CurrentJSON, &was) || !was.Present || was.Number != snap.Number {
		return
	}
	if snap.CommentCount == nil {
		snap.CommentCount = was.CommentCount
	}
	if snap.Assignees == nil {
		snap.Assignees = was.Assignees
	}
}
