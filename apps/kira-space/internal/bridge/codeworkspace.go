package bridge

import (
	"context"
	"errors"
	"sort"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/palette"
	"golang.org/x/sync/errgroup"
)

// CodeWorkspaceService is the bound surface for repo management, file reads and workspace open/close.
type CodeWorkspaceService struct {
	Deps appcore.Deps
	// Discovery and Runner mirror gitrpc's Deps seam: this workspace needs one read-only runner and the resolved
	// git.path, not the refcounted RepoEntry lifecycle gitsession.Registry owns.
	Discovery *gitclient.Discovery
	Runner    gitclient.Runner
	// Registry is internal/codeworkspace's per-repo session registry.
	Registry *codeworkspace.Registry
	// OnReposChanged fires after a successful repo-list mutation so other windows re-read the list.
	OnReposChanged func()

	// writeMu serializes WriteFile's hash-compare-and-replace across windows (one process).
	writeMu sync.Mutex
}

func (s *CodeWorkspaceService) reposChanged() {
	if s.OnReposChanged != nil {
		s.OnReposChanged()
	}
}

type CodeWorkspaceIDArgs struct {
	ID string `json:"id"`
}

type CodeWorkspaceImportArgs struct {
	Path string `json:"path"`
}

type CodeWorkspaceRenameArgs struct {
	ID   string `json:"id"`
	Name string `json:"name"`
}

type CodeWorkspaceSetColorArgs struct {
	ID    string `json:"id"`
	Color string `json:"color"`
}

type CodeWorkspaceSetHiddenArgs struct {
	ID     string `json:"id"`
	Hidden bool   `json:"hidden"`
}

type CodeWorkspaceReorderArgs struct {
	IDs []string `json:"ids"`
}

type CodeWorkspaceReadFileArgs struct {
	ID   string `json:"id"`
	Path string `json:"path"`
	// IfStat and IfHeadOid are optional: ReadFile and ReadDiff answer kind "unchanged", with no
	// content, for a side that still matches them. ReadFileForEdit ignores both.
	IfStat    *codeworkspace.FileStat `json:"ifStat,omitempty"`
	IfHeadOid string                  `json:"ifHeadOid,omitempty"`
}

// gitPathSetting reads git.path fresh on every call: a stale value is a correctness bug.
func (s *CodeWorkspaceService) gitPathSetting() string {
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		return ""
	}
	return settings.Git.GitPath
}

// session resolves id's code_repos row into a codeworkspace.Session, re-resolved on every request so a stale git.path is never trusted.
func (s *CodeWorkspaceService) session(ctx context.Context, id string) (*codeworkspace.Session, *model.CodeRepo, error) {
	repo, err := s.Deps.Repos.CodeRepos.Get(id)
	if err != nil {
		return nil, nil, ipcerr.Internal(err.Error())
	}
	if repo == nil {
		return nil, nil, ipcerr.T(ipcerr.CodeNotFound, "backend.space.codeWorkspace.repoNotFound.body", nil)
	}
	status := s.Discovery.Status(ctx, s.gitPathSetting())
	if status.Kind != "ok" {
		return nil, nil, ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}
	return s.Registry.Open(repo.ID, repo.Root, s.Runner, status.Path), repo, nil
}

// ListRepos returns every imported repository, sort_order then name (oldest-imported first until ReorderRepos).
func (s *CodeWorkspaceService) ListRepos() ([]model.CodeRepo, error) {
	return ipcerr.InternalResult(s.Deps.Repos.CodeRepos.List())
}

// CodeRepoHeadsArgs optionally scopes RepoHeads to specific rows; empty IDs answers every imported repository.
type CodeRepoHeadsArgs struct {
	IDs []string `json:"ids,omitempty"`
}

// CodeRepoHead is one repository row's checked-out branch, or why it has none: Head is nil for a bare
// repository or an unreadable row, and Error names why.
type CodeRepoHead struct {
	ID    string               `json:"id"`
	Head  *gitclient.HeadState `json:"head"`
	Error string               `json:"error,omitempty"`
}

// repoHeadsConcurrency mirrors gitclient's maxConcurrentReads: the same read-pool ceiling, applied across repositories.
const repoHeadsConcurrency = 4

