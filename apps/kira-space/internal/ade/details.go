package ade

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"path/filepath"
	"regexp"
	"slices"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/internal/agentmcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

// Details content lives in files under <home>/tasks/<taskId>/; SQLite keeps cache and state. The
// mirror never overwrites an unsettled file.

// detailsFiles is a board's file layer: submit service and cache writer; nil without a files root.
type detailsFiles struct {
	b          *TaskBoard
	svc        *taskfiles.Service
	blobs      *store.Blobs
	idx        taskfiles.Index
	proofIndex func(taskID string) []taskfiles.ReadmeProof
	cache      repos.DetailsCache
	root       string

	mu sync.Mutex
	// fileErrs holds open problems of agent writes, by task and path.
	fileErrs map[string]map[string]fileError

	hostMemo sync.Map // task id -> host id
}

// forgetTask drops the per-task state of a task leaving the board: file errors and host memo.
func (df *detailsFiles) forgetTask(taskID string) {
	df.mu.Lock()
	delete(df.fileErrs, taskID)
	df.mu.Unlock()
	df.hostMemo.Delete(taskID)
}

// fileError is the last invalid agent write of one path.
type fileError struct {
	line int
	msg  string
}

func (b *TaskBoard) initDetails() {
	d := b.deps
	if d.FilesDir == "" || d.TaskFiles == nil || d.Tasks == nil {
		return
	}
	df := &detailsFiles{
		b: b, idx: taskfiles.RepoIndex(d.TaskFiles), cache: repos.DetailsCache{Dialect: d.Tasks.Dialect}, root: d.FilesDir,
		fileErrs: map[string]map[string]fileError{},
	}
	h := &detailsHandlers{b: b, df: df}
	cfg := taskfiles.Config{
		Index: df.idx,
		Open:  df.open,
		Handlers: map[taskfiles.Kind]taskfiles.Handler{
			taskfiles.KindNote: h, taskfiles.KindDraft: h, taskfiles.KindHandover: h, taskfiles.KindLinks: h, taskfiles.KindReadme: h,
			taskfiles.KindTask: h, taskfiles.KindState: h,
		},
		Events: detailsEvents{b},
		Now:    d.Now,
	}
	if d.Proofs != nil && d.Proofs.Blobs() != nil {
		cfg.Proof = &taskfiles.ProofConfig{Cache: repos.ProofCache{Dialect: d.Tasks.Dialect}, Blobs: d.Proofs.Blobs(), NewID: ids.NewID}
		d.Proofs.SetOnDelete(b.proofDelete)
		df.blobs = d.Proofs.Blobs()
	}
	df.proofIndex = b.proofIndex
	df.svc = taskfiles.New(cfg)
	b.files = df
	b.sweepBlobs()
}

// blobGrace is the age an unreferenced blob needs before a sweep (wall time): a submit stores blobs
// before committing rows.
const blobGrace = time.Hour

func (b *TaskBoard) sweepBlobs() {
	df := b.files
	if df == nil || df.blobs == nil || b.deps.TaskFiles == nil {
		return
	}
	b.goTracked(func() { sweepBlobs(df.blobs, b.deps.TaskFiles, time.Now().Add(-blobGrace)) })
}

func sweepBlobs(blobs *store.Blobs, files *repos.TaskFilesRepo, cutoff time.Time) {
	live, err := files.LiveBlobKeys()
	if err != nil {
		slog.Warn("ade: blob sweep: read live keys", "scope", "ade", "err", err)
		return
	}
	n, err := blobs.Sweep(live, cutoff)
	if err != nil {
		slog.Warn("ade: blob sweep", "scope", "ade", "removed", n, "err", err)
		return
	}
	if n > 0 {
		slog.Info("ade: blob sweep", "scope", "ade", "removed", n)
	}
}

// open is the Store of a task's folder: a folder here, or the host's for a host task.
func (df *detailsFiles) open(taskID string) (store.Store, error) {
	return df.openCtx(df.b.ctx, taskID)
}

