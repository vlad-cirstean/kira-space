package ade

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"log/slog"
	"slices"
	"strconv"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adeflow"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Tasks follow the live workflow until their first run, session or step move snapshots it.

// workflowHash hashes the canonical JSON adeflow.Reader records.
func workflowHash(js []byte) string {
	sum := sha256.Sum256(js)
	return hex.EncodeToString(sum[:])
}

// wfMemoCap bounds decoded snapshots kept: one per distinct board snapshot.
const wfMemoCap = 256

type wfMemoEntry struct {
	wf     adewire.Workflow
	rehash string
}

func newWorkflowMemo() *ttlcache.Cache[string, wfMemoEntry] {
	c := ttlcache.New[string, wfMemoEntry](ttlcache.WithCapacity[string, wfMemoEntry](wfMemoCap))
	return c
}

// workflow returns a copy to reorder or replace steps in; map and slice step fields stay shared,
// read-only.
func (e wfMemoEntry) workflow() adewire.Workflow {
	wf := e.wf
	wf.Steps = slices.Clone(e.wf.Steps)
	return wf
}

// decodedSnapshot decodes a started task's snapshot, memoised by hash and length; unreadable ones
// are not memoised.
func (b *TaskBoard) decodedSnapshot(t model.AdeTask) (wfMemoEntry, bool) {
	key := ""
	if t.WorkflowHash != "" {
		key = t.WorkflowHash + ":" + strconv.Itoa(len(t.WorkflowJSON))
		if it := b.wfMemo.Get(key); it != nil {
			e := it.Value()
			return e, true
		}
	}
	var wf adewire.Workflow
	if err := json.Unmarshal([]byte(t.WorkflowJSON), &wf); err != nil {
		slog.Warn("ade: unreadable workflow snapshot", "scope", "ade", "task", t.ID, "err", err)
		return wfMemoEntry{}, false
	}
	e := wfMemoEntry{wf: wf, rehash: t.WorkflowHash}
	if js, err := adeflow.SnapshotJSON(wf); err == nil {
		// Compare re-marshalled, so a wire field added since the task started is no edit.
		e.rehash = workflowHash(js)
	}
	if key != "" {
		b.wfMemo.Set(key, e, ttlcache.DefaultTTL)
	}
	return e, true
}

// taskWorkflow returns the task's snapshot once started, else the live file.
func (b *TaskBoard) taskWorkflow(t model.AdeTask) (adewire.Workflow, bool) {
	if t.WorkflowJSON != "" {
		e, ok := b.decodedSnapshot(t)
		if !ok {
			return adewire.Workflow{}, false
		}
		return e.workflow(), true
	}
	if t.WorkflowID == "" || b.deps.Workflows == nil {
		return adewire.Workflow{}, false
	}
	return b.deps.Workflows.Get(t.WorkflowID)
}

// snapshotWorkflow stores the effective workflow on a task without one; task mutex held.
func (b *TaskBoard) snapshotWorkflow(t *model.AdeTask) error {
	if t.WorkflowID == "" || t.WorkflowJSON != "" || b.deps.Workflows == nil {
		return nil
	}
	wf, ok := b.deps.Workflows.Get(t.WorkflowID)
	if !ok {
		return invalid("workflow %q is not available", t.WorkflowID)
	}
	js, err := adeflow.SnapshotJSON(wf)
	if err != nil {
		return err
	}
	hash := workflowHash(js)
	if err := b.deps.Tasks.SetWorkflowSnapshot(t.ID, string(js), hash); err != nil {
		return err
	}
	t.WorkflowJSON, t.WorkflowHash = string(js), hash
	b.notifyBoardWith(taskChanged(t.ID))
	return nil
}

// liveInfo is a live workflow as an unstarted task sees it: content hash and entry step.
type liveInfo struct {
	hash, first string
	ok          bool
}

// decorateTask fills workflow-dependent wire fields; live is the caller's memoised id lookup.
func (b *TaskBoard) decorateTask(out *adewire.Task, t model.AdeTask, live func(id string) liveInfo) {
	li := live(t.WorkflowID)
	if t.WorkflowJSON == "" {
		if li.ok {
			out.EntryStepID = li.first
		}
		return
	}
	e, ok := b.decodedSnapshot(t)
	if !ok {
		return
	}
	wf := e.workflow()
	for i := range wf.Steps {
		if wf.Steps[i].Settings == nil {
			wf.Steps[i].Settings = map[string]map[string]string{}
		}
	}
	out.Workflow = &wf
	if li.ok {
		out.WorkflowOutdated = li.hash != e.rehash
	}
}

// liveWorkflows returns a memoised id lookup of live workflows.
func (b *TaskBoard) liveWorkflows() func(id string) liveInfo {
	seen := map[string]liveInfo{}
	return func(id string) liveInfo {
		if e, hit := seen[id]; hit {
			return e
		}
		var e liveInfo
		if b.deps.Workflows != nil && id != "" {
			if wf, ok := b.deps.Workflows.Get(id); ok {
				if js, err := adeflow.SnapshotJSON(wf); err == nil {
					e = liveInfo{hash: workflowHash(js), ok: true}
					if i, has := firstStep(wf); has {
						e.first = wf.Steps[i].ID
					}
				}
			}
		}
		seen[id] = e
		return e
	}
}
