package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"slices"
	"strconv"
	"strings"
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

// UpdatesConfig tunes the item watcher; zero durations take defaults.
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

// updateWatcher compares tracked items against last seen, snapshotting both in ade_tracked_items.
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
	w.b.goTracked(func() { w.run(w.b.ctx, false) })
	w.mu.Lock()
	defer w.mu.Unlock()
	w.timer = time.AfterFunc(w.cfg.Interval, w.tick)
}

func (w *updateWatcher) tick() {
	w.b.runTracked(func() { w.run(w.b.ctx, false) })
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
		w.b.runTracked(func() { w.run(w.b.ctx, false) })
	})
}

// run observes once; concurrent passes of one kind share a result.
func (w *updateWatcher) run(ctx context.Context, fresh bool) {
	if err := w.observe(ctx, fresh); err != nil && ctx.Err() == nil {
		slog.Warn("ade updates: observe", "scope", "ade", "err", err)
	}
}

func (w *updateWatcher) observe(ctx context.Context, fresh bool) error {
	key := "observe"
	if fresh {
		key = "observe-fresh"
	}
	_, err, _ := w.sf.Do(key, func() (any, error) {
		w.runMu.Lock()
		defer w.runMu.Unlock()
		err := w.pass(ctx, fresh)
		w.mu.Lock()
		w.lastRun = time.Now()
		w.mu.Unlock()
		return nil, err
	})
	return err
}

type observation struct {
	taskID, key, kind string
	snap              string
}

func (w *updateWatcher) pass(ctx context.Context, fresh bool) error {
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
		wanted[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "branch:" + br.ID}] = true
	}
	observed := make([]observation, 0, 2*len(created))
	observed = append(observed, w.branchObservations(ctx, fresh, created, prev)...)
	observed = append(observed, w.crObservations(ctx, created, prev)...)

	now := b.deps.Now().UnixMilli()
	obs := make([]model.AdeTrackedObservation, len(observed))
	for i, o := range observed {
		obs[i] = model.AdeTrackedObservation{TaskID: o.taskID, ItemKey: o.key, Kind: o.kind, Snap: o.snap}
	}
	var deletes []model.AdeTrackedKey
	for k := range prev {
		if !wanted[k] {
			deletes = append(deletes, k)
		}
	}
	// The merge closure runs in a transaction and only collects; events follow after Observe.
	transitions := map[model.AdeTrackedKey]crTransition{}
	changed, err := store.Observe(obs, deletes, func(old model.AdeTrackedItem, had bool, o model.AdeTrackedObservation) (model.AdeTrackedItem, bool) {
		if had && o.Kind == updates.KindChangeRequest && old.CurrentJSON != o.Snap {
			transitions[model.AdeTrackedKey{TaskID: o.TaskID, ItemKey: o.ItemKey}] = crTransition{prev: old.CurrentJSON, cur: o.Snap}
		}
		return mergeObservation(old, had, o, now)
	})
	if err != nil {
		return err
	}
	b.recordCRTransitions(created, transitions)
	if changed {
		b.notifyUpdates()
	}
	return nil
}

// mergeObservation decides the row an observation writes against the stored one; seen columns come
// from the stored row, so a mark-seen made during the pass survives.
func mergeObservation(old model.AdeTrackedItem, had bool, o model.AdeTrackedObservation, now int64) (model.AdeTrackedItem, bool) {
	if !had {
		return model.AdeTrackedItem{
			TaskID: o.TaskID, ItemKey: o.ItemKey, Kind: o.Kind, SeenJSON: o.Snap, CurrentJSON: o.Snap, SeenAt: now, ObservedAt: now,
		}, true
	}
	if old.CurrentJSON == o.Snap {
		return old, false
	}
	it := old
	it.CurrentJSON, it.ObservedAt = o.Snap, now
	ch := updates.Diff(o.Kind, old.SeenJSON, o.Snap)
	switch {
	case ch.Reset:
		it.SeenJSON, it.SeenAt, it.ChangedAt = o.Snap, now, 0
	case len(ch.Concepts) == 0:
		it.ChangedAt = 0
	default:
		it.ChangedAt = now
	}
	return it, true
}

// crTransition is a tracked change request's snapshots before and after a pass.
type crTransition struct{ prev, cur string }