// openCtx is open under ctx, which may forbid starting the task's host (withoutHostStart).
func (df *detailsFiles) openCtx(ctx context.Context, taskID string) (store.Store, error) {
	host, err := df.hostOf(taskID)
	if err != nil {
		return nil, err
	}
	if host == "" {
		return store.NewLocal(filepath.Join(df.root, pathSegment(taskID)))
	}
	return df.b.hostStore(ctx, host, taskID)
}

// hostOf is a task's host, "" for Local or a task no longer there. A task's host never changes,
// so a found answer is kept.
func (df *detailsFiles) hostOf(taskID string) (string, error) {
	if h, ok := df.hostMemo.Load(taskID); ok {
		return h.(string), nil
	}
	host, err := df.b.hostOfTask(taskID)
	switch {
	case errors.Is(err, repos.ErrTaskNotFound):
		return "", nil
	case err != nil:
		return "", err
	}
	df.hostMemo.Store(taskID, host)
	return host, nil
}

type detailsSession struct {
	key string
	// step is the rail step a step agent works on; "" takes the current one.
	step string
	role taskfiles.Role
}

type detailsCtxKey struct{}

type taskCtxKey struct{}

// taskCall is the task as a handler call sees it, loaded before the index transaction; handlers
// must not load either.
type taskCall struct {
	tc   *taskCtx
	step string
}

func (b *TaskBoard) taskCallOf(tc *taskCtx) taskCall {
	return taskCall{tc: tc, step: b.currentStepID(tc)}
}

func withTaskCall(ctx context.Context, c taskCall) context.Context {
	return context.WithValue(ctx, taskCtxKey{}, c)
}

func (b *TaskBoard) ctxWithTask(ctx context.Context, taskID string) context.Context {
	if tc, err := b.loadTaskCtx(taskID); err == nil {
		return withTaskCall(ctx, b.taskCallOf(tc))
	}
	return ctx
}

func (h *detailsHandlers) taskOf(ctx context.Context, taskID string) (taskCall, error) {
	if c, ok := ctx.Value(taskCtxKey{}).(taskCall); ok && c.tc.task.ID == taskID {
		return c, nil
	}
	return taskCall{}, fmt.Errorf("ade: task %s not loaded for the files call", taskID)
}

func withDetailsSession(ctx context.Context, s detailsSession) context.Context {
	return context.WithValue(ctx, detailsCtxKey{}, s)
}

func detailsSessionOf(ctx context.Context) detailsSession {
	s, _ := ctx.Value(detailsCtxKey{}).(detailsSession)
	if s.role == "" {
		s.role = taskfiles.RoleKira
	}
	return s
}

var slugBad = regexp.MustCompile(`[^A-Za-z0-9_-]+`)

func fileSlug(id string) string {
	s := strings.Trim(slugBad.ReplaceAllString(id, "-"), "-_")
	if s == "" {
		return "step"
	}
	return s
}

// draftRel is a step's draft file.
func draftRel(stepID string) string {
	return "handovers/draft-" + fileSlug(stepID) + ".md"
}

func noteRel(h model.AdeHandover) string {
	return "notes/" + time.UnixMilli(h.CreatedAt).UTC().Format("20060102T150405") + "-" + fileSlug(h.ID) + ".md"
}

var handedOrdinal = regexp.MustCompile(`^handovers/([0-9]{4})-`)

func handedRel(n int, h model.AdeHandover) string {
	from := cmpNonEmpty(fileSlugOrEmpty(h.FromStepID), "task")
	to := cmpNonEmpty(fileSlugOrEmpty(h.ToStepID), "done")
	return fmt.Sprintf("handovers/%04d-%s-to-%s.md", n, from, to)
}

func fileSlugOrEmpty(id string) string {
	if id == "" {
		return ""
	}
	return fileSlug(id)
}

func sha(b []byte) string {
	h := sha256.Sum256(b)
	return hex.EncodeToString(h[:])
}

type wantFile struct {
	rel  string
	data []byte
	// rowID is the handover row whose rel_path the write records; "" for links and README.
	rowID      string
	kind       taskfiles.Kind
	force      bool
	renameFrom string
}