// RepoHeads answers every imported repository's checked-out branch in one batched call instead of one bound call per row.
func (s *CodeWorkspaceService) RepoHeads(ctx context.Context, args CodeRepoHeadsArgs) ([]CodeRepoHead, error) {
	ctx = filesCtx(ctx)
	repos, err := s.Deps.Repos.CodeRepos.List()
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}
	if len(args.IDs) > 0 {
		want := make(map[string]bool, len(args.IDs))
		for _, id := range args.IDs {
			want[id] = true
		}
		filtered := repos[:0]
		for _, r := range repos {
			if want[r.ID] {
				filtered = append(filtered, r)
			}
		}
		repos = filtered
	}

	status := s.Discovery.Status(ctx, s.gitPathSetting())
	if status.Kind != "ok" {
		return nil, ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}

	results := make([]CodeRepoHead, len(repos))
	var g errgroup.Group
	g.SetLimit(repoHeadsConcurrency)
	for i, repo := range repos {
		results[i] = CodeRepoHead{ID: repo.ID}
		if repo.Root == "" {
			continue // a bare repository has no worktree, so no HEAD to show
		}
		g.Go(func() error {
			head, err := gitclient.ResolveHead(ctx, s.Runner, status.Path, repo.Root)
			if err != nil {
				results[i].Error = err.Error()
				return nil
			}
			results[i].Head = &head
			return nil
		})
	}
	g.Wait()
	return results, nil
}

// CodeRepoWorktreeLink is one repository row's place in the list: ParentID names the row it nests under, empty
// for a top-level repository. Error names why a row could not be read; such a row stays top-level, the safe default.
type CodeRepoWorktreeLink struct {
	ID       string `json:"id"`
	ParentID string `json:"parentId"`
	Error    string `json:"error,omitempty"`
}

// RepoWorktreeLinks groups every imported repository by its `--git-common-dir` and answers each row's anchor;
// a row with a non-empty ParentID nests under its anchor, never top-level.
func (s *CodeWorkspaceService) RepoWorktreeLinks(ctx context.Context) ([]CodeRepoWorktreeLink, error) {
	ctx = filesCtx(ctx)
	repos, err := s.Deps.Repos.CodeRepos.List()
	if err != nil {
		return nil, ipcerr.InternalErr(err)
	}

	status := s.Discovery.Status(ctx, s.gitPathSetting())
	if status.Kind != "ok" {
		return nil, ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}

	// CodeRepos.List() orders by (sort_order, name), which is not total (rows can share both): sort by
	// (SortOrder, CreatedAt, ID) so anchor selection is deterministic.
	sort.Slice(repos, func(i, j int) bool {
		if repos[i].SortOrder != repos[j].SortOrder {
			return repos[i].SortOrder < repos[j].SortOrder
		}
		if repos[i].CreatedAt != repos[j].CreatedAt {
			return repos[i].CreatedAt < repos[j].CreatedAt
		}
		return repos[i].ID < repos[j].ID
	})

	type identity struct {
		gitDir    string
		commonDir string
		err       string
	}
	identities := make([]identity, len(repos))
	var g errgroup.Group
	g.SetLimit(repoHeadsConcurrency)
	for i, repo := range repos {
		if repo.Root == "" {
			continue // a bare repository has no worktree
		}
		g.Go(func() error {
			gitDir, commonDir, err := gitclient.WorktreeIdentity(ctx, s.Runner, status.Path, repo.Root)
			if err != nil {
				identities[i].err = err.Error()
				return nil
			}
			identities[i].gitDir = gitDir
			identities[i].commonDir = commonDir
			return nil
		})
	}
	g.Wait()

	results := make([]CodeRepoWorktreeLink, len(repos))
	for i, repo := range repos {
		results[i] = CodeRepoWorktreeLink{ID: repo.ID, Error: identities[i].err}
	}

	// Group by commonDir, skipping errored or bare rows. Each group's anchor is its non-linked worktree (at most
	// one: only a main worktree's gitDir equals its commonDir), else the first row in the sort above.
	groups := make(map[string][]int)
	for i, id := range identities {
		if id.err != "" || id.commonDir == "" {
			continue
		}
		groups[id.commonDir] = append(groups[id.commonDir], i)
	}
	for _, idxs := range groups {
		anchor := idxs[0]
		for _, i := range idxs {
			if identities[i].gitDir == identities[i].commonDir {
				anchor = i
				break
			}
		}
		for _, i := range idxs {
			if i != anchor {
				results[i].ParentID = repos[anchor].ID
			}
		}
	}

	return results, nil
}

