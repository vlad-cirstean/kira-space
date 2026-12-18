package ade

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

type submitMode int

const (
	explicitPass submitMode = iota
	watchPass
)

// SubmitFiles walks the named paths (all when empty) as the calling session and returns each
// outcome; a watch pass leaves the last sync alone.
func (b *TaskBoard) SubmitFiles(ctx context.Context, taskID string, s detailsSession, paths []string, mode submitMode) (taskfiles.Result, error) {
	if b.files == nil {
		return taskfiles.Result{}, invalid("task files are off")
	}
	df := b.files
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	defer df.dropDisk(taskID)
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return taskfiles.Result{}, err
	}
	call := b.taskCallOf(tc)
	ctx = withDetailsSession(withTaskCall(ctx, call), s)
	sess := taskfiles.Session{Key: s.key, Role: s.role, Step: fileSlug(cmpNonEmpty(s.step, call.step))}
	res, err := df.svc.Submit(ctx, taskfiles.Request{TaskID: taskID, Paths: paths, Session: sess})
	if err != nil {
		return res, err
	}
	errsMoved := false
	if s.role.Agent() {
		errsMoved = df.recordFileErrors(taskID, paths, res)
		errsMoved = b.pruneGoneFileErrors(taskID) || errsMoved
	}
	if mode == watchPass && !errsMoved && !res.Touched() {
		return res, nil
	}
	b.mirrorTask(taskID, mirrorOpts{})
	if errsMoved {
		b.markStateDirty(taskID, true)
	}
	b.notifyBoardNow(taskChanged(taskID))
	return res, nil
}

// recordFileErrors keeps invalid agent-write results for state.yaml, dropping paths a
// later result settled.
func (df *detailsFiles) recordFileErrors(taskID string, named []string, res taskfiles.Result) bool {
	df.mu.Lock()
	defer df.mu.Unlock()
	m := df.fileErrs[taskID]
	moved := false
	seen := map[string]bool{}
	for _, f := range res.Files {
		if f.Path == "" {
			continue
		}
		seen[f.Path] = true
		switch f.Status {
		case taskfiles.StatusInvalid:
			if store.ValidRel(strings.TrimSuffix(f.Path, "/")) != nil {
				continue
			}
			if m == nil {
				m = map[string]fileError{}
				df.fileErrs[taskID] = m
			}
			next := fileError{line: f.Line, msg: strings.TrimPrefix(f.Message, f.Path+": ")}
			if m[f.Path] != next {
				m[f.Path], moved = next, true
			}
		case taskfiles.StatusRestored:
		default:
			if _, ok := m[f.Path]; ok {
				delete(m, f.Path)
				moved = true
			}
		}
	}
	for _, p := range named {
		if _, ok := m[p]; ok && !seen[p] {
			delete(m, p)
			moved = true
		}
	}
	return moved
}

// pruneGoneFileErrors drops entries of paths neither on disk nor indexed: the agent renamed or
// removed them.
func (b *TaskBoard) pruneGoneFileErrors(taskID string) bool {
	df := b.files
	df.mu.Lock()
	paths := make([]string, 0, len(df.fileErrs[taskID]))
	for p := range df.fileErrs[taskID] {
		paths = append(paths, p)
	}
	df.mu.Unlock()
	if len(paths) == 0 {
		return false
	}
	rows, rerr := df.idx.Files(taskID)
	if rerr != nil {
		return false
	}
	indexed := make(map[string]bool, len(rows))
	for _, r := range rows {
		indexed[r.RelPath] = true
	}
	var gone []string
	for _, p := range paths {
		rel := strings.TrimSuffix(p, "/")
		if indexed[p] || indexed[rel] {
			continue
		}
		if df.folderHas(b.ctx, taskID, rel) {
			continue
		}
		gone = append(gone, p)
	}
	if len(gone) == 0 {
		return false
	}
	df.mu.Lock()
	defer df.mu.Unlock()
	for _, p := range gone {
		delete(df.fileErrs[taskID], p)
	}
	return true
}

func (df *detailsFiles) fileErrorsOf(taskID string) []stateFileError {
	df.mu.Lock()
	defer df.mu.Unlock()
	out := make([]stateFileError, 0, len(df.fileErrs[taskID]))
	for p, e := range df.fileErrs[taskID] {
		out = append(out, stateFileError{Path: p, Line: e.line, Error: e.msg})
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Path < out[j].Path })
	return out
}