type mirrorOpts struct {
	// by is the writer recorded on written files: "user" for UI actions, else "kira".
	by string
	// force lists handover row ids rewritten even over an unsettled edit.
	force []string
	links bool
	// drop removes the file of a vanished row even over an unsettled edit.
	drop bool
}

var userMirror = mirrorOpts{by: string(taskfiles.RoleUser)}

func userEdit(links bool, rowIDs ...string) mirrorOpts {
	return mirrorOpts{by: string(taskfiles.RoleUser), force: rowIDs, links: links, drop: true}
}

// mirrorTask writes the task's cached notes, handovers and links to files; caller holds the task
// lock if any.
func (b *TaskBoard) mirrorTask(taskID string, o mirrorOpts) {
	if b.files == nil {
		return
	}
	if err := b.files.mirror(b, taskID, o); err != nil {
		slog.Warn("ade: mirror task files", "scope", "ade", "task", taskID, "err", err)
	}
	b.markStateDirty(taskID, false)
}

func (df *detailsFiles) mirror(b *TaskBoard, taskID string, o mirrorOpts) error {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return nil // archived tasks keep the files they have
	}
	call := b.taskCallOf(tc)
	ctx := withTaskCall(b.ctx, call)
	if o.by == "" {
		o.by = string(taskfiles.RoleKira)
	}
	want, err := df.wanted(b, call, o)
	if err != nil {
		return err
	}
	st, err := df.open(taskID)
	if err != nil {
		return err
	}
	rows, err := df.idx.Files(taskID)
	if err != nil {
		return err
	}
	byRel := make(map[string]model.TaskFile, len(rows))
	for _, r := range rows {
		byRel[r.RelPath] = r
	}
	var errs []error
	wanted := make(map[string]bool, len(want))
	for _, w := range want {
		wanted[w.rel] = true
		if err := df.writeWanted(ctx, st, taskID, w, byRel[w.rel], o.by); err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", w.rel, err))
		}
	}
	for _, r := range rows {
		if wanted[r.RelPath] || !mirroredKind(r.Kind) || r.Review != model.TaskFileAccepted {
			continue
		}
		if err := df.dropStale(ctx, st, taskID, r, o.drop); err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", r.RelPath, err))
		}
	}
	return errors.Join(errs...)
}

func mirroredKind(k string) bool {
	switch taskfiles.Kind(k) {
	case taskfiles.KindNote, taskfiles.KindDraft, taskfiles.KindHandover, taskfiles.KindLinks:
		return true
	}
	return false
}

// wanted builds every file the task cache calls for; rows with no file yet get their path here.
func (df *detailsFiles) wanted(b *TaskBoard, call taskCall, o mirrorOpts) ([]wantFile, error) {
	tc := call.tc
	taskID := tc.task.ID
	rows, err := b.deps.Tasks.Handovers(taskID)
	if err != nil {
		return nil, err
	}
	force := map[string]bool{}
	for _, id := range o.force {
		force[id] = true
	}
	out := planHandoverFiles(tc, rows, force)
	links, err := df.currentLinks(b, taskID)
	if err != nil {
		return nil, err
	}
	// Always present, so the agent sees the entry shape before it files a link.
	out = append(out, wantFile{rel: taskfiles.LinksFile, kind: taskfiles.KindLinks, data: renderLinks(links), force: o.links})
	return append(out, df.wantedKira(call)...), nil
}

// wantedKira is the files only Kira writes that render from the task alone; state.yaml is written
// by its own writer.
func (df *detailsFiles) wantedKira(call taskCall) []wantFile {
	readme := df.readmeText(call.tc, call.step)
	return []wantFile{
		{rel: taskfiles.ReadmeFile, kind: taskfiles.KindReadme, data: []byte(readme), force: true},
		{rel: taskfiles.TaskFile, kind: taskfiles.KindTask, data: df.taskYAML(call.tc), force: true},
	}
}

