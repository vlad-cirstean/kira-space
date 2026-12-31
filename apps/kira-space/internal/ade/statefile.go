package ade

import (
	"bytes"
	"cmp"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"regexp"
	"slices"
	"strconv"
	"sync"
	"time"
	"unicode/utf8"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/kiratime"
)

// state.yaml is the Kira-written read-only mirror of a task.

const (
	lastHandoverBytes = 500
	stateCoalesce     = 150 * time.Millisecond
	maxStateSaves     = 10
	maxDenialText     = 300
)

type stateStep struct {
	Name string `yaml:"name,omitempty"`
}

type stateTaskInfo struct {
	ID       string    `yaml:"id"`
	Title    string    `yaml:"title"`
	Kind     string    `yaml:"kind"`
	Done     bool      `yaml:"done,omitempty"`
	Archived bool      `yaml:"archived,omitempty"`
	Status   string    `yaml:"status,omitempty"`
	Step     stateStep `yaml:"step"`
	Workflow string    `yaml:"workflow,omitempty"`
	Steps    string    `yaml:"steps,omitempty"` // the step list as FormatSteps prints it
	Note     string    `yaml:"note,omitempty"`  // the review or no-git-tracking note
	// SandboxDenial is the standing one; its history is on the timeline.
	SandboxDenial *stateDenial `yaml:"sandboxDenial,omitempty"`
}

type stateDenial struct {
	Op     string `yaml:"op"`
	Target string `yaml:"target"`
	At     string `yaml:"at"`
}

// stateFileSave is an agent-written task file Kira accepted.
type stateFileSave struct {
	Path string `yaml:"path"`
	At   string `yaml:"at"`
}

type stateRepo struct {
	Repo     string                     `yaml:"repo"`
	Branch   string                     `yaml:"branch,omitempty"`
	Base     string                     `yaml:"base,omitempty"`
	Worktree string                     `yaml:"worktree,omitempty"`
	Prepare  string                     `yaml:"prepare"` // ready, none, running, failed or approval
	Note     string                     `yaml:"note,omitempty"`
	Mismatch *agentmcp.WorktreeMismatch `yaml:"mismatch,omitempty"`
	Facts    stateRepoFacts             `yaml:",inline"`
}

type stateRegistered struct {
	Name     string `yaml:"name"`
	Nickname string `yaml:"nickname,omitempty"`
	Path     string `yaml:"path"`
}

type stateOp struct {
	OpID      string `yaml:"opId"`
	Kind      string `yaml:"kind"`
	Subject   string `yaml:"subject,omitempty"`
	Status    string `yaml:"status"`
	StartedAt string `yaml:"startedAt"`
}

type stateParent struct {
	ID    string `yaml:"id"`
	Title string `yaml:"title"`
	Path  string `yaml:"path"`
}

type stateChild struct {
	ID           string `yaml:"id"`
	Title        string `yaml:"title"`
	Step         string `yaml:"step,omitempty"`
	Done         bool   `yaml:"done"`
	Archived     bool   `yaml:"archived"`
	LastHandover string `yaml:"lastHandover,omitempty"`
	Preview      string `yaml:"preview,omitempty"`
}

type stateChain struct {
	Parent   *stateParent `yaml:"parent,omitempty"`
	Children []stateChild `yaml:"children"`
}

type statePending struct {
	ID      string `yaml:"id"`
	Kind    string `yaml:"kind"`
	Subject string `yaml:"subject"`
	Since   string `yaml:"since,omitempty"`
}

// stateFileError is an open problem of an agent-written task file; Kira cleared it and waits for a
// fix.
type stateFileError struct {
	Path  string `yaml:"path"`
	Line  int    `yaml:"line,omitempty"`
	Error string `yaml:"error"`
}

type stateDoc struct {
	Rev        int               `yaml:"rev"`
	Task       stateTaskInfo     `yaml:"task"`
	FileErrors []stateFileError  `yaml:"fileErrors"`
	FileSaves  []stateFileSave   `yaml:"fileSaves,omitempty"`
	Repos      []stateRepo       `yaml:"repos"`
	Registered []stateRegistered `yaml:"registered"`
	Operations []stateOp         `yaml:"operations"`
	Chain      *stateChain       `yaml:"chain,omitempty"`
	Pending    []statePending    `yaml:"pending"`
}