// hasFileError reports whether path has an open agent error; the disk banner skips it.
func (df *detailsFiles) hasFileError(taskID, path string) bool {
	df.mu.Lock()
	defer df.mu.Unlock()
	_, ok := df.fileErrs[taskID][path]
	return ok
}

func (b *TaskBoard) clearFileErrors(taskID string) {
	df := b.files
	if df == nil {
		return
	}
	df.mu.Lock()
	_, had := df.fileErrs[taskID]
	delete(df.fileErrs, taskID)
	df.mu.Unlock()
	if had {
		b.markStateDirty(taskID, true)
		b.notifyBoardNow(taskChanged(taskID))
	}
}

// SyncTaskFiles applies the agent edits the watcher saw.
func (b *TaskBoard) SyncTaskFiles(ctx context.Context, call agentmcp.SpaceCall, rels []string) (string, error) {
	df := b.files
	if df == nil {
		return "", nil
	}
	defer df.dropDisk(call.TaskID)
	rows, err := df.idx.Files(call.TaskID)
	if err != nil {
		return "", err
	}
	indexed := make(map[string]bool, len(rows))
	for _, r := range rows {
		indexed[r.RelPath] = true
	}
	var kept []string
	for _, rel := range rels {
		if slices.Contains(kept, rel) {
			continue
		}
		if indexed[rel] || df.folderHas(ctx, call.TaskID, rel) {
			kept = append(kept, rel)
		}
	}
	if len(kept) == 0 {
		if b.pruneGoneFileErrors(call.TaskID) {
			b.markStateDirty(call.TaskID, true)
			b.notifyBoardNow(taskChanged(call.TaskID))
		}
		return "", nil
	}
	sort.Strings(kept)
	res, err := b.SubmitFiles(ctx, call.TaskID, b.submitSession(call), kept, watchPass)
	if err != nil {
		return "", err
	}
	return submitReply(res), nil
}

// DiskChanges lists task-folder files that differ from the accepted copy, with a diff per text
// file; it stats, reading only changed files.
func (b *TaskBoard) DiskChanges(ctx context.Context, taskID string) ([]adewire.DiskChange, error) {
	df := b.files
	if df == nil {
		return nil, nil
	}
	mu := b.taskMu(taskID)
	if !mu.TryLock() {
		// A task op holds the lock: answer its last result; with none cached, wait for a real
		// answer.
		if last, ok := df.lastDisk(taskID); ok {
			return last, nil
		}
		mu.Lock()
	}
	defer mu.Unlock()
	gen := df.diskGeneration(taskID)
	paths, err := df.svc.Changed(b.ctxWithTask(ctx, taskID), taskID)
	if err != nil {
		return nil, err
	}
	st, err := df.open(taskID)
	if err != nil {
		return nil, err
	}
	rows, err := df.idx.Files(taskID)
	if err != nil {
		return nil, err
	}
	byRel := map[string]string{}
	for _, r := range rows {
		byRel[r.RelPath] = r.Problem
	}
	h := &detailsHandlers{b: b, df: df}
	out := make([]adewire.DiskChange, 0, len(paths))
	for _, p := range paths {
		c := taskfiles.Classify(p)
		if c.Kind == taskfiles.KindIgnored || df.hasFileError(taskID, p) {
			continue
		}
		dc := adewire.DiskChange{Path: p, Kind: string(c.Kind), Problem: byRel[p]}
		raw, _, rerr := st.Read(ctx, p, taskfiles.MaxBytes(c.Kind, p))
		var accepted []byte
		_ = df.idx.InTx(func(tx taskfiles.Tx) error {
			accepted, _, _ = h.Render(ctx, tx, taskID, p, c)
			return nil
		})
		binary := c.Kind == taskfiles.KindProofImage
		switch {
		case binary && errors.Is(rerr, store.ErrNotExist):
			dc.State = "missing"
		case binary && len(accepted) == 0:
			dc.State = "new"
		case binary:
			dc.State = "edited"
		case errors.Is(rerr, store.ErrNotExist):
			dc.State = "missing"
			dc.Diff = taskfiles.TextDiff(p, string(accepted), "")
		case rerr != nil:
			dc.State, dc.Problem = "edited", rerr.Error()
		case len(accepted) == 0:
			dc.State, dc.Diff = "new", taskfiles.TextDiff(p, "", string(raw))
		default:
			dc.State, dc.Diff = "edited", taskfiles.TextDiff(p, string(accepted), string(raw))
		}
		out = append(out, dc)
	}
	df.storeDisk(taskID, out, gen)
	return out, nil
}