// restoreKiraFiles puts back the files only Kira writes and returns those it could not. It never
// deletes one for good; an archived or gone task keeps its last write.
func (b *TaskBoard) restoreKiraFiles(ctx context.Context, taskID string, rels []string) (failed []string, err error) {
	df := b.files
	if _, err := b.loadTaskCtx(taskID); err != nil {
		return nil, nil
	}
	// Opened before any write: Service.Write opens under the board context, which starts a stopped
	// host.
	st, err := df.openCtx(withoutHostStart(ctx), taskID)
	if err != nil {
		return rels, err
	}
	var errs []error
	for _, rel := range rels {
		if err := b.restoreKiraFile(withoutHostStart(ctx), st, taskID, rel); err != nil {
			failed = append(failed, rel)
			errs = append(errs, fmt.Errorf("%s: %w", rel, err))
		}
	}
	return failed, errors.Join(errs...)
}

func (b *TaskBoard) restoreKiraFile(ctx context.Context, st store.Store, taskID, rel string) error {
	// A link or folder in the file's place fails every write.
	info, err := st.Stat(ctx, rel)
	if errors.Is(err, store.ErrUnsafe) || (err == nil && info.Dir) {
		err = removeInPlace(ctx, st, rel)
	}
	if err != nil && !errors.Is(err, store.ErrNotExist) {
		return err
	}
	if rel == taskfiles.StateFile {
		return b.restoreState(ctx, taskID)
	}
	df := b.files
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return nil
	}
	call := b.taskCallOf(tc)
	rows, err := df.idx.Files(taskID)
	if err != nil {
		return err
	}
	for _, w := range df.wantedKira(call) {
		if w.rel != rel {
			continue
		}
		var row model.TaskFile
		for _, r := range rows {
			if r.RelPath == rel {
				row = r
			}
		}
		return df.writeWanted(withTaskCall(ctx, call), st, taskID, w, row, string(taskfiles.RoleKira))
	}
	return nil
}

// removeInPlace removes what sits at rel, a link itself and never its target: a local store
// refuses a link even to remove it.
func removeInPlace(ctx context.Context, st store.Store, rel string) error {
	if r, ok := st.(store.Rooted); ok {
		return fileservice.Host().RemoveAll(filepath.Join(r.Root(), rel))
	}
	return st.Remove(ctx, rel)
}

// restoreState writes the last rendered state.yaml again, same rev; with none since the app
// started it renders one.
func (b *TaskBoard) restoreState(ctx context.Context, taskID string) error {
	df := b.files
	w := b.stateWriterOf(taskID)
	raw := df.kiraBytes(taskID, taskfiles.StateFile)
	if w == nil {
		if raw == nil {
			b.writeStateNow(taskID)
			return nil
		}
		return df.writeKira(ctx, taskID, taskfiles.StateFile, taskfiles.KindState, raw)
	}
	var gathered map[string]rowFacts
	if raw == nil {
		gathered = b.stateFacts(b.ctx, taskID, false) // before the writer lock, as writeState does
	}
	// A render in flight finishes first and its bytes are the ones restored.
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.archived {
		return nil
	}
	if raw = df.kiraBytes(taskID, taskfiles.StateFile); raw != nil {
		return df.writeKira(ctx, taskID, taskfiles.StateFile, taskfiles.KindState, raw)
	}
	w.last = nil
	return b.writeStateLocked(df, taskID, w, gathered)
}

// writeWanted writes one file when cache and accepted copy differ and the disk holds nothing
// unsettled.
func (df *detailsFiles) writeWanted(ctx context.Context, st store.Store, taskID string, w wantFile, row model.TaskFile, by string) error {
	if w.renameFrom != "" {
		if err := df.svc.Delete(ctx, taskID, w.renameFrom, by, nil); err != nil {
			return err
		}
	}
	wantSum := sha(w.data)
	hasRow := row.TaskID != ""
	info, statErr := st.Stat(ctx, w.rel)
	exists := statErr == nil
	if statErr != nil && !errors.Is(statErr, store.ErrNotExist) {
		return statErr
	}
	if exists && hasRow && row.Review == model.TaskFileAccepted && row.Size == info.Size && row.Version == string(info.Version) && row.AcceptedSHA256 == wantSum {
		return df.recordRel(ctx, taskID, w)
	}
	if exists {
		raw, _, err := st.Read(ctx, w.rel, taskfiles.MaxBytes(w.kind, w.rel))
		if err != nil && !errors.Is(err, store.ErrTooLarge) {
			return err
		}
		diskSum := sha(raw)
		switch {
		case err == nil && diskSum == wantSum && hasRow && row.AcceptedSHA256 == wantSum:
			return df.recordRel(ctx, taskID, w)
		case err == nil && diskSum == wantSum:
		case w.kind == taskfiles.KindLinks && err == nil && df.sameLinks(raw, w.data):
			return nil
		case !w.force && !(hasRow && err == nil && row.AcceptedSHA256 == diskSum):
			return nil // an edit nobody settled stays on disk
		}
	}
	return df.svc.Write(ctx, taskID, w.rel, w.data, by, func(tx taskfiles.Tx) error {
		if w.rowID == "" {
			return nil
		}
		return df.cache.SetHandoverRel(tx.Querier(), w.rowID, w.rel)
	})
}