type stateWriter struct {
	mu     sync.Mutex    // serializes the writes of one task
	dirty  chan struct{} // buffered 1
	seen   time.Time
	rev    int
	loaded bool
	last   []byte // the last written body, rev line as 0
	// facts are the rows' last known facts by branch id, for what a later gather cannot tell.
	facts map[string]rowFacts
	// archived is set under mu by the final archive write; later renders write nothing.
	archived bool
}

type stateFiles struct {
	mu      sync.Mutex
	writers map[string]*stateWriter
	// kira holds the last rendered bytes of Kira-owned files, by task and path, for a restore.
	kira map[string]map[string][]byte
	// attach is the attach cache writers share until the next board notification: one inventory
	// read per repo.
	attach *attachCache
}

// stateIdle is how long a writer with no agent touch and no live agent stays; a var so tests lower
// it.
var stateIdle = 30 * time.Minute

var revLine = regexp.MustCompile(`(?m)^rev: (\d+)$`)

// markStateDirty schedules a rewrite; touch marks agent activity, which keeps the writer alive.
func (b *TaskBoard) markStateDirty(taskID string, touch bool) {
	if b.files == nil || taskID == "" {
		return
	}
	s := &b.stateFiles
	s.mu.Lock()
	s.attach = nil // facts read before this change must not serve a render after it
	w := s.writers[taskID]
	if w == nil {
		if !touch {
			s.mu.Unlock()
			return
		}
		if s.writers == nil {
			s.writers = map[string]*stateWriter{}
		}
		w = &stateWriter{dirty: make(chan struct{}, 1), seen: b.deps.Now()}
		s.writers[taskID] = w
		if !b.track() {
			delete(s.writers, taskID)
			s.mu.Unlock()
			return
		}
		go func() {
			defer b.untrack()
			b.runStateWriter(taskID, w)
		}()
	}
	if touch {
		w.seen = b.deps.Now()
	}
	s.mu.Unlock()
	select {
	case w.dirty <- struct{}{}:
	default:
	}
}

// markStateFor is the board trigger: the named tasks' writers, or every live writer when none
// named.
func (b *TaskBoard) markStateFor(ch adewire.BoardChangedEvent) {
	if len(ch.TaskIDs) == 0 {
		b.markAllStateDirty()
		return
	}
	for _, id := range ch.TaskIDs {
		b.markStateDirty(id, false)
	}
}

func (b *TaskBoard) markAllStateDirty() {
	s := &b.stateFiles
	s.mu.Lock()
	ids := make([]string, 0, len(s.writers))
	for id := range s.writers {
		ids = append(ids, id)
	}
	s.mu.Unlock()
	for _, id := range ids {
		b.markStateDirty(id, false)
	}
}

// agentLive reports whether the task has a running session or run; true on lookup error.
func (b *TaskBoard) agentLive(taskID string) bool {
	if b.deps.Sessions == nil {
		return false
	}
	rows, err := b.deps.Sessions.ListRunning(taskID)
	return err != nil || len(rows) > 0
}

func (b *TaskBoard) runStateWriter(taskID string, w *stateWriter) {
	s := &b.stateFiles
	idle := time.NewTimer(stateIdle)
	defer idle.Stop()
	for {
		select {
		case <-b.ctx.Done():
			return
		case <-w.dirty:
			select {
			case <-b.ctx.Done():
				return
			case <-time.After(stateCoalesce):
			}
			select {
			case <-w.dirty:
			default:
			}
			b.writeState(taskID, w, true)
		case <-idle.C:
			s.mu.Lock()
			if s.writers[taskID] != w { // archived: the writer was dropped
				s.mu.Unlock()
				return
			}
			if quiet := b.deps.Now().Sub(w.seen); quiet < stateIdle || len(w.dirty) > 0 {
				s.mu.Unlock()
				idle.Reset(max(stateIdle-quiet, stateCoalesce))
				continue
			}
			s.mu.Unlock()
			if b.agentLive(taskID) {
				idle.Reset(stateIdle)
				continue
			}
			s.mu.Lock()
			if len(w.dirty) > 0 || b.deps.Now().Sub(w.seen) < stateIdle {
				s.mu.Unlock()
				idle.Reset(stateCoalesce)
				continue
			}
			if s.writers[taskID] == w {
				delete(s.writers, taskID)
			}
			s.mu.Unlock()
			return
		}
	}
}