// ImportRepo identifies path via gitclient.Identify and stores it as a code_repos row: E_BAD_REQUEST for a bare
// repository or a non-git path, E_ALREADY_IMPORTED when repo_id is already stored.
func (s *CodeWorkspaceService) ImportRepo(ctx context.Context, args CodeWorkspaceImportArgs) (model.CodeRepo, error) {
	ctx = filesCtx(ctx)
	if args.Path == "" {
		return model.CodeRepo{}, ipcerr.Required("path")
	}
	status := s.Discovery.Status(ctx, s.gitPathSetting())
	if status.Kind != "ok" {
		return model.CodeRepo{}, ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}
	rec, err := codeworkspace.Import(ctx, s.Deps.Repos.CodeRepos, s.Runner, status.Path, args.Path, codeworkspace.ImportOptions{})
	switch {
	case errors.Is(err, codeworkspace.ErrNotRepo):
		return model.CodeRepo{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.notRepo.body", nil)
	case errors.Is(err, codeworkspace.ErrBare):
		return model.CodeRepo{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.bareRepo.body", nil)
	case errors.Is(err, codeworkspace.ErrAlreadyImported):
		if existing, ok := codeworkspace.ExistingRecord(err); ok && existing.Hidden {
			shown, serr := s.Deps.Repos.CodeRepos.SetHidden(existing.ID, false)
			if serr == nil {
				s.reposChanged()
			}
			return ipcerr.InternalResult(shown, serr)
		}
		return model.CodeRepo{}, ipcerr.T(ipcerr.CodeAlreadyImported, "backend.space.codeWorkspace.alreadyImported.body", nil)
	}
	if err == nil {
		s.reposChanged()
	}
	return ipcerr.InternalResult(rec, err)
}

func (s *CodeWorkspaceService) RenameRepo(args CodeWorkspaceRenameArgs) (model.CodeRepo, error) {
	if args.ID == "" {
		return model.CodeRepo{}, ipcerr.Required("id")
	}
	if args.Name == "" {
		return model.CodeRepo{}, ipcerr.Required("name")
	}
	rec, err := s.Deps.Repos.CodeRepos.Rename(args.ID, args.Name)
	if err == nil {
		s.reposChanged()
	}
	return ipcerr.InternalResult(rec, err)
}

func (s *CodeWorkspaceService) SetRepoColor(args CodeWorkspaceSetColorArgs) (model.CodeRepo, error) {
	if args.ID == "" {
		return model.CodeRepo{}, ipcerr.Required("id")
	}
	if !palette.Valid(args.Color) {
		return model.CodeRepo{}, ipcerr.Contract("invalid colour")
	}
	rec, err := s.Deps.Repos.CodeRepos.SetColor(args.ID, args.Color)
	if errors.Is(err, repos.ErrCodeRepoNotFound) {
		return model.CodeRepo{}, ipcerr.T(ipcerr.CodeNotFound, "backend.space.codeWorkspace.repoNotFound.body", nil)
	}
	if err == nil {
		s.reposChanged()
	}
	return ipcerr.InternalResult(rec, err)
}

// SetRepoHidden hides a repo from the Git panel list; the repo stays imported and usable.
func (s *CodeWorkspaceService) SetRepoHidden(args CodeWorkspaceSetHiddenArgs) (model.CodeRepo, error) {
	if args.ID == "" {
		return model.CodeRepo{}, ipcerr.Required("id")
	}
	rec, err := s.Deps.Repos.CodeRepos.SetHidden(args.ID, args.Hidden)
	if errors.Is(err, repos.ErrCodeRepoNotFound) {
		return model.CodeRepo{}, ipcerr.T(ipcerr.CodeNotFound, "backend.space.codeWorkspace.repoNotFound.body", nil)
	}
	if err == nil {
		s.reposChanged()
	}
	return ipcerr.InternalResult(rec, err)
}

// ReorderRepos persists a user's drag order, the list ListRepos and the Git panel read.
func (s *CodeWorkspaceService) ReorderRepos(args CodeWorkspaceReorderArgs) ([]model.CodeRepo, error) {
	if len(args.IDs) == 0 {
		return nil, ipcerr.Required("ids")
	}
	seen := make(map[string]bool, len(args.IDs))
	for _, id := range args.IDs {
		if seen[id] {
			return nil, ipcerr.Contract("ids must be unique")
		}
		seen[id] = true
	}
	list, err := s.Deps.Repos.CodeRepos.Reorder(args.IDs)
	if err == nil {
		s.reposChanged()
	}
	return ipcerr.InternalResult(list, err)
}

// RemoveRepo drops the row and its tab rows (one transaction) and stops any session; the renderer closes its own workspace entry and tabs.
func (s *CodeWorkspaceService) RemoveRepo(args CodeWorkspaceIDArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	if err := s.Deps.Repos.CodeRepos.Remove(args.ID); err != nil {
		return ipcerr.InternalErr(err)
	}
	s.Registry.Close(args.ID)
	s.reposChanged()
	return nil
}

// ReadFile validates args.Path against the session root before touching disk: ".." traversal and symlink escape
// (filepath.EvalSymlinks) are refused, since a repository can hold a symlink to anywhere.
func (s *CodeWorkspaceService) ReadFile(ctx context.Context, args CodeWorkspaceReadFileArgs) (codeworkspace.FileContent, error) {
	ctx = filesCtx(ctx)
	if args.ID == "" {
		return codeworkspace.FileContent{}, ipcerr.Required("id")
	}
	if args.Path == "" {
		return codeworkspace.FileContent{}, ipcerr.Required("path")
	}
	sess, _, err := s.session(ctx, args.ID)
	if err != nil {
		return codeworkspace.FileContent{}, err
	}
	files, err := sess.Files()
	if err != nil {
		return codeworkspace.FileContent{}, ipcerr.Internal(err.Error())
	}
	if _, err := files.Path(args.Path); err != nil {
		return codeworkspace.FileContent{}, ipcerr.Contract("%s", err.Error())
	}
	return ipcerr.InternalResult(codeworkspace.ReadFileIf(files, args.Path, args.IfStat))
}

// CodeWorkspaceWriteFileArgs saves Text over Path when the file's current hash equals BaseHash
// ("" expects the file absent).
type CodeWorkspaceWriteFileArgs struct {
	ID       string `json:"id"`
	Path     string `json:"path"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type CodeWorkspaceWriteResult struct {
	Hash string `json:"hash"`
}

// ReadFileForEdit is ReadFile plus the content hash a later WriteFile must present, and a
// `notUtf8` kind for text that cannot round-trip through JSON.
func (s *CodeWorkspaceService) ReadFileForEdit(ctx context.Context, args CodeWorkspaceReadFileArgs) (codeworkspace.EditContent, error) {
	ctx = filesCtx(ctx)
	if args.ID == "" {
		return codeworkspace.EditContent{}, ipcerr.Required("id")
	}
	if args.Path == "" {
		return codeworkspace.EditContent{}, ipcerr.Required("path")
	}
	sess, _, err := s.session(ctx, args.ID)
	if err != nil {
		return codeworkspace.EditContent{}, err
	}
	files, err := sess.Files()
	if err != nil {
		return codeworkspace.EditContent{}, ipcerr.Internal(err.Error())
	}
	if _, err := files.Path(args.Path); err != nil {
		return codeworkspace.EditContent{}, ipcerr.Contract("%s", err.Error())
	}
	return ipcerr.InternalResult(codeworkspace.ReadFileForEdit(files, args.Path))
}

// WriteFile saves an edited worktree file: same path check as ReadFile, then an atomic replace
// guarded by the base hash. A changed or deleted file answers E_CONFLICT and is left untouched.
func (s *CodeWorkspaceService) WriteFile(ctx context.Context, args CodeWorkspaceWriteFileArgs) (CodeWorkspaceWriteResult, error) {
	ctx = filesCtx(ctx)
	if args.ID == "" {
		return CodeWorkspaceWriteResult{}, ipcerr.Required("id")
	}
	if args.Path == "" {
		return CodeWorkspaceWriteResult{}, ipcerr.Required("path")
	}
	sess, _, err := s.session(ctx, args.ID)
	if err != nil {
		return CodeWorkspaceWriteResult{}, err
	}
	files, err := sess.Files()
	if err != nil {
		return CodeWorkspaceWriteResult{}, ipcerr.Internal(err.Error())
	}
	if _, err := files.Path(args.Path); err != nil {
		return CodeWorkspaceWriteResult{}, ipcerr.Contract("%s", err.Error())
	}
	s.writeMu.Lock()
	hash, err := codeworkspace.WriteFile(files, args.Path, args.Text, args.BaseHash)
	s.writeMu.Unlock()
	switch {
	case errors.Is(err, codeworkspace.ErrConflict):
		return CodeWorkspaceWriteResult{}, ipcerr.T(ipcerr.CodeConflict, "backend.space.codeWorkspace.fileChanged.body", nil)
	case errors.Is(err, codeworkspace.ErrTooLarge):
		return CodeWorkspaceWriteResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.saveTooLarge.body", nil)
	case errors.Is(err, codeworkspace.ErrNotRegular):
		return CodeWorkspaceWriteResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.space.codeWorkspace.notRegularFile.body", nil)
	case errors.Is(err, codeworkspace.ErrInvalidUTF8):
		return CodeWorkspaceWriteResult{}, ipcerr.Contract("text is not valid UTF-8")
	}
	if err != nil {
		return CodeWorkspaceWriteResult{}, ipcerr.Internal(err.Error())
	}
	return CodeWorkspaceWriteResult{Hash: hash}, nil
}

// OpenWorkspace opens args.ID's session, the registry entry CloseWorkspace pairs with.
func (s *CodeWorkspaceService) OpenWorkspace(ctx context.Context, args CodeWorkspaceIDArgs) error {
	ctx = filesCtx(ctx)
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	_, _, err := s.session(ctx, args.ID)
	return err
}

// CloseWorkspace stops args.ID's session (index, watcher, catfile) when the user leaves the workspace; RemoveRepo also drops the storage row.
func (s *CodeWorkspaceService) CloseWorkspace(args CodeWorkspaceIDArgs) error {
	if args.ID == "" {
		return ipcerr.Required("id")
	}
	s.Registry.Close(args.ID)
	return nil
}

// ReadDiff reads args.Path's HEAD-vs-worktree content, read-only: the HEAD side never touches the working tree,
// the worktree side uses ReadFile's classification.
func (s *CodeWorkspaceService) ReadDiff(ctx context.Context, args CodeWorkspaceReadFileArgs) (codeworkspace.DiffContent, error) {
	ctx = filesCtx(ctx)
	if args.ID == "" {
		return codeworkspace.DiffContent{}, ipcerr.Required("id")
	}
	if args.Path == "" {
		return codeworkspace.DiffContent{}, ipcerr.Required("path")
	}
	sess, _, err := s.session(ctx, args.ID)
	if err != nil {
		return codeworkspace.DiffContent{}, err
	}
	content, err := codeworkspace.ReadDiffGated(ctx, sess, args.Path, codeworkspace.DiffGate{WorktreeStat: args.IfStat, HeadOid: args.IfHeadOid})
	if err != nil {
		// The session s.session() resolved was closed (CloseWorkspace, RemoveRepo or a git.path edit) before
		// readHeadSide ran: a clean "reopen the workspace" outcome, not an internal failure.
		if errors.Is(err, codeworkspace.ErrSessionClosed) {
			return codeworkspace.DiffContent{}, ipcerr.T(ipcerr.CodeConflict, "backend.space.codeWorkspace.workspaceClosed.body", nil)
		}
		return codeworkspace.DiffContent{}, ipcerr.InternalErr(err)
	}
	return content, nil
}

// Shutdown stops every open session at process teardown. Not a bound method: main.go calls it directly.
func (s *CodeWorkspaceService) Shutdown() {
	s.Registry.CloseAll()
}

const (
	searchCoalesceInterval   = 60 * time.Millisecond
	searchCoalesceMaxMatches = 256
)

// CodeSearchEventErr is a structured code/message pair, like GrpcCallEventErr.
type CodeSearchEventErr struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

// CodeSearchEvent is ChannelCodeSearch's payload: one coalesced batch of file groups. seq is the first group's
// index (the renderer merges by path, seq detects gaps); stats and error are set only on the terminal event.
type CodeSearchEvent struct {
	SearchID string                      `json:"searchId"`
	Seq      int                         `json:"seq"`
	Files    []codeworkspace.FileMatches `json:"files"`
	Done     bool                        `json:"done"`
	Stats    *codeworkspace.SearchStats  `json:"stats,omitempty"`
	Error    *CodeSearchEventErr         `json:"error,omitempty"`
}

// searchCoalescerFinal is the extra payload only the terminal flush carries.
type searchCoalescerFinal struct {
	stats   *codeworkspace.SearchStats
	errInfo *CodeSearchEventErr
}

// searchCoalescer wraps appevent.Coalescer like grpcCoalescer, but flushes on accumulated match count (a
// file group holds up to MaxMatchesPerFile) and tracks nextSeq itself.
type searchCoalescer struct {
	emit      appcore.Emitter
	windowKey string
	searchID  string
	nextSeq   int
	gen       *appevent.Coalescer[codeworkspace.FileMatches, searchCoalescerFinal]
}

func newSearchCoalescer(emit appcore.Emitter, windowKey, searchID string) *searchCoalescer {
	c := &searchCoalescer{emit: emit, windowKey: windowKey, searchID: searchID}
	sizeOf := func(fm codeworkspace.FileMatches) int { return len(fm.Matches) }
	c.gen = appevent.NewCoalescer(searchCoalesceInterval, searchCoalesceMaxMatches, sizeOf, c.flush)
	return c
}

// push is codeworkspace.Search's onFile callback, which may run concurrently from worker goroutines; the generic Coalescer's mutex covers it.
func (c *searchCoalescer) push(fm codeworkspace.FileMatches) { c.gen.Push(fm) }

// finish is the terminal flush, sent even with nothing pending so the "Searching…" state never strands.
func (c *searchCoalescer) finish(stats *codeworkspace.SearchStats, errInfo *CodeSearchEventErr) {
	c.gen.Finish(searchCoalescerFinal{stats: stats, errInfo: errInfo})
}

// flush runs under the generic Coalescer's lock, the sole mutator of nextSeq, so nextSeq needs no lock.
func (c *searchCoalescer) flush(files []codeworkspace.FileMatches, done bool, final searchCoalescerFinal) {
	seq := c.nextSeq
	c.nextSeq += len(files)
	c.emit.EmitTo(c.windowKey, ChannelCodeSearch, CodeSearchEvent{
		SearchID: c.searchID, Seq: seq, Files: files, Done: done, Stats: final.stats, Error: final.errInfo,
	})
}

type CodeWorkspaceSearchHandle struct {
	SearchID string `json:"searchId"`
}

// runSearch mints a search id and starts a goroutine running codeworkspace.Search then the coalescer's terminal
// flush. The pattern is pre-validated: a bad regex is E_BAD_REQUEST on the start call, never a stream error.
func runSearch(emit appcore.Emitter, sess *codeworkspace.Session, windowKey string, req codeworkspace.SearchRequest) CodeWorkspaceSearchHandle {
	searchID := ids.NewID()
	coalescer := newSearchCoalescer(emit, windowKey, searchID)
	// sess.BeginSearch(), not the call's ctx: the search outlives the bound call; only CancelSearch and Session.Close end it.
	searchCtx := sess.BeginSearch()

	go func() {
		stats, err := codeworkspace.Search(searchCtx, sess, req, coalescer.push)
		// A cancel (Stop button or Session.Close) is context.Canceled: a requested stop, not a failure. Showing it as an error hid the partial-results summary.
		if err != nil && !errors.Is(err, context.Canceled) {
			coalescer.finish(&stats, &CodeSearchEventErr{Code: string(ipcerr.CodeInternal), Message: err.Error()})
			return
		}
		coalescer.finish(&stats, nil)
	}()
	return CodeWorkspaceSearchHandle{SearchID: searchID}
}