func (df *detailsFiles) recordRel(_ context.Context, taskID string, w wantFile) error {
	if w.rowID == "" {
		return nil
	}
	return df.idx.InTx(func(tx taskfiles.Tx) error {
		h, err := df.cache.HandoverByRel(tx.Querier(), taskID, w.rel)
		if err != nil || h != nil {
			return err
		}
		return df.cache.SetHandoverRel(tx.Querier(), w.rowID, w.rel)
	})
}

// dropStale removes a gone row's file unless the disk holds an unsettled edit.
func (df *detailsFiles) dropStale(ctx context.Context, st store.Store, taskID string, r model.TaskFile, force bool) error {
	raw, _, err := st.Read(ctx, r.RelPath, taskfiles.MaxBytes(taskfiles.Kind(r.Kind), r.RelPath))
	switch {
	case errors.Is(err, store.ErrNotExist):
	case err != nil:
		return err
	case !force && sha(raw) != r.AcceptedSHA256:
		return nil
	}
	return df.svc.Delete(ctx, taskID, r.RelPath, string(taskfiles.RoleKira), nil)
}

type linkYAML struct {
	Kind  string `yaml:"kind"`
	Title string `yaml:"title,omitempty"`
	URL   string `yaml:"url,omitempty"`
	Ref   string `yaml:"ref,omitempty"`
}

// unknownKeyError is a key links.yaml does not take, with its 1-based line.
type unknownKeyError struct {
	key  string
	line int
}

func (e *unknownKeyError) Error() string {
	return fmt.Sprintf("line %d: unknown key %q", e.line, e.key)
}

// UnmarshalYAML takes a bare URL item as a link and rejects an unknown key (a node decode is not
// strict, unlike the file's decoder).
func (l *linkYAML) UnmarshalYAML(n *yaml.Node) error {
	if n.Kind == yaml.ScalarNode {
		l.URL = n.Value
		return nil
	}
	if n.Kind == yaml.MappingNode {
		for i := 0; i+1 < len(n.Content); i += 2 {
			switch k := n.Content[i]; k.Value {
			case "kind", "title", "url", "ref":
			default:
				return &unknownKeyError{key: k.Value, line: k.Line}
			}
		}
	}
	type plain linkYAML
	return n.Decode((*plain)(l))
}

type linksFile struct {
	Jira *struct {
		Key string `yaml:"key"`
		URL string `yaml:"url,omitempty"`
	} `yaml:"jira"`
	PR    string     `yaml:"pr"`
	Links []linkYAML `yaml:"links"`
}

type linksDoc struct{ taskfiles.Links }

func normLinkURL(u string) string { return strings.TrimRight(strings.TrimSpace(u), "/") }

func entryOfArtifact(a model.AdeTaskArtifact) taskfiles.LinkEntry {
	return taskfiles.LinkEntry{Kind: a.Kind, Title: a.Title, URL: normLinkURL(a.URL), Ref: a.Ref}
}

func (df *detailsFiles) currentLinks(b *TaskBoard, taskID string) (linksDoc, error) {
	var out linksDoc
	err := df.idx.InTx(func(tx taskfiles.Tx) error {
		var err error
		out, err = df.linksIn(tx, taskID)
		return err
	})
	return out, err
}