// writeStateNow writes state.yaml before returning, so the file exists when an agent starts or is
// told to read it. build lets it wait for the shared board build.
func (b *TaskBoard) writeStateNow(taskID string, build bool) {
	if b.files == nil {
		return
	}
	b.markStateDirty(taskID, true)
	w := b.stateWriterOf(taskID)
	if w == nil {
		return
	}
	b.writeState(taskID, w, build)
}

func (b *TaskBoard) stateWriterOf(taskID string) *stateWriter {
	s := &b.stateFiles
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.writers[taskID]
}

// writeState renders and writes the file when its body changed; one task's calls are serialized.
func (b *TaskBoard) writeState(taskID string, w *stateWriter, build bool) {
	// Gathered before the writer lock: an archive waits for that lock, not for git.
	gathered := b.stateFacts(b.ctx, taskID, build)
	df := b.files
	w.mu.Lock()
	defer w.mu.Unlock()
	if err := b.writeStateLocked(df, taskID, w, gathered); err != nil && !errors.Is(err, context.Canceled) {
		slog.Warn("ade: write state.yaml", "scope", "ade", "task", taskID, "err", err)
	}
}

func (b *TaskBoard) writeStateLocked(df *detailsFiles, taskID string, w *stateWriter, gathered map[string]rowFacts) error {
	if w.archived {
		return nil
	}
	facts := maps.Clone(w.facts)
	if facts == nil {
		facts = make(map[string]rowFacts, len(gathered))
	}
	for id, next := range gathered {
		facts[id] = holdFacts(facts[id], next)
	}
	doc, err := b.renderState(b.ctx, taskID, facts)
	if err != nil {
		return nil // archived or gone: the final write at archive stands
	}
	w.facts = facts
	doc.FileErrors = df.fileErrorsOf(taskID)
	body, err := yaml.Marshal(doc)
	if err != nil {
		return err
	}
	// A stopped host stays stopped: the write fails and the next change retries it.
	ctx := withoutHostStart(b.ctx)
	if !w.loaded {
		rev, err := df.diskRev(ctx, taskID)
		if err != nil {
			return err // not loaded: the next change retries, so a stopped host cannot reset the count
		}
		w.loaded, w.rev = true, rev
	}
	if bytes.Equal(body, w.last) {
		return nil
	}
	w.rev++
	doc.Rev = w.rev
	for _, r := range doc.Repos {
		if pr := r.Facts.PR; pr != nil && !pr.at.IsZero() {
			pr.CheckedAt = kiratime.MsToISO(pr.at.UnixMilli())
		}
	}
	full, err := yaml.Marshal(doc)
	if err != nil {
		return err
	}
	data := append([]byte(taskfiles.Header(taskfiles.KindState)), full...)
	if err := df.writeKira(ctx, taskID, taskfiles.StateFile, taskfiles.KindState, data); err != nil {
		w.rev--
		return err
	}
	w.last = body
	return nil
}

