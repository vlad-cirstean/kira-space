package ade

import (
	"context"
	"fmt"
	"slices"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/aymanbagabas/go-udiff"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// Collects the user's task panel edits and forwards them, as diffs, to the task's
// orchestrator.

const (
	panelItemKindNote     = "note"
	panelItemKindHandover = "handover"
	panelItemKindLink     = "link"
	panelItemKindField    = "field"

	panelDiffContext    = 2
	panelMaxItemLines   = 200
	panelMaxMessageSize = 32 << 10
	panelMessageReserve = 1 << 10 // the message's fixed text
	panelMaxPending     = 32
)

type pendingItem struct {
	key, kind, label string
	before, after    string
	at               int64
}

type pendingSet struct {
	items   map[string]*pendingItem
	order   []string
	dropped int
}

type panelEdits struct {
	mu     sync.Mutex
	byTask map[string]*pendingSet
}

// forwardTargets lists the task's running orchestrator sessions; reachable ones hold a bound
// terminal.
func (b *TaskBoard) forwardTargets(tc *taskCtx) (reach, unreach []model.AdeSession, err error) {
	running, err := b.deps.Sessions.ListRunning(tc.task.ID)
	if err != nil {
		return nil, nil, err
	}
	for _, r := range running {
		if r.TaskID != tc.task.ID || !orchestratorSession(r) {
			continue
		}
		if b.deps.Tracker != nil {
			if _, ok := b.deps.Tracker.TerminalOf(r.ID); ok {
				reach = append(reach, r)
				continue
			}
		}
		unreach = append(unreach, r)
	}
	byStart := func(rows []model.AdeSession) {
		sort.SliceStable(rows, func(i, j int) bool {
			if rows[i].StartedAt != rows[j].StartedAt {
				return rows[i].StartedAt < rows[j].StartedAt
			}
			return rows[i].ID < rows[j].ID
		})
	}
	byStart(reach)
	byStart(unreach)
	return reach, unreach, nil
}

func panelBadge(r model.AdeSession) string {
	if r.Provider != "" {
		return "Orchestrator · " + r.Provider
	}
	return "Orchestrator"
}

func userTrigger(ctx context.Context) bool {
	o, ok := oplog.OriginFrom(ctx)
	return ok && o.Trigger == oplog.TriggerUser
}

// recordPanelEdit adds a user edit to the pending set; a later edit keeps its first before value,
// and a self-undoing edit drops out.
func (b *TaskBoard) recordPanelEdit(taskID, key, kind, label, before, after string) {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil || tc.task.Kind == model.AdeTaskKindReview {
		return
	}
	// Nothing to forward to until an agent session has existed for the task.
	if b.deps.Sessions == nil {
		return
	}
	if ever, err := b.deps.Sessions.HasTask(taskID); err != nil || !ever {
		return
	}
	pe := &b.panelEdits
	pe.mu.Lock()
	defer pe.mu.Unlock()
	if pe.byTask == nil {
		pe.byTask = map[string]*pendingSet{}
	}
	set := pe.byTask[taskID]
	if set == nil {
		set = &pendingSet{items: map[string]*pendingItem{}}
		pe.byTask[taskID] = set
	}
	now := b.deps.Now().UnixMilli()
	if it, ok := set.items[key]; ok {
		it.after, it.at = after, now
		if it.before == it.after {
			delete(set.items, key)
			set.order = removeString(set.order, key)
		}
		return
	}
	if before == after {
		return
	}
	if len(set.order) >= panelMaxPending {
		oldest := set.order[0]
		delete(set.items, oldest)
		set.order = set.order[1:]
		set.dropped++
	}
	set.items[key] = &pendingItem{key: key, kind: kind, label: label, before: before, after: after, at: now}
	set.order = append(set.order, key)
}

func removeString(s []string, v string) []string {
	out := s[:0]
	for _, x := range s {
		if x != v {
			out = append(out, x)
		}
	}
	return out
}

func (b *TaskBoard) clearPending(taskID string) {
	b.panelEdits.mu.Lock()
	delete(b.panelEdits.byTask, taskID)
	b.panelEdits.mu.Unlock()
}

func textDiff(before, after string) string {
	if before != "" && !strings.HasSuffix(before, "\n") {
		before += "\n"
	}
	if after != "" && !strings.HasSuffix(after, "\n") {
		after += "\n"
	}
	out, err := udiff.ToUnified("a", "b", before, udiff.Lines(before, after), panelDiffContext)
	if err != nil {
		return lineDiff(before, after)
	}
	lines := strings.Split(strings.TrimRight(out, "\n"), "\n")
	for len(lines) > 0 && (strings.HasPrefix(lines[0], "--- ") || strings.HasPrefix(lines[0], "+++ ")) {
		lines = lines[1:]
	}
	return strings.Join(lines, "\n")
}

func lineDiff(before, after string) string {
	var lines []string
	if before != "" {
		lines = append(lines, "- "+before)
	}
	if after != "" {
		lines = append(lines, "+ "+after)
	}
	return strings.Join(lines, "\n")
}

func (it *pendingItem) diff() string {
	if it.kind == panelItemKindNote || it.kind == panelItemKindHandover {
		return textDiff(it.before, it.after)
	}
	return lineDiff(it.before, it.after)
}

func cutDiff(diff string, maxLines, maxBytes int) string {
	lines := strings.Split(diff, "\n")
	keep, size := 0, 0
	for keep < len(lines) && keep < maxLines && size+len(lines[keep])+1 <= maxBytes {
		size += len(lines[keep]) + 1
		keep++
	}
	if keep == len(lines) {
		return diff
	}
	marker := fmt.Sprintf("[cut: %d more lines; full text in the task panel]", len(lines)-keep)
	return strings.Join(append(lines[:keep:keep], marker), "\n")
}

func (b *TaskBoard) composePanelMessage(set *pendingSet) string {
	vars := llmprompts.PanelForwardVars{Items: make([]llmprompts.PanelForwardItemVar, 0, len(set.order))}
	budget := panelMaxMessageSize - panelMessageReserve
	for _, k := range set.order {
		it := set.items[k]
		left := max(budget, 0)
		diff := cutDiff(it.diff(), panelMaxItemLines, left)
		budget -= len(it.label) + len(diff) + 8
		vars.Items = append(vars.Items, llmprompts.PanelForwardItemVar{Label: it.label, Diff: diff})
	}
	return llmprompts.AdePanelForwardMessage.Text(b.prompts(), vars)
}

func toWireTargets(rows []model.AdeSession) []adewire.ForwardTarget {
	out := make([]adewire.ForwardTarget, len(rows))
	for i, r := range rows {
		out[i] = adewire.ForwardTarget{SessionID: r.ID, Badge: panelBadge(r)}
	}
	return out
}

// PanelForward lists the panel edits not yet sent, the orchestrator sessions that would take them,
// and the exact message.
func (b *TaskBoard) PanelForward(_ context.Context, taskID string) (adewire.PanelForward, error) {
	out := adewire.PanelForward{Items: []adewire.PanelForwardItem{}, Targets: []adewire.ForwardTarget{}}
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return out, nil // archived or gone: nothing to offer
	}
	reach, unreach, err := b.forwardTargets(tc)
	if err != nil {
		return out, err
	}
	b.panelEdits.mu.Lock()
	defer b.panelEdits.mu.Unlock()
	if tc.task.Kind == model.AdeTaskKindReview {
		delete(b.panelEdits.byTask, taskID)
		return out, nil
	}
	set := b.panelEdits.byTask[taskID]
	if set == nil || len(set.order) == 0 {
		return out, nil
	}
	for _, k := range set.order {
		it := set.items[k]
		out.Items = append(out.Items, adewire.PanelForwardItem{Key: it.key, Kind: it.kind, Label: it.label, At: it.at})
	}
	out.Targets = toWireTargets(reach)
	out.Unreachable = len(unreach)
	out.Dropped = set.dropped
	out.Preview = b.composePanelMessage(set)
	return out, nil
}