func (df *detailsFiles) linksIn(tx taskfiles.Tx, taskID string) (linksDoc, error) {
	slots, err := df.cache.Slots(tx.Querier(), taskID)
	if err != nil {
		return linksDoc{}, err
	}
	arts, err := df.cache.Artifacts(tx.Querier(), taskID)
	if err != nil {
		return linksDoc{}, err
	}
	out := linksDoc{taskfiles.Links{JiraKey: slots.JiraKey, JiraURL: normLinkURL(slots.JiraURL), PR: normLinkURL(slots.HostURL)}}
	for _, a := range arts {
		out.Entries = append(out.Entries, entryOfArtifact(a))
	}
	return out, nil
}

func (df *detailsFiles) sameLinks(disk, want []byte) bool {
	id := func(a agentmcp.ArtifactInput) agentmcp.ArtifactInput { return a }
	a, err1 := parseLinks(disk, id)
	b, err2 := parseLinks(want, id)
	if err1 != nil || err2 != nil {
		return false
	}
	return len(taskfiles.DiffLinks(a.Links, b.Links)) == 0
}

func renderLinks(l linksDoc) []byte {
	var sb strings.Builder
	sb.WriteString(taskfiles.Header(taskfiles.KindLinks))
	if l.JiraKey != "" || l.JiraURL != "" {
		node := yaml.Node{Kind: yaml.MappingNode, Style: yaml.FlowStyle}
		node.Content = append(node.Content, scalar("key"), scalar(l.JiraKey))
		if l.JiraURL != "" {
			node.Content = append(node.Content, scalar("url"), scalar(l.JiraURL))
		}
		sb.WriteString("jira: " + marshalNode(&node) + "\n")
	}
	if l.PR != "" {
		sb.WriteString("pr: " + marshalNode(scalar(l.PR)) + "\n")
	}
	if len(l.Entries) == 0 {
		sb.WriteString("links: []\n")
	} else {
		sb.WriteString("links:\n")
		for _, e := range l.Entries {
			node := yaml.Node{Kind: yaml.MappingNode, Style: yaml.FlowStyle}
			add := func(k, v string) {
				if v != "" {
					node.Content = append(node.Content, scalar(k), scalar(v))
				}
			}
			add("kind", e.Kind)
			add("title", e.Title)
			add("url", e.URL)
			add("ref", e.Ref)
			sb.WriteString("  - " + marshalNode(&node) + "\n")
		}
	}
	return []byte(sb.String())
}

func scalar(s string) *yaml.Node { return &yaml.Node{Kind: yaml.ScalarNode, Value: s} }

func marshalNode(n *yaml.Node) string {
	out, err := yaml.Marshal(n)
	if err != nil {
		panic("ade: marshal links node: " + err.Error())
	}
	return strings.TrimRight(string(out), "\n")
}

var (
	yamlLine         = regexp.MustCompile(`line (\d+)`)
	yamlUnknownField = regexp.MustCompile(`line (\d+): field (\S+) not found`)
)

const linksKeysText = `; top keys are jira, pr, links; a link has kind, title, url, ref.`

// linksParseError names the fix for a decode failure: an unknown key lists the valid ones.
func linksParseError(err error) *taskfiles.ParseError {
	var uk *unknownKeyError
	if errors.As(err, &uk) {
		return &taskfiles.ParseError{Line: uk.line, Msg: fmt.Sprintf("unknown key %q%s", uk.key, linksKeysText)}
	}
	if m := yamlUnknownField.FindStringSubmatch(err.Error()); m != nil {
		line, _ := strconv.Atoi(m[1])
		return &taskfiles.ParseError{Line: line, Msg: fmt.Sprintf("unknown key %q%s", m[2], linksKeysText)}
	}
	pe := &taskfiles.ParseError{Msg: strings.TrimPrefix(err.Error(), "yaml: ")}
	if m := yamlLine.FindStringSubmatch(err.Error()); m != nil {
		pe.Line, _ = strconv.Atoi(m[1])
	}
	return pe
}

// linkTitle is the title of an entry with none: URL host and path (scheme stripped), else the ref.
func linkTitle(url, ref string) string {
	if _, rest, ok := strings.Cut(strings.TrimSpace(url), "://"); ok && rest != "" {
		return strings.TrimRight(rest, "/")
	}
	return strings.TrimSpace(ref)
}