func (b *TaskBoard) writeArchivedState(taskID string) {
	if b.files == nil {
		return
	}
	t, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return
	}
	s := &b.stateFiles
	s.mu.Lock()
	w := s.writers[taskID]
	delete(s.writers, taskID)
	s.mu.Unlock()
	rev := 0
	if w != nil {
		// Wait out a live render in flight so its rename cannot land after the archived file.
		w.mu.Lock()
		defer w.mu.Unlock()
		w.archived = true
		rev = w.rev
	}
	if rev == 0 {
		var err error
		if rev, err = b.files.diskRev(b.ctx, taskID); err != nil {
			slog.Warn("ade: read state.yaml rev", "scope", "ade", "task", taskID, "err", err)
		}
	}
	b.files.mu.Lock()
	delete(b.files.fileErrs, taskID)
	b.files.mu.Unlock()
	branches, err := b.deps.Tasks.BranchesOfTask(taskID)
	if err != nil {
		slog.Warn("ade: read branches for final state.yaml", "scope", "ade", "task", taskID, "err", err)
	}
	info := stateTaskInfo{ID: t.ID, Title: taskTitle(t, branches), Kind: t.Kind, Done: t.DoneAt != nil, Archived: true, Step: stateStep{}}
	doc := stateDoc{Rev: rev + 1, Task: info, FileErrors: []stateFileError{},
		Repos: []stateRepo{}, Registered: []stateRegistered{}, Operations: []stateOp{},
		Pending: []statePending{}}
	full, err := yaml.Marshal(doc)
	if err != nil {
		return
	}
	data := append([]byte(taskfiles.Header(taskfiles.KindState)), full...)
	if err := b.files.writeKira(b.ctx, taskID, taskfiles.StateFile, taskfiles.KindState, data); err != nil {
		slog.Warn("ade: write final state.yaml", "scope", "ade", "task", taskID, "err", err)
	}
	s.mu.Lock()
	delete(s.kira, taskID)
	s.mu.Unlock()
}

// diskRev is the rev of the file on disk, 0 when there is none; a restart continues the count. An
// error means the file could not be reached (a stopped host), not that it is absent.
func (df *detailsFiles) diskRev(ctx context.Context, taskID string) (int, error) {
	st, err := df.openCtx(ctx, taskID)
	if err != nil {
		return 0, err
	}
	raw, _, err := st.Read(ctx, taskfiles.StateFile, taskfiles.MaxKiraFileBytes)
	if errors.Is(err, store.ErrNotExist) || errors.Is(err, store.ErrTooLarge) {
		return 0, nil // no usable file: count from 0
	}
	if err != nil {
		return 0, err
	}
	m := revLine.FindSubmatch(raw)
	if m == nil {
		return 0, nil
	}
	n, _ := strconv.Atoi(string(m[1]))
	return n, nil
}

func (df *detailsFiles) writeKira(ctx context.Context, taskID, rel string, kind taskfiles.Kind, data []byte) error {
	df.setKira(taskID, rel, data)
	st, err := df.openCtx(ctx, taskID)
	if err != nil {
		return err
	}
	rows, err := df.idx.Files(taskID)
	if err != nil {
		return err
	}
	var row model.TaskFile
	for _, r := range rows {
		if r.RelPath == rel {
			row = r
		}
	}
	return df.writeWanted(ctx, st, taskID, wantFile{rel: rel, kind: kind, data: data, force: true}, row, string(taskfiles.RoleKira))
}

func (df *detailsFiles) setKira(taskID, rel string, data []byte) {
	s := &df.b.stateFiles
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.kira == nil {
		s.kira = map[string]map[string][]byte{}
	}
	if s.kira[taskID] == nil {
		s.kira[taskID] = map[string][]byte{}
	}
	s.kira[taskID][rel] = data
}

func (df *detailsFiles) kiraBytes(taskID, rel string) []byte {
	s := &df.b.stateFiles
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.kira[taskID][rel]
}

func (b *TaskBoard) sharedAttach() *attachCache {
	s := &b.stateFiles
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.attach == nil {
		s.attach = b.newAttachCache()
	}
	return s.attach
}

