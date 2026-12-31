package ade

import (
	"context"
	"log/slog"
	"maps"
	"sync"
	"time"

	"golang.org/x/sync/errgroup"
	"golang.org/x/sync/singleflight"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/crsnap"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Defaults for CRWatchConfig's zero fields.
const (
	defaultCRWatchMinGap   = 30 * time.Second
	defaultCRWatchInterval = 5 * time.Minute
)

// CRWatchConfig tunes the change request watcher; zero durations take defaults.
type CRWatchConfig struct {
	// Disabled turns off board-change and timer triggers; Refresh still observes.
	Disabled bool
	// MinGap is the least time between board-change passes.
	MinGap time.Duration
	// Interval is the timer period.
	Interval time.Duration
}

func (c CRWatchConfig) withDefaults() CRWatchConfig {
	if c.MinGap <= 0 {
		c.MinGap = defaultCRWatchMinGap
	}
	if c.Interval <= 0 {
		c.Interval = defaultCRWatchInterval
	}
	return c
}

// crWatcher compares each task branch's change request and conflict state against their last
// snapshots in ade_tracked_items.
type crWatcher struct {
	b   *TaskBoard
	cfg CRWatchConfig

	runMu sync.Mutex // serializes passes
	sf    singleflight.Group

	mu      sync.Mutex // guards the fields below
	lastRun time.Time
	timer   *time.Timer
	pending *time.Timer // the board-change trigger waiting out MinGap

	// watching is the repos whose pending checks are watched; guarded by runMu.
	watching map[string]bool
}

func newCRWatcher(b *TaskBoard, cfg CRWatchConfig) *crWatcher {
	return &crWatcher{b: b, cfg: cfg.withDefaults()}
}

func (w *crWatcher) start() {
	if w.cfg.Disabled || w.b.deps.TrackedItems == nil {
		return
	}
	w.b.goTracked(func() { w.run(w.b.ctx) })
	w.mu.Lock()
	defer w.mu.Unlock()
	w.timer = time.AfterFunc(w.cfg.Interval, w.tick)
}

func (w *crWatcher) tick() {
	w.b.runTracked(func() { w.run(w.b.ctx) })
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.b.ctx.Err() == nil {
		w.timer = time.AfterFunc(w.cfg.Interval, w.tick)
	}
}

func (w *crWatcher) close() {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.timer != nil {
		w.timer.Stop()
	}
	if w.pending != nil {
		w.pending.Stop()
	}
}

func (w *crWatcher) boardChanged() {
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
func (w *crWatcher) run(ctx context.Context) {
	if err := w.observe(ctx); err != nil && ctx.Err() == nil {
		slog.Warn("ade crwatch: observe", "scope", "ade", "err", err)
	}
}

func (w *crWatcher) observe(ctx context.Context) error {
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

func (w *crWatcher) pass(ctx context.Context) error {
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

	// wakeable are the rows Kira still sends notices about.
	wakeable := map[string]bool{}
	for _, br := range created {
		if task := live[br.TaskID]; wakes(task, br) {
			wakeable[br.ID] = true
		}
	}

	// wanted is every item to keep; observed the subset readable this pass.
	wanted := map[model.AdeTrackedKey]bool{}
	for _, br := range created {
		wanted[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "cr:" + br.ID}] = true
		wanted[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "rebase:" + br.ID}] = true
	}
	observed := append(w.crObservations(ctx, created), b.conflictObservations(ctx, created)...)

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
	snaps := make(map[model.AdeTrackedKey]string, len(prev))
	for k, it := range prev {
		snaps[k] = it.CurrentJSON
	}
	for _, o := range observed {
		snaps[model.AdeTrackedKey{TaskID: o.taskID, ItemKey: o.key}] = o.snap
	}
	b.wakeConflicts(created, transitions, snaps)
	if err := b.dropEndedNotices(snaps, wakeable); err != nil {
		slog.Warn("ade crwatch: drop ended notices", "scope", "ade", "err", err)
	}
	b.readdressNotices()
	w.followChecks(ctx, created, snaps)
	// A pass fills the change request cache of a repo without an index; nothing else says so.
	b.markAllStateDirty()
	return nil
}

// followChecks has each repo read pending checks fast while a running agent's change request has
// them or awaits them, and stops it otherwise, a repo that left the board included.
func (w *crWatcher) followChecks(ctx context.Context, created []model.AdeTaskBranch, snaps map[model.AdeTrackedKey]string) {
	want := map[string]bool{}
	for _, br := range created {
		var snap crsnap.CRSnap
		if !crsnap.DecodeCR(snaps[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "cr:" + br.ID}], &snap) ||
			!snap.Live() || !w.b.agentLive(br.TaskID) {
			continue
		}
		if snap.ChecksRunning() {
			want[br.CodeRepoID] = true
			continue
		}
		// An open failure here is logged by the loop below only for a repo it follows.
		if entry, err := w.b.openRepo(ctx, br.CodeRepoID); err == nil && entry.ChecksAwaited(snap.Number) {
			want[br.CodeRepoID] = true
		}
	}
	all := maps.Clone(want)
	maps.Copy(all, w.watching)
	for id := range all {
		entry, err := w.b.openRepo(ctx, id)
		if err != nil {
			slog.Warn("ade crwatch: watch checks", "scope", "ade", "repo", id, "err", err)
			continue
		}
		entry.FollowChecks(want[id])
	}
	w.watching = want
}