// ForwardPanelEdits posts the pending panel edits to the orchestrator's mailbox: a live session
// gets them pasted, with none live they queue like any message. One delivery clears the set.
func (b *TaskBoard) ForwardPanelEdits(_ context.Context, taskID string) (adewire.PanelForwardResult, error) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	res := adewire.PanelForwardResult{Sent: []string{}, Ended: []string{}, Failed: []adewire.PanelForwardFailure{}}
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return res, err
	}
	reach, unreach, err := b.forwardTargets(tc)
	if err != nil {
		return res, err
	}
	b.panelEdits.mu.Lock()
	var message string
	if set := b.panelEdits.byTask[taskID]; set != nil && len(set.order) > 0 {
		message = b.composePanelMessage(set)
	}
	b.panelEdits.mu.Unlock()
	if message == "" {
		return res, invalid("%s", i18n.T("backend.space.ade.panelForward.empty.body", nil))
	}
	targets := append(slices.Clone(reach), unreach...)
	if _, err := b.postMessage(taskID, eventActor{role: model.AdeActorUser}, mailOrchestrator, eventData{Text: message}, targets); err != nil {
		return res, err
	}
	for _, r := range reach {
		res.Sent = append(res.Sent, r.ID)
	}
	b.clearPending(taskID)
	b.notifyBoardWith(taskChanged(taskID))
	return res, nil
}

