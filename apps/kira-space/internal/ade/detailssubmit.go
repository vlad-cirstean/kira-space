package ade

import (
	"context"
	"errors"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// SubmitFiles walks the named paths (all when empty) as the calling session and returns each
// outcome.
func (b *TaskBoard) SubmitFiles(ctx context.Context, taskID string, s detailsSession, paths []string) (taskfiles.Result, error) {
	if b.files == nil {
		return taskfiles.Result{}, invalid("task files are off")
	}
	df := b.files
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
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
	if !errsMoved && !res.Touched() {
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

// reportUnapplied names in state.yaml the saves no agent is credited with.
func (b *TaskBoard) reportUnapplied(ctx context.Context, taskID string, paths []string) error {
	df := b.files
	if df == nil {
		return nil
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	res, err := df.svc.Unapplied(ctx, taskID, paths)
	if err != nil {
		return err
	}
	moved := df.recordFileErrors(taskID, paths, taskfiles.Result{Files: res})
	moved = b.pruneGoneFileErrors(taskID) || moved
	if moved {
		b.markStateDirty(taskID, true)
		b.notifyBoardNow(taskChanged(taskID))
	}
	return nil
}

// SyncTaskFiles applies the agent edits the watcher saw.
func (b *TaskBoard) SyncTaskFiles(ctx context.Context, call agentmcp.SpaceCall, rels []string) (string, error) {
	df := b.files
	if df == nil {
		return "", nil
	}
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
	res, err := b.SubmitFiles(ctx, call.TaskID, b.submitSession(call), kept)
	if err != nil {
		return "", err
	}
	return submitReply(res), nil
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