// prChangeStatus maps a change request transition to its pr.change Status.
var prChangeStatus = map[string]string{
	"closed": adewire.PRClosed, "approved": adewire.PRApproved, "changesRequested": adewire.PRChangesRequested,
}

// crTransition is a tracked change request's snapshots before and after a pass.
type crTransition struct{ prev, cur string }

// recordCRTransitions writes pr.open, pr.merge, pr.change and ci.change events for the change
// requests whose snapshot moved; a first observation is a baseline and has no transition.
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
		var snap crsnap.CRSnap
		if !crsnap.DecodeCR(tr.cur, &snap) {
			continue
		}
		d := eventData{BranchID: br.ID, Branch: br.Name, Number: snap.Number, Title: snap.Title}
		for _, concept := range crsnap.Transitions(tr.prev, tr.cur) {
			switch concept {
			case "opened":
				b.appendKiraEvent(br.TaskID, model.AdeEventPROpen, kiraActor, d, nil)
			case "merged":
				b.appendKiraEvent(br.TaskID, model.AdeEventPRMerge, kiraActor, d, nil)
			case "closed", "approved", "changesRequested":
				pc := d
				pc.Status = prChangeStatus[concept]
				b.appendKiraEvent(br.TaskID, model.AdeEventPRChange, kiraActor, pc, func(p adewire.TimelineEvent) bool {
					return p.BranchID == br.ID && p.Status == pc.Status
				})
			case "checksFailed", "checksPassed":
				ci := d
				ci.Status = adewire.CIPassed
				if concept == "checksFailed" {
					ci.Status = adewire.CIFailed
				}
				ci.Head = snap.Head
				b.appendKiraEvent(br.TaskID, model.AdeEventCIChange, kiraActor, ci, func(p adewire.TimelineEvent) bool {
					return p.BranchID == br.ID && p.Status == ci.Status && p.Head == ci.Head
				})
			}
			if kind := wakeOfTransition[concept]; kind != "" && snap.Live() {
				b.repoWake(br, kind)
			}
		}
	}
}

// crObservations resolves change requests per repo; a host lookup not ok keeps previous snapshots.
func (w *crWatcher) crObservations(ctx context.Context, created []model.AdeTaskBranch) []observation {
	repoIDs, byRepo := branchesByRepo(created)
	var mu sync.Mutex
	var out []observation
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, id := range repoIDs {
		g.Go(func() error {
			entry, err := w.b.openRepo(gctx, id)
			if err != nil {
				slog.Warn("ade crwatch: open repo", "scope", "ade", "repo", id, "err", err)
				return nil
			}
			rows := make([]observation, 0, len(byRepo[id]))
			for _, br := range byRepo[id] {
				if o, ok := crObservation(gctx, entry, br); ok {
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
func crObservation(ctx context.Context, entry *gitsession.RepoEntry, br model.AdeTaskBranch) (observation, bool) {
	res := entry.ResolveBranchChangeRequest(ctx, br.Name)
	if res.Kind != "ok" {
		return observation{}, false
	}
	snap := crsnap.CRSnap{}
	if len(res.ChangeRequests) > 0 {
		cr := res.ChangeRequests[0]
		snap = crsnap.CRSnap{Present: true, Number: cr.Number, State: cr.State, Title: cr.Title, ChecksState: cr.ChecksState,
			ReviewDecision: cr.ReviewDecision, Head: cr.HeadSha,
		}
	}
	return observation{taskID: br.TaskID, key: "cr:" + br.ID, snap: snap.Encode()}, true
}
