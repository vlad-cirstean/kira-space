package ade

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// worktree.prepare gives repo rows a worktree and runs their prepare script. Where the script
// belongs to someone else's branch, the user approves first.

// maxOpenPrepareRequests caps open worktree.prepare approvals per task.
const maxOpenPrepareRequests = 1

type prepAction int

const (
	prepSkip prepAction = iota
	prepCreate
	prepRetry
)

// prepRow is one row's plan under the task lock.
type prepRow struct {
	sb     model.AdeTaskBranch
	id     string // item id
	act    prepAction
	path   string
	script string // non-empty: this row runs someone else's script
}

type worktreePreparePayload struct {
	TaskTitle string                `json:"taskTitle"`
	Owner     string                `json:"owner"`
	Repos     []worktreePrepareRepo `json:"repos"`
}

type worktreePrepareRepo struct {
	Repo   string `json:"repo"`
	Branch string `json:"branch"`
	Script string `json:"script"`
}

// PrepareWorktrees implements agentmcp.SpaceTools.
func (b *TaskBoard) PrepareWorktrees(ctx context.Context, call agentmcp.SpaceCall, repo string) (agentmcp.PrepareResult, error) {
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return agentmcp.PrepareResult{}, err
	}
	var note string
	repoID := ""
	if repo != "" {
		if repoID, note, err = b.declareOnUse(ctx, tc, repo); err != nil {
			return agentmcp.PrepareResult{}, err
		}
	}
	plan, title, owner, err := b.planPrepare(ctx, call, repoID)
	if errors.Is(err, errPrepareAsked) {
		return agentmcp.PrepareResult{
			Items: []agentmcp.Item{{ID: "worktrees", Status: agentmcp.StatusWaiting, Message: "already asked the user; wait for the answer"}},
			Next:  "Check state.yaml pending, then call worktree.prepare again.",
		}, nil
	}
	if err != nil {
		return agentmcp.PrepareResult{}, err
	}
	items := map[string]agentmcp.Item{}
	var work []prepRow
	for _, r := range plan {
		if r.act == prepSkip {
			items[r.sb.ID] = b.prepareItem(ctx, r)
			continue
		}
		work = append(work, r)
	}
	work = b.gateScripts(ctx, call, title, owner, work, items)
	if len(work) > 0 {
		done, err := b.beginProvision(call.TaskID)
		if err != nil {
			return agentmcp.PrepareResult{}, toolErr(err)
		}
		defer done()
		for id, it := range b.runPrepare(ctx, work) {
			items[id] = it
		}
	}
	res := agentmcp.PrepareResult{Next: "Run code only where state.yaml repos[].prepare is ready."}
	for _, r := range plan {
		if it, ok := items[r.sb.ID]; ok {
			res.Items = append(res.Items, it)
		}
	}
	if note != "" && len(res.Items) > 0 {
		res.Items[0].Message += " (" + note + ")"
	}
	return res, nil
}

// gateScripts asks the user about rows that run someone else's script. Rows the
// user did not approve get their item in items; the rest are returned.
func (b *TaskBoard) gateScripts(ctx context.Context, call agentmcp.SpaceCall, title, owner string, work []prepRow, items map[string]agentmcp.Item) []prepRow {
	var ask []prepRow
	for _, r := range work {
		if r.script != "" {
			ask = append(ask, r)
		}
	}
	if len(ask) == 0 {
		return work
	}
	verdict, msg, open := b.askPrepare(ctx, call, title, owner, ask)
	if verdict == requestApproved {
		return work
	}
	status := agentmcp.StatusFailed
	switch {
	case open:
		status = agentmcp.StatusWaiting
	case verdict == requestDenied:
		status = agentmcp.StatusDenied
	}
	rest := work[:0]
	for _, r := range work {
		if r.script == "" {
			rest = append(rest, r)
			continue
		}
		m := msg
		if verdict == requestDenied {
			m = fmt.Sprintf("The user declined preparing %s. Read the code with git in the main checkout, or ask the user.", r.id)
		}
		items[r.sb.ID] = agentmcp.Item{ID: r.id, Status: status, Message: m}
	}
	return rest
}

