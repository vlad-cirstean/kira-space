package ade

import (
	"context"
	"log/slog"
	"slices"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const (
	AgentKindSession = "session"

	AgentModeTUI = "tui"

	AgentContinueOptional = "optional"
	AgentContinueRequired = "required"

	AgentReady       = "ready"
	AgentUnavailable = "unavailable"
)

type AgentItem struct {
	ID              string `json:"id"`
	Kind            string `json:"kind"`
	SessionID       string `json:"sessionId"`
	TaskID          string `json:"taskId"`
	TaskTitle       string `json:"taskTitle"`
	BranchID        string `json:"branchId"`
	BranchLabel     string `json:"branchLabel"`
	Provider        string `json:"provider"`
	Mode            string `json:"mode"`
	Working         bool   `json:"working"`
	Continue        string `json:"continue"`
	ContinueDefault bool   `json:"continueDefault"`
	State           string `json:"state"`
	Reason          string `json:"reason"`
}

type AgentChoice struct {
	ID       string `json:"id"`
	Continue bool   `json:"continue"`
}

type AgentOutcome struct {
	ID     string
	Launch *adewire.Launch
	Err    error
}

type offerItem struct {
	session *repos.RestoreMark
}

func (o offerItem) id() string { return AgentKindSession + ":" + o.session.Session.ID }

type restoreOffer struct {
	mu    sync.Mutex
	items []offerItem
}

func (o *restoreOffer) set(items []offerItem) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.items = items
}

func (o *restoreOffer) list() []offerItem {
	o.mu.Lock()
	defer o.mu.Unlock()
	return slices.Clone(o.items)
}

func (o *restoreOffer) find(id string) (offerItem, bool) {
	o.mu.Lock()
	defer o.mu.Unlock()
	for _, it := range o.items {
		if it.id() == id {
			return it, true
		}
	}
	return offerItem{}, false
}

func (o *restoreOffer) drop(id string) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.items = slices.DeleteFunc(o.items, func(it offerItem) bool { return it.id() == id })
}

// fillRestoreOffer builds the offer after boot recovery from the marked TUI rows.
func (b *TaskBoard) fillRestoreOffer() {
	marks, err := b.deps.Sessions.TakeRestoreSessions()
	if err != nil {
		slog.Warn("ade: recover: take restore sessions", "scope", "ade", "err", err)
	}
	items := make([]offerItem, len(marks))
	for i := range marks {
		items[i] = offerItem{session: &marks[i]}
	}
	b.restore.set(items)
}

func (b *TaskBoard) CloseAgentOffer() { b.restore.set(nil) }

// AgentRestoreState plans every offered agent against the board as it is now; an item already taken
// over or resumed leaves.
func (b *TaskBoard) AgentRestoreState() []AgentItem {
	var out []AgentItem
	ctxs := map[string]*taskCtx{}
	for _, it := range b.restore.list() {
		item, keep := b.restoreItem(it, ctxs)
		if !keep {
			b.restore.drop(it.id())
			continue
		}
		out = append(out, item)
	}
	return out
}

func (b *TaskBoard) restoreItem(it offerItem, ctxs map[string]*taskCtx) (item AgentItem, keep bool) {
	rec, err := b.deps.Sessions.Get(it.session.Session.ID)
	if err != nil || rec == nil || rec.State != model.AdeSessionStateStopped {
		return AgentItem{}, false
	}
	item = AgentItem{
		ID: it.id(), Kind: AgentKindSession, SessionID: rec.ID, Mode: AgentModeTUI,
		Working: it.session.Working, Continue: AgentContinueOptional, ContinueDefault: it.session.Working,
		TaskID: rec.TaskID, BranchID: rec.BranchID, State: AgentReady,
	}
	tc, ok := ctxs[rec.TaskID]
	if !ok {
		var err error
		if tc, err = b.loadTaskCtx(rec.TaskID); err != nil {
			tc = nil
		}
		ctxs[rec.TaskID] = tc
	}
	if tc == nil {
		item.State, item.Reason = AgentUnavailable, i18n.T("backend.space.ade.restore.taskGone.body", nil)
		return item, true
	}
	item.TaskTitle = tc.task.Title
	if rec.BranchID != "" {
		br, found := tc.branch(rec.BranchID)
		if !found {
			item.State, item.Reason = AgentUnavailable, i18n.T("backend.space.ade.restore.branchGone.body", nil)
			return item, true
		}
		item.BranchLabel = br.Name
	}
	agent, err := b.agentFor(rec.Provider)
	if err != nil {
		item.State, item.Reason = AgentUnavailable, i18n.T("backend.space.ade.restore.providerGone.body", nil)
		return item, true
	}
	item.Provider = agent.Label()
	return item, true
}

// RestoreAgent restores one offered agent: a terminal opens, continuing the conversation when
// Continue was ticked; only success drops the item.
func (b *TaskBoard) RestoreAgent(ctx context.Context, c AgentChoice) AgentOutcome {
	out := AgentOutcome{ID: c.ID}
	it, ok := b.restore.find(c.ID)
	if !ok {
		out.Err = invalid("%s", i18n.T("backend.space.ade.restore.notOffered.body", nil))
		return out
	}
	out.Launch, out.Err = b.reopenSession(ctx, it.session.Session.ID, c.Continue)
	if out.Err == nil {
		b.restore.drop(c.ID)
	}
	return out
}

func (b *TaskBoard) reopenSession(ctx context.Context, sessionID string, cont bool) (*adewire.Launch, error) {
	tr, err := b.tracker()
	if err != nil {
		return nil, err
	}
	rec, err := b.deps.Sessions.Get(sessionID)
	if err != nil {
		return nil, err
	}
	if rec == nil || rec.TaskID == "" {
		return nil, invalid("session %s is not a task session", sessionID)
	}
	mu := b.taskMu(rec.TaskID)
	mu.Lock()
	defer mu.Unlock()
	message := ""
	if cont {
		message = llmprompts.RestoreContinueLine.Text(b.prompts(), llmprompts.NoVars{})
	}
	l, err := b.takeOverLocked(ctx, tr, rec, opTakeOver, message)
	if err != nil {
		return nil, err
	}
	return &l, nil
}
