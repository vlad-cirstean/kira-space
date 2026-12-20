package ade

import (
	"context"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/prompts"
)

// An agent asks the user to approve something; its tool call blocks, lock-free, until answered,
// timed out or abandoned.

type requestVerdict int

const (
	requestApproved requestVerdict = iota
	requestDenied
	requestTimedOut
	requestAbandoned
)

type agentRequest struct {
	ref    string
	kind   string
	taskID string
	rows   []string // branch ids the request is about
	item   approvals.Item
	result chan requestVerdict // buffered 1: the one resolver never blocks
}

// agentRequests holds open requests; items open and close under mu so a fast answer cannot
// precede opening.
type agentRequests struct {
	mu   sync.Mutex
	byID map[string]*agentRequest
}

// agentRequestOwner answers the approvals items of one request kind; the item has no options.
type agentRequestOwner struct {
	b    *TaskBoard
	kind string
}

// Answer approves or denies.
func (o agentRequestOwner) Answer(ref string, a approvals.Answer) error {
	v := requestDenied
	if a.Approve {
		v = requestApproved
	}
	if !o.b.resolveAgentRequest(o.kind, ref, v) {
		return ipcerr.NotFoundNamed("approval")
	}
	return nil
}

func (b *TaskBoard) agentRequestWait() time.Duration {
	if b.deps.TaskRequestWait > 0 {
		return b.deps.TaskRequestWait
	}
	return prompts.AnswerWait
}

func agentItemID(kind, ref string) string { return kind + ":" + ref }

// openAgentRequest queues the item `fill` builds from the new ref and returns the request; nil and
// the open count when the task already holds max requests of this kind.
func (b *TaskBoard) openAgentRequest(kind, taskID string, rows []string, max int, fill func(ref string) approvals.Item) (*agentRequest, int) {
	ref := ids.NewID()
	r := &agentRequest{ref: ref, kind: kind, taskID: taskID, rows: rows, result: make(chan requestVerdict, 1)}
	r.item = fill(ref)
	r.item.ID = agentItemID(kind, ref)
	r.item.Kind = kind
	q := &b.agentReqs
	q.mu.Lock()
	defer q.mu.Unlock()
	if q.byID == nil {
		q.byID = map[string]*agentRequest{}
	}
	open := 0
	for _, o := range q.byID {
		if o.taskID == taskID && o.kind == kind {
			open++
		}
	}
	if open >= max {
		return nil, open
	}
	q.byID[ref] = r
	if b.deps.Approvals != nil {
		b.deps.Approvals.Put(r.item)
	}
	return r, open
}

// resolveAgentRequest withdraws the item and hands the call the verdict; first resolver wins,
// false if already resolved.
func (b *TaskBoard) resolveAgentRequest(kind, ref string, v requestVerdict) bool {
	q := &b.agentReqs
	q.mu.Lock()
	defer q.mu.Unlock()
	r := q.byID[ref]
	if r == nil || r.kind != kind {
		return false
	}
	delete(q.byID, ref)
	if b.deps.Approvals != nil {
		b.deps.Approvals.Remove(r.item.ID)
	}
	r.result <- v
	return true
}

// waitAgentRequest blocks until the user answers, the wait ends or ctx ends.
func (b *TaskBoard) waitAgentRequest(ctx context.Context, r *agentRequest, wait time.Duration) requestVerdict {
	timer := time.NewTimer(wait)
	defer timer.Stop()
	select {
	case v := <-r.result:
		return v
	case <-timer.C:
		return b.finishWait(r, requestTimedOut)
	case <-ctx.Done():
		return b.finishWait(r, requestAbandoned)
	}
}

// finishWait withdraws a call whose wait ended; the verdict is the raced-in answer, if any.
func (b *TaskBoard) finishWait(r *agentRequest, v requestVerdict) requestVerdict {
	b.resolveAgentRequest(r.kind, r.ref, v)
	return <-r.result
}

// openAgentRequestsOf lists a task's open requests.
func (b *TaskBoard) openAgentRequestsOf(taskID string) []*agentRequest {
	q := &b.agentReqs
	q.mu.Lock()
	defer q.mu.Unlock()
	var out []*agentRequest
	for _, r := range q.byID {
		if r.taskID == taskID {
			out = append(out, r)
		}
	}
	return out
}

func (b *TaskBoard) abandonAgentRequests(taskID string) {
	for _, r := range b.openAgentRequestsOf(taskID) {
		b.resolveAgentRequest(r.kind, r.ref, requestAbandoned)
	}
}

func (b *TaskBoard) abandonAllAgentRequests() {
	q := &b.agentReqs
	q.mu.Lock()
	rs := make([]*agentRequest, 0, len(q.byID))
	for _, r := range q.byID {
		rs = append(rs, r)
	}
	q.mu.Unlock()
	for _, r := range rs {
		b.resolveAgentRequest(r.kind, r.ref, requestAbandoned)
	}
}