// runPrepare prepares the rows in parallel per repo, keyed by branch row id.
func (b *TaskBoard) runPrepare(ctx context.Context, work []prepRow) map[string]agentmcp.Item {
	rows := make([]model.AdeTaskBranch, len(work))
	byID := map[string]prepRow{}
	for i, r := range work {
		rows[i] = r.sb
		byID[r.sb.ID] = r
	}
	var out collector[agentmcp.Item]
	errs := b.perRepo(rows, func(sb model.AdeTaskBranch) error {
		out.put(sb.ID, b.prepareRow(ctx, byID[sb.ID]))
		return nil
	})
	for id, err := range errs {
		out.put(id, agentmcp.Item{ID: byID[id].id, Status: agentmcp.StatusFailed, Message: err.Error()})
	}
	res := map[string]agentmcp.Item{}
	for id, it := range out.all() {
		res[id] = it
	}
	return res
}

var errPrepareAsked = errors.New("ade: worktree.prepare already asked")

// planPrepare classifies the rows under the task lock; repoID "" means every row.
func (b *TaskBoard) planPrepare(ctx context.Context, call agentmcp.SpaceCall, repoID string) (plan []prepRow, title, owner string, err error) {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return nil, "", "", err
	}
	for _, r := range b.openAgentRequestsOf(call.TaskID) {
		if r.kind == approvals.KindWorktreePrepare {
			return nil, "", "", errPrepareAsked
		}
	}
	setups, err := b.deps.Tasks.SetupByBranch()
	if err != nil {
		return nil, "", "", err
	}
	cache := b.newAttachCache()
	count := map[string]int{}
	for _, br := range tc.branches {
		count[br.CodeRepoID]++
	}
	for _, br := range tc.branches {
		if repoID != "" && br.CodeRepoID != repoID {
			continue
		}
		r := prepRow{sb: br, id: tc.nick[br.CodeRepoID]}
		if count[br.CodeRepoID] > 1 {
			r.id += "/" + cmpNonEmpty(br.Name, br.ID)
		}
		if br.Name != "" {
			if r.path, err = b.worktreeIn(ctx, cache, br); err != nil {
				return nil, "", "", err
			}
		}
		setup := setups[br.ID]
		switch {
		case r.path == "":
			r.act = prepCreate
		case setup.State == model.AdeSetupFailed:
			r.act = prepRetry
		}
		if r.act != prepSkip && br.Kind == model.AdeBranchKindReview {
			if r.script, err = b.prepareScriptText(br); err != nil {
				return nil, "", "", err
			}
			if owner == "" {
				owner = cmpNonEmpty(tc.task.Owner, b.branchAuthor(ctx, cache, br))
			}
		}
		plan = append(plan, r)
	}
	return plan, taskTitle(tc.task, tc.branches), cmpNonEmpty(owner, "someone else"), nil
}

// branchAuthor is who wrote the branch's tip, "" when unknown.
func (b *TaskBoard) branchAuthor(ctx context.Context, cache *attachCache, sb model.AdeTaskBranch) string {
	f, err := cache.load(ctx, sb.CodeRepoID)
	if err != nil {
		return ""
	}
	if row, ok := localBranch(f.inv, sb.Name); ok {
		return row.AuthorName
	}
	if row, ok := remoteBranch(f.inv, sb.Name); ok {
		return row.AuthorName
	}
	return ""
}

// prepareScriptText is what the row's repo would run, "" for none.
func (b *TaskBoard) prepareScriptText(sb model.AdeTaskBranch) (string, error) {
	rec, err := b.deps.CodeRepos.Get(sb.CodeRepoID)
	if err != nil {
		return "", err
	}
	if rec == nil {
		return "", invalid("code repo %s not found", sb.CodeRepoID)
	}
	settings, err := b.deps.GitRepoSettings(rec.RepoID)
	if err != nil {
		return "", err
	}
	if ref := settings.WorktreePrepareRun; ref != nil {
		return fmt.Sprintf("Run script %q", ref.Script), nil
	}
	return strings.TrimSpace(settings.WorktreePrepareScript), nil
}