func (df *detailsFiles) lastDisk(taskID string) ([]adewire.DiskChange, bool) {
	df.diskMu.Lock()
	defer df.diskMu.Unlock()
	last, ok := df.disk[taskID]
	return slices.Clone(last), ok
}

func (df *detailsFiles) diskGeneration(taskID string) uint64 {
	df.diskMu.Lock()
	defer df.diskMu.Unlock()
	return df.diskGen[taskID]
}

func (df *detailsFiles) storeDisk(taskID string, out []adewire.DiskChange, gen uint64) {
	df.diskMu.Lock()
	defer df.diskMu.Unlock()
	if df.diskGen[taskID] == gen {
		df.disk[taskID] = slices.Clone(out)
	}
}

// dropDisk forgets the last DiskChanges answer after a write, so a cached answer is never older
// than Kira's last write.
func (df *detailsFiles) dropDisk(taskID string) {
	df.diskMu.Lock()
	defer df.diskMu.Unlock()
	df.diskGen[taskID]++
	delete(df.disk, taskID)
}

// AcceptDisk makes the named changes (all if empty) the accepted copy; Kira-written files are
// restored instead.
func (b *TaskBoard) AcceptDisk(ctx context.Context, taskID string, paths []string) error {
	return b.resolveDisk(ctx, taskID, paths, true)
}

func (b *TaskBoard) DiscardDisk(ctx context.Context, taskID string, paths []string) error {
	return b.resolveDisk(ctx, taskID, paths, false)
}

func (b *TaskBoard) resolveDisk(ctx context.Context, taskID string, paths []string, accept bool) error {
	df := b.files
	if df == nil {
		return nil
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	defer df.dropDisk(taskID)
	if len(paths) == 0 {
		var err error
		if paths, err = df.svc.Changed(ctx, taskID); err != nil {
			return err
		}
		// "All" leaves files an agent error holds; naming a path overrides.
		paths = slices.DeleteFunc(paths, func(p string) bool {
			df.mu.Lock()
			defer df.mu.Unlock()
			_, errored := df.fileErrs[taskID][p]
			return errored
		})
	}
	ctx = withDetailsSession(b.ctxWithTask(ctx, taskID), detailsSession{role: taskfiles.RoleUser})
	var errs []error
	errsCleared := false
	for _, p := range paths {
		c := taskfiles.Classify(p)
		if c.Kind == taskfiles.KindIgnored {
			continue
		}
		var err error
		if accept && !c.Kind.KiraOwned() {
			err = df.svc.Adopt(ctx, taskID, p, string(taskfiles.RoleUser))
		} else {
			err = df.svc.Restore(ctx, taskID, p)
		}
		if err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", p, err))
			continue
		}
		df.mu.Lock()
		if _, ok := df.fileErrs[taskID][p]; ok {
			delete(df.fileErrs[taskID], p)
			errsCleared = true
		}
		df.mu.Unlock()
	}
	if errsCleared {
		b.markStateDirty(taskID, true)
	}
	b.mirrorTask(taskID, userMirror)
	b.notifyBoardNow(taskChanged(taskID))
	return errors.Join(errs...)
}

// TaskFolder is the path of the task's folder on this machine. A host task's folder is in its host
// and has no such path: the named refusal.
func (b *TaskBoard) TaskFolder(taskID string) (string, error) {
	if b.files == nil {
		return "", nil
	}
	st, err := b.files.open(taskID)
	if err != nil {
		return "", err
	}
	r, ok := st.(store.Rooted)
	if !ok {
		return "", notOnHost("Opening the task folder")
	}
	return r.Root(), nil
}

// folderHas reports whether rel exists in the task's folder; a link counts, since submit names it.
func (df *detailsFiles) folderHas(ctx context.Context, taskID, rel string) bool {
	st, err := df.openCtx(ctx, taskID)
	if err != nil {
		return false
	}
	_, err = st.Stat(ctx, rel)
	return err == nil || errors.Is(err, store.ErrUnsafe)
}