func (b *TaskBoard) renderState(ctx context.Context, taskID string, facts map[string]rowFacts) (stateDoc, error) {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return stateDoc{}, err
	}
	info, err := b.spaceInfoWith(ctx, tc, true, b.sharedAttach())
	if err != nil {
		return stateDoc{}, err
	}
	task, err := b.stateTask(tc)
	if err != nil {
		return stateDoc{}, err
	}
	rows, err := b.files.idx.Files(taskID)
	if err != nil {
		return stateDoc{}, err
	}
	doc := stateDoc{
		Task: task, FileSaves: fileSaves(rows),
		Repos: make([]stateRepo, 0, len(info.Repos)), Registered: make([]stateRegistered, 0, len(info.Registered)),
		Operations: []stateOp{},
	}
	if v, err := b.timelineOf(taskID); err == nil {
		doc.Task.Step, doc.Task.Workflow = stateStep{Name: v.current}, v.picked
		if len(v.steps) > 0 {
			doc.Task.Steps = FormatSteps(v.steps)
		}
	}
	for i, r := range info.Repos {
		sr := stateRepo{Repo: r.Repo, Worktree: r.Worktree, Mismatch: r.Mismatch}
		if r.Branch != nil {
			sr.Branch = *r.Branch
		}
		sr.Prepare, sr.Note = prepareOfInfo(r.Setup)
		if i < len(tc.branches) {
			br := tc.branches[i]
			sr.Base = br.Base
			if f, ok := facts[br.ID]; ok && f.branch == br.Name {
				sr.Facts = f.facts
				if f.facts.PR != nil {
					pr := *f.facts.PR // the write stamps its copy
					sr.Facts.PR = &pr
				}
			}
			if failed := b.withWorktreeOp(adewire.Branch{ID: br.ID}).WorktreeError; failed != "" {
				note := "worktree: " + taskfiles.OneLine(failed, maxStateText)
				if sr.Note != "" {
					note += "; " + sr.Note
				}
				sr.Note = note
			}
		}
		doc.Repos = append(doc.Repos, sr)
	}
	for _, r := range info.Registered {
		doc.Registered = append(doc.Registered, stateRegistered{Name: r.Name, Nickname: r.Nickname, Path: r.Path})
	}
	ops, _ := b.ListOperations(ctx, taskID)
	for _, o := range ops {
		doc.Operations = append(doc.Operations, stateOp{OpID: o.OpID, Kind: o.Kind, Subject: o.Subject, Status: "waiting", StartedAt: o.StartedAt})
	}
	if doc.Chain, err = b.stateChain(tc); err != nil {
		return stateDoc{}, err
	}
	doc.Pending = b.statePending(taskID)
	return doc, nil
}

// stateTask is the task block of a live task, without the step list.
func (b *TaskBoard) stateTask(tc *taskCtx) (stateTaskInfo, error) {
	statuses, err := b.deps.Tasks.LatestStatuses([]string{tc.task.ID})
	if err != nil {
		return stateTaskInfo{}, err
	}
	denial, err := b.stateDenial(tc.task.ID)
	if err != nil {
		return stateTaskInfo{}, err
	}
	return stateTaskInfo{
		ID: tc.task.ID, Title: taskTitle(tc.task, tc.branches), Kind: tc.task.Kind, Done: tc.task.DoneAt != nil,
		Status: statuses[tc.task.ID], Note: b.kindNoteText(tc.task), SandboxDenial: denial,
	}, nil
}

// stateDenial is the task's standing sandbox denial, nil without one.
func (b *TaskBoard) stateDenial(taskID string) (*stateDenial, error) {
	standing, err := b.deps.Tasks.SandboxDenials([]string{taskID})
	if err != nil {
		return nil, fmt.Errorf("ade: sandbox denials: %w", err)
	}
	e, ok := standing[taskID]
	if !ok {
		return nil, nil
	}
	ev := decodeEvent(e)
	return &stateDenial{Op: capBytes(ev.Op, maxDenialText), Target: capBytes(ev.Target, maxDenialText), At: kiratime.MsToISO(ev.At)}, nil
}

// fileSaves lists the accepted agent writes, newest first; a proof folder is one entry with its
// newest time. Kira's and the user's writes are no news to an agent.
func fileSaves(rows []model.TaskFile) []stateFileSave {
	newest := map[string]int64{}
	for _, r := range rows {
		by := taskfiles.Role(r.AcceptedBy)
		if r.Review != model.TaskFileAccepted || r.AcceptedAt <= 0 || by == taskfiles.RoleUser || by == taskfiles.RoleKira ||
			taskfiles.Kind(r.Kind).KiraOwned() {
			continue
		}
		rel := r.RelPath
		if slug := taskfiles.Classify(rel).Slug; slug != "" {
			rel = "proofs/" + slug + "/" + taskfiles.ProofFile
		}
		newest[rel] = max(newest[rel], r.AcceptedAt)
	}
	paths := slices.SortedFunc(maps.Keys(newest), func(a, c string) int {
		return cmp.Or(cmp.Compare(newest[c], newest[a]), cmp.Compare(a, c))
	})
	paths = paths[:min(len(paths), maxStateSaves)]
	out := make([]stateFileSave, 0, len(paths))
	for _, p := range paths {
		out = append(out, stateFileSave{Path: p, At: kiratime.MsToISO(newest[p])})
	}
	return out
}