// askPrepare opens the approval for the rows that run someone else's script and waits; the text
// is the call's answer when the verdict is not approved. open is true when another request already
// waits for the user, which a concurrent call answers as waiting.
func (b *TaskBoard) askPrepare(ctx context.Context, call agentmcp.SpaceCall, title, owner string, rows []prepRow) (verdict requestVerdict, text string, open bool) {
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return requestAbandoned, "withdrawn", false
	}
	pl := worktreePreparePayload{TaskTitle: title, Owner: owner, Repos: make([]worktreePrepareRepo, len(rows))}
	branchIDs := make([]string, len(rows))
	for i, r := range rows {
		pl.Repos[i] = worktreePrepareRepo{Repo: r.id, Branch: r.sb.Name, Script: r.script}
		branchIDs[i] = r.sb.ID
	}
	raw, err := json.Marshal(pl)
	if err != nil {
		panic("ade: prepare request payload: " + err.Error())
	}
	source, step := b.callSource(tc, call)
	wait := b.agentRequestWait()
	expires := b.deps.Now().Add(wait)
	req, _ := b.openAgentRequest(approvals.KindWorktreePrepare, call.TaskID, branchIDs, maxOpenPrepareRequests, func(string) approvals.Item {
		return approvals.Item{
			CreatedAt: b.deps.Now().UnixMilli(), ExpiresAt: expires.UnixMilli(),
			Origin:    approvals.Origin{Task: title, TaskID: call.TaskID, Step: step, Source: source, Session: call.SessionID},
			Target:    approvals.Target{Name: title, Kind: "task"},
			Operation: approvals.Operation{Class: "run", Tone: "caution"},
			Reason:    "request", Payload: raw,
			Title: i18n.T("backend.prompt.worktreePrepare.title", map[string]string{"task": title, "owner": owner}),
		}
	})
	if req == nil {
		return requestAbandoned, "already asked the user; wait for the answer", true
	}
	op := b.startAgentOp(ctx, opAgentApproval, call.TaskID, title)
	b.notifyBoard()
	verdict = b.waitAgentRequest(ctx, req, wait)
	finishApprovalOp(op, verdict)
	b.notifyBoard()
	switch verdict {
	case requestTimedOut:
		return verdict, fmt.Sprintf("The user did not answer within %s; call worktree.prepare again if still needed.", waitText(wait)), false
	case requestAbandoned:
		return verdict, "withdrawn", false
	}
	return verdict, "", false
}

// prepareRow runs one planned row and reports how it stands.
func (b *TaskBoard) prepareRow(ctx context.Context, r prepRow) agentmcp.Item {
	fail := func(err error) agentmcp.Item {
		return agentmcp.Item{ID: r.id, Status: agentmcp.StatusFailed, Message: trimInvalid(err)}
	}
	tc, err := b.loadTaskCtx(r.sb.TaskID)
	if err != nil {
		return fail(err)
	}
	sb, ok := tc.branch(r.sb.ID)
	if !ok {
		return fail(invalid("branch %s is no longer on the task", cmpNonEmpty(r.sb.Name, r.sb.ID)))
	}
	switch r.act {
	case prepRetry:
		err = b.rerunSetup(ctx, sb)
	default:
		_, _, err = b.createWorktree(ctx, tc, sb)
	}
	if err != nil && !errors.Is(err, ErrSetupPending) {
		// A script that failed also surfaces as an error; the row's setup state reports it.
		if s, serr := b.deps.Tasks.GetSetup(sb.ID); serr != nil || s == nil || s.State != model.AdeSetupFailed {
			return fail(err)
		}
	}
	cur, err := b.deps.Tasks.GetBranch(sb.ID)
	if err != nil {
		return fail(err)
	}
	return b.prepareItem(ctx, prepRow{sb: cur, id: r.id})
}

// prepareItem reports a row's worktree and setup as a reply item.
func (b *TaskBoard) prepareItem(ctx context.Context, r prepRow) agentmcp.Item {
	setup, err := b.deps.Tasks.GetSetup(r.sb.ID)
	if err != nil {
		return agentmcp.Item{ID: r.id, Status: agentmcp.StatusFailed, Message: err.Error()}
	}
	path := b.worktreePath(ctx, r.sb)
	switch {
	case setup != nil && setup.State == model.AdeSetupRunning:
		return agentmcp.Item{ID: r.id, Status: agentmcp.StatusWaiting, Message: "preparing; state.yaml repos[].prepare turns ready or failed"}
	case setup != nil && setup.State == model.AdeSetupFailed:
		return agentmcp.Item{ID: r.id, Status: agentmcp.StatusFailed, Message: cmpNonEmpty(setup.Note, "the prepare script failed") + "; call state worktree.prepare to retry"}
	case path == "":
		return agentmcp.Item{ID: r.id, Status: agentmcp.StatusFailed, Message: "no worktree was made"}
	}
	return agentmcp.Item{ID: r.id, Status: agentmcp.StatusDone, Message: "ready at " + path}
}