func parseLinks(raw []byte, norm func(agentmcp.ArtifactInput) agentmcp.ArtifactInput) (linksDoc, error) {
	var f linksFile
	dec := yaml.NewDecoder(strings.NewReader(string(raw)))
	dec.KnownFields(true)
	if err := dec.Decode(&f); err != nil && !errors.Is(err, io.EOF) {
		return linksDoc{}, linksParseError(err)
	}
	out := linksDoc{}
	if f.Jira != nil {
		out.JiraKey, out.JiraURL = strings.TrimSpace(f.Jira.Key), normLinkURL(f.Jira.URL)
	}
	out.PR = normLinkURL(f.PR)
	if out.PR != "" && !strings.HasPrefix(out.PR, "https://") && !strings.HasPrefix(out.PR, "http://") {
		return linksDoc{}, &taskfiles.ParseError{Msg: "pr must be an http or https address"}
	}
	seen := map[string]bool{}
	for i, e := range f.Links {
		in := agentmcp.ArtifactInput{Kind: e.Kind, Title: e.Title, URL: e.URL, Ref: e.Ref}
		if strings.TrimSpace(in.Kind) == "" {
			in.Kind = agentmcp.ArtifactLink
		}
		if strings.TrimSpace(in.Title) == "" {
			in.Title = linkTitle(in.URL, in.Ref)
		}
		clean, msg := agentmcp.CleanArtifact(in)
		if strings.HasPrefix(msg, "unknown kind") {
			msg += " Entry: " + taskfiles.LinkEntryExample + "."
		}
		if msg == "" {
			clean = norm(clean)
		}
		if msg != "" {
			return linksDoc{}, &taskfiles.ParseError{Msg: fmt.Sprintf("links[%d]: %s", i, msg)}
		}
		entry := taskfiles.LinkEntry{Kind: clean.Kind, Title: clean.Title, URL: normLinkURL(clean.URL), Ref: clean.Ref}
		if seen[entry.Key()] {
			return linksDoc{}, &taskfiles.ParseError{Msg: fmt.Sprintf("links[%d]: the same link is listed twice", i)}
		}
		seen[entry.Key()] = true
		out.Entries = append(out.Entries, entry)
	}
	return out, nil
}

// planHandoverFiles names every note, draft and handed row's file; a handed row gets the next
// ordinal. A nil tc names every draft plain (rows from before drafts had targets).
func planHandoverFiles(tc *taskCtx, rows []model.AdeHandover, force map[string]bool) []wantFile {
	// oldest first: ordinals follow the handed order
	rows = slices.Clone(rows)
	sort.SliceStable(rows, func(i, j int) bool { return rows[i].CreatedAt < rows[j].CreatedAt })
	next := 1
	for _, r := range rows {
		if m := handedOrdinal.FindStringSubmatch(r.RelPath); m != nil {
			if n, _ := strconv.Atoi(m[1]); n >= next {
				next = n + 1
			}
		}
	}
	var out []wantFile
	for _, r := range rows {
		if r.Source == model.AdeHandoverSourceChild {
			continue // a child's finish stays a row: it derives from the child
		}
		w := wantFile{rowID: r.ID, data: []byte(r.Body), force: force[r.ID]}
		switch {
		case r.State == model.AdeHandoverNote:
			w.rel, w.kind = cmpNonEmpty(r.RelPath, noteRel(r)), taskfiles.KindNote
		case r.State == model.AdeHandoverDraft:
			w.rel, w.kind = cmpNonEmpty(r.RelPath, draftRel(r.FromStepID)), taskfiles.KindDraft
		case r.State == model.AdeHandoverHanded:
			rel := r.RelPath
			if rel == "" || strings.HasPrefix(rel, "handovers/draft-") {
				w.renameFrom = rel
				rel = handedRel(next, r)
				next++
				w.force = true
			}
			w.rel, w.kind = rel, taskfiles.KindHandover
		default:
			continue
		}
		out = append(out, w)
	}
	return out
}