// recordCRTransitions writes pr.open, pr.merge and ci.change events for the change requests whose
// snapshot moved; a first observation is a baseline and has no transition. Other concepts stay
// tracked updates.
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
		for _, concept := range updates.Diff(updates.KindChangeRequest, tr.prev, tr.cur).Concepts {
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

func (b *TaskBoard) notifyUpdates() {
	if b.deps.OnUpdates != nil {
		b.deps.OnUpdates()
	}
}

// branchObservations reads branch facts; a running conflict check keeps the previous value.
func (w *updateWatcher) branchObservations(ctx context.Context, fresh bool, created []model.AdeTaskBranch, prev map[model.AdeTrackedKey]model.AdeTrackedItem) []observation {
	if len(created) == 0 {
		return nil
	}
	// A pass reads the kept snapshot while nothing invalidated it; a refresh rebuilds.
	board, current, ok := w.b.boardLatest()
	if fresh || !ok || !current {
		var err error
		if board, err = w.b.Board(ctx); err != nil {
			slog.Warn("ade updates: board", "scope", "ade", "err", err)
			return nil
		}
	}
	byID := make(map[string]adewire.Branch, len(board.Branches))
	for _, br := range board.Branches {
		byID[br.ID] = br
	}
	var out []observation
	for _, tb := range created {
		br, ok := byID[tb.ID]
		if !ok {
			continue
		}
		snap := updates.BranchSnap{
			Tip: br.Tip, Behind: br.Behind, UpstreamBehind: br.UpstreamBehind, Merged: br.MergedIntoMain,
			Deployments: make(map[string]string, len(br.Deployments)),
		}
		for _, d := range br.Deployments {
			snap.Deployments[d.Env] = d.Status
		}
		if br.ConflictCheck == "done" {
			snap.ConflictsKnown, snap.Conflicts = true, slices.Clone(br.ConflictsIfRebased)
		} else if old, ok := prev[model.AdeTrackedKey{TaskID: tb.TaskID, ItemKey: "branch:" + tb.ID}]; ok {
			var was updates.BranchSnap
			if updates.DecodeBranch(old.CurrentJSON, &was) {
				snap.ConflictsKnown, snap.Conflicts = was.ConflictsKnown, was.Conflicts
			}
		}
		out = append(out, observation{taskID: tb.TaskID, key: "branch:" + tb.ID, kind: updates.KindBranch, snap: snap.Encode()})
	}
	return out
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
	return observation{taskID: br.TaskID, key: "cr:" + br.ID, kind: updates.KindChangeRequest, snap: snap.Encode()}, true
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

// TrackedUpdates returns items whose snapshot differs from the seen one; the renderer filters by
// user setting.
func (b *TaskBoard) TrackedUpdates(_ context.Context) (adewire.TrackedUpdatesResult, error) {
	out := adewire.TrackedUpdatesResult{Updates: []adewire.TrackedUpdate{}}
	if b.deps.TrackedItems == nil {
		return out, nil
	}
	rows, err := b.deps.TrackedItems.List()
	if err != nil {
		return out, err
	}
	branches, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return out, err
	}
	names := make(map[string]model.AdeTaskBranch, len(branches))
	for _, br := range branches {
		names[br.ID] = br
	}
	for _, row := range rows {
		if row.SeenJSON == row.CurrentJSON {
			continue
		}
		ch := updates.Diff(row.Kind, row.SeenJSON, row.CurrentJSON)
		if len(ch.Concepts) == 0 {
			continue
		}
		u := adewire.TrackedUpdate{
			TaskID: row.TaskID, ItemKey: row.ItemKey, Kind: row.Kind, Concepts: ch.Concepts,
			Counts: map[string]int{}, ChangedAt: row.ChangedAt, ObservedAt: row.ObservedAt,
		}
		maps.Copy(u.Counts, ch.Counts)
		switch row.Kind {
		case updates.KindChangeRequest:
			var s updates.CRSnap
			updates.DecodeCR(row.CurrentJSON, &s)
			u.BranchID = strings.TrimPrefix(row.ItemKey, "cr:")
			u.Label = "#" + strconv.Itoa(s.Number)
		case updates.KindBranch:
			u.BranchID = strings.TrimPrefix(row.ItemKey, "branch:")
			br, ok := names[u.BranchID]
			if !ok {
				continue
			}
			u.Label = br.Name
		}
		out.Updates = append(out.Updates, u)
	}
	return out, nil
}

// MarkTrackedSeen marks the given items of a task (none = all) as seen.
func (b *TaskBoard) MarkTrackedSeen(_ context.Context, args adewire.MarkTrackedSeenArgs) error {
	if b.deps.TrackedItems == nil {
		return errors.New("ade: tracked items store is not configured")
	}
	changed, err := b.deps.TrackedItems.MarkSeen(args.TaskID, args.ItemKeys, args.ObservedAt, b.deps.Now().UnixMilli())
	if err != nil {
		return fmt.Errorf("ade: mark tracked items seen: %w", err)
	}
	if changed {
		b.notifyUpdates()
	}
	return nil
}