// prepareOfInfo is the prepare status and its note: what failed, or what to do.
func prepareOfInfo(s agentmcp.SetupInfo) (status, note string) {
	switch s.State {
	case model.AdeSetupReady:
		return "ready", ""
	case model.AdeSetupRunning:
		return "running", s.Note
	case model.AdeSetupFailed:
		return "failed", cmpNonEmpty(s.Note, "the prepare script failed") + "; call state worktree.prepare to retry"
	case agentmcp.SetupApproval:
		return "approval", "waiting for the user to approve the prepare script"
	}
	return "none", "call state worktree.prepare before running code"
}

// stateParentOf is the parent a child task's state and brief name; nil for a top-level task.
func (b *TaskBoard) stateParentOf(t model.AdeTask) *stateParent {
	if t.ParentID == "" {
		return nil
	}
	p, err := b.deps.Tasks.GetTask(t.ParentID)
	if err != nil {
		return nil
	}
	return &stateParent{ID: p.ID, Title: cmpNonEmpty(p.Title, p.JiraKey), Path: "../" + pathSegment(p.ID) + "/"}
}

func (b *TaskBoard) stateChain(tc *taskCtx) (*stateChain, error) {
	chain := &stateChain{Children: []stateChild{}}
	chain.Parent = b.stateParentOf(tc.task)
	children, _, err := b.deps.Tasks.ChildTasks(tc.task.ID, "all", maxChildTasks)
	if err != nil {
		return nil, err
	}
	if len(children) > 0 {
		kids, err := b.stateChildren(children)
		if err != nil {
			return nil, err
		}
		chain.Children = kids
	}
	if chain.Parent == nil && len(chain.Children) == 0 {
		return nil, nil
	}
	return chain, nil
}

func (b *TaskBoard) stateChildren(children []model.AdeTask) ([]stateChild, error) {
	taskIDs := make([]string, len(children))
	for i, t := range children {
		taskIDs[i] = t.ID
	}
	stepOf, err := b.currentSteps(taskIDs)
	if err != nil {
		return nil, err
	}
	lastByTask, err := b.deps.Tasks.LatestHandovers(taskIDs)
	if err != nil {
		return nil, err
	}
	out := make([]stateChild, 0, len(children))
	for _, t := range children {
		c := stateChild{ID: t.ID, Title: cmpNonEmpty(cmpNonEmpty(t.Title, t.JiraKey), "New task"), Step: stepOf[t.ID], Archived: t.ArchivedAt != nil}
		c.Done = t.DoneAt != nil
		if last, ok := lastByTask[t.ID]; ok {
			if last.RelPath != "" {
				c.LastHandover = "../" + pathSegment(t.ID) + "/" + last.RelPath
			}
			c.Preview = capBytes(last.Body, lastHandoverBytes)
		}
		out = append(out, c)
	}
	return out, nil
}

func (b *TaskBoard) statePending(taskID string) []statePending {
	reqs := b.openAgentRequestsOf(taskID)
	out := make([]statePending, 0, len(reqs))
	for _, r := range reqs {
		out = append(out, statePending{ID: r.ref, Kind: r.kind, Subject: r.item.Target.Name, Since: kiratime.MsToISO(r.item.CreatedAt)})
	}
	slices.SortFunc(out, func(a, c statePending) int {
		if d := cmpString(a.Kind, c.Kind); d != 0 {
			return d
		}
		return cmpString(a.ID, c.ID)
	})
	return out
}

func cmpString(a, b string) int {
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

// capBytes cuts s to n bytes on a rune boundary.
func capBytes(s string, n int) string {
	if len(s) <= n {
		return s
	}
	cut := s[:n]
	for !utf8.ValidString(cut) {
		cut = cut[:len(cut)-1]
	}
	return cut
}