func (b *TaskBoard) DismissPanelEdits(_ context.Context, taskID string) error {
	b.clearPending(taskID)
	b.notifyBoardWith(taskChanged(taskID))
	return nil
}

func panelTime(ms int64) string { return time.UnixMilli(ms).Format("15:04") }

func withPath(label, rel string) string {
	if rel == "" {
		return label
	}
	return label + " " + rel
}

func noteLabel(h model.AdeHandover) string {
	return withPath("note", h.RelPath) + fmt.Sprintf(" (%s)", panelTime(h.CreatedAt))
}

// handoverLabel names a legacy user-source draft or handed row; only user-source rows are editable.
func handoverLabel(h model.AdeHandover) string {
	if h.State == model.AdeHandoverDraft {
		return withPath("handover draft", h.RelPath) + fmt.Sprintf(" (%s)", cmpNonEmpty(h.FromStepName, h.FromStepID))
	}
	return withPath("handover", h.RelPath)
}

func (b *TaskBoard) recordHandover(h model.AdeHandover, before, after string) {
	kind, label := panelItemKindHandover, handoverLabel(h)
	if h.State == model.AdeHandoverNote {
		kind, label = panelItemKindNote, noteLabel(h)
	}
	b.recordPanelEdit(h.TaskID, kind+":"+h.ID, kind, label, before, after)
}

func linkText(kind, title, url, ref string) string {
	return strings.TrimSpace(kind + " " + title + " " + cmpNonEmpty(url, ref))
}

func artifactText(a model.AdeTaskArtifact) string { return linkText(a.Kind, a.Title, a.URL, a.Ref) }

func (b *TaskBoard) recordArtifact(taskID, id, before, after string) {
	b.recordPanelEdit(taskID, "link:"+id, panelItemKindLink, "link in links.yaml", before, after)
}

func jiraLinkLine(key, url string) string {
	if key == "" && url == "" {
		return ""
	}
	return strings.TrimSpace("jira " + key + " " + url)
}

func hostText(url string) string {
	if url == "" {
		return ""
	}
	return "host " + url
}

func (b *TaskBoard) recordJira(taskID, beforeKey, beforeURL, afterKey, afterURL string) {
	b.recordPanelEdit(taskID, "link:jira", panelItemKindLink, "Jira link in links.yaml", jiraLinkLine(beforeKey, beforeURL), jiraLinkLine(afterKey, afterURL))
}

func (b *TaskBoard) recordHost(taskID, before, after string) {
	b.recordPanelEdit(taskID, "link:host", panelItemKindLink, "host link in links.yaml", hostText(before), hostText(after))
}

func (b *TaskBoard) recordTaskEdit(prev, next model.AdeTask) {
	if prev.Title != next.Title {
		b.recordPanelEdit(next.ID, "field:title", panelItemKindField, "task title", prev.Title, next.Title)
	}
	if prev.JiraKey != next.JiraKey || prev.JiraURL != next.JiraURL {
		b.recordJira(next.ID, prev.JiraKey, prev.JiraURL, next.JiraKey, next.JiraURL)
	}
	if prev.HostURL != next.HostURL {
		b.recordHost(next.ID, prev.HostURL, next.HostURL)
	}
}
