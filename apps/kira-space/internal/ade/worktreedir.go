package ade

import (
	"context"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
)

const maxWorktreeDirTry = 5

const WorktreesDir = "kira-space-wts"

func WorktreesBase(home string) string { return filepath.Join(home, WorktreesDir) }

// TaskWorktreeRoot is the folder Kira offers for the worktrees of one task: <wt root>/<task id>.
func TaskWorktreeRoot(home, taskID string) string {
	return filepath.Join(WorktreesBase(home), pathSegment(taskID))
}

// TrashDir holds worktree folders moved aside by a removal until the background delete ends.
func TrashDir(home string) string { return filepath.Join(WorktreesBase(home), ".trash") }

// trashPath is a fresh folder name under TrashDir; the dir is created.
func (b *TaskBoard) trashPath() (string, error) {
	dir := TrashDir(b.deps.HomeDir)
	if err := fileservice.HostPrivate().MkdirAll(dir); err != nil {
		return "", err
	}
	path := filepath.Join(dir, ids.New(ids.Worktree))
	b.trashLive.Store(path, true)
	return path, nil
}

// dropTrash deletes a moved-aside folder; it runs off every lock.
func (b *TaskBoard) dropTrash(path string) {
	defer b.trashLive.Delete(path)
	if err := fileservice.Host().RemoveAll(path); err != nil {
		slog.Warn("ade: delete removed worktree", "scope", "ade", "path", path, "err", err)
	}
}

// sweepTrash deletes what a quit left in TrashDir mid-delete. A folder a removal in this run holds,
// or one a failed restore marked, stays.
func (b *TaskBoard) sweepTrash() {
	dir := TrashDir(b.deps.HomeDir)
	ents, err := fileservice.Host().ReadDir(dir)
	if err != nil {
		return
	}
	for _, e := range ents {
		path := filepath.Join(dir, e.Name)
		if _, live := b.trashLive.Load(path); live {
			continue
		}
		if _, err := fileservice.Host().Stat(filepath.Join(path, gitsession.TrashKeepMarker)); err == nil {
			continue
		}
		b.dropTrash(path)
	}
}

// ensureTaskWorktreeRoot creates the task's worktree folder.
func (b *TaskBoard) ensureTaskWorktreeRoot(taskID string) (string, error) {
	root := TaskWorktreeRoot(b.deps.HomeDir, taskID)
	return root, fileservice.HostPrivate().MkdirAll(root)
}

// ensureTaskWorktreeRootLogged is the create-time form: a missing folder is made again on the first
// worktree, so a failure only logs.
func (b *TaskBoard) ensureTaskWorktreeRootLogged(taskID string) {
	if _, err := b.ensureTaskWorktreeRoot(taskID); err != nil {
		slog.Warn("ade: create task worktree folder", "scope", "ade", "task", taskID, "err", err)
	}
}

// removeTaskWorktreeRoot drops the task's worktree folder and its repo folders while empty;
// worktrees left in it are the user's.
func (b *TaskBoard) removeTaskWorktreeRoot(taskID string) {
	root := TaskWorktreeRoot(b.deps.HomeDir, taskID)
	ents, err := fileservice.Host().ReadDir(root)
	if err != nil {
		return
	}
	for _, e := range ents {
		_ = fileservice.Host().Remove(filepath.Join(root, e.Name))
	}
	_ = fileservice.Host().Remove(root)
}

// ownsFolder reports a row whose WorktreeDir names the folder Kira tracks: a wt_ id under the
// legacy layout, or an absolute path anywhere.
func ownsFolder(sb model.AdeTaskBranch) bool {
	return filepath.IsAbs(sb.WorktreeDir) || ids.Is(ids.Worktree, sb.WorktreeDir)
}

// worktreeDirOf is what a row stores for a worktree at path: the wt_ id under the legacy layout,
// else the absolute path.
func (b *TaskBoard) worktreeDirOf(repoName, path string) string {
	path = filepath.Clean(path)
	if filepath.Dir(path) == filepath.Join(WorktreesBase(b.deps.HomeDir), pathSegment(repoName)) && ids.Is(ids.Worktree, filepath.Base(path)) {
		return filepath.Base(path)
	}
	return path
}

// worktreeDirFor returns the row's worktree folder, reserving a fresh one in the task's worktree
// folder on first use (the sandbox allows that whole folder). A legacy row keeps its
// <home>/kira-space-wts/<repo>/<wt_id> folder; a path owned elsewhere is taken.
func (b *TaskBoard) worktreeDirFor(sb model.AdeTaskBranch, repoName, owned string) (string, error) {
	if filepath.IsAbs(sb.WorktreeDir) {
		return sb.WorktreeDir, nil
	}
	if sb.WorktreeDir == "" && sb.TaskID != "" {
		root, err := b.ensureTaskWorktreeRoot(sb.TaskID)
		if err != nil {
			return "", err
		}
		stored, err := b.deps.Tasks.ReserveWorktreeDir(sb.ID, b.freshWorktreePath(filepath.Join(root, pathSegment(repoName))))
		if err != nil {
			return "", err
		}
		if filepath.IsAbs(stored) {
			return stored, nil
		}
		sb.WorktreeDir = stored
	}
	parent := filepath.Join(WorktreesBase(b.deps.HomeDir), pathSegment(repoName))
	dir := sb.WorktreeDir
	for range maxWorktreeDirTry {
		if !ids.Is(ids.Worktree, dir) {
			name := ids.New(ids.Worktree)
			var err error
			if dir == "" {
				if dir, err = b.deps.Tasks.ReserveWorktreeDir(sb.ID, name); err != nil {
					return "", err
				}
			} else {
				if err := b.deps.Tasks.ReplaceWorktreeDir(sb.ID, dir, name); err != nil {
					return "", err
				}
				dir = name
			}
			continue
		}
		path := filepath.Join(parent, dir)
		if _, err := fileservice.Host().Lstat(path); os.IsNotExist(err) || path == owned {
			return path, nil
		}
		name := ids.New(ids.Worktree)
		if err := b.deps.Tasks.ReplaceWorktreeDir(sb.ID, dir, name); err != nil {
			return "", err
		}
		dir = name
	}
	return "", fmt.Errorf("ade: no free worktree folder after %d tries", maxWorktreeDirTry)
}

// predictedWorktree is the path the dialogs print for a branch with no worktree yet (compose.ts
// wtOf): `<base>/<repo>/<last name segment>`. The server never creates it, see fixPredicted.
func (b *TaskBoard) predictedWorktree(repoName, branch string) string {
	last := branch
	if i := strings.LastIndex(branch, "/"); i >= 0 && i < len(branch)-1 {
		last = branch[i+1:]
	}
	return strings.TrimRight(WorktreesBase(b.deps.HomeDir), "/") + "/" + strings.ReplaceAll(repoName, "/", "-") + "/" + last
}

// fixPredicted swaps each predicted worktree path in an edited dialog message for the folder the
// branch got, as Rebase does for its own prediction.
func (b *TaskBoard) fixPredicted(message string, branches []model.AdeTaskBranch, actual map[string]string) string {
	if message == "" {
		return message
	}
	for _, sb := range branches {
		path := actual[sb.ID]
		if path == "" || sb.Name == "" {
			continue
		}
		rec, err := b.deps.CodeRepos.Get(sb.CodeRepoID)
		if err != nil || rec == nil {
			continue
		}
		if pred := b.predictedWorktree(rec.Name, sb.Name); pred != path {
			message = strings.ReplaceAll(message, pred, path)
		}
	}
	return message
}

func (b *TaskBoard) ownWorktreePath(repoName string, sb model.AdeTaskBranch) string {
	if filepath.IsAbs(sb.WorktreeDir) {
		return filepath.Clean(sb.WorktreeDir)
	}
	if !ids.Is(ids.Worktree, sb.WorktreeDir) {
		return ""
	}
	return filepath.Join(WorktreesBase(b.deps.HomeDir), pathSegment(repoName), sb.WorktreeDir)
}

func (b *TaskBoard) worktreeOwners(repoName string, live []model.AdeTaskBranch, codeRepoID string) map[string]model.AdeTaskBranch {
	out := map[string]model.AdeTaskBranch{}
	for _, row := range live {
		if row.CodeRepoID != codeRepoID {
			continue
		}
		if p := b.ownWorktreePath(repoName, row); p != "" {
			out[filepath.Clean(p)] = row
		}
	}
	return out
}

type attachment struct {
	// attached is the path the row works in now: its branch is checked out there and no other live
	// row owns the folder.
	attached string
	own      string
	holder   string
	detached bool
	owner    *model.AdeTaskBranch
	head     string
}

func headIn(inv []porcelain.InventoryRef, own string) string {
	if own == "" {
		return ""
	}
	own = filepath.Clean(own)
	for _, r := range inv {
		if r.Remote == "" && r.WorktreePath != "" && filepath.Clean(r.WorktreePath) == own {
			return r.Short
		}
	}
	return ""
}

// resolveAttachment derives sb's attach state from git's holder, the rows' folders and disk;
// identity is the folder, never the branch name.
func resolveAttachment(sb model.AdeTaskBranch, own, holder string, owners map[string]model.AdeTaskBranch, ownExists bool) attachment {
	a := attachment{own: own, holder: holder}
	cleanHolder := ""
	if holder != "" {
		cleanHolder = filepath.Clean(holder)
		if row, ok := owners[cleanHolder]; ok && row.ID != sb.ID {
			r := row
			a.owner = &r
		}
	}
	switch {
	case holder == "":
	case own != "" && cleanHolder == filepath.Clean(own):
		a.attached = holder
	case a.owner == nil:
		a.attached = holder
	}
	if sb.Kind == model.AdeBranchKindReview && own != "" && ownExists {
		// A review row's folder is detached on purpose: it works there whatever holds the branch.
		a.attached = own
	}
	a.detached = a.attached == "" && own != "" && ownExists
	return a
}

// attachFacts is what one repo contributes to every row's attach state; loaded once per repo per
// call.
type attachFacts struct {
	inv    []porcelain.InventoryRef
	rec    *model.CodeRepo
	owners map[string]model.AdeTaskBranch
}

// attachCache loads attachFacts once per repo; it is a snapshot, so build a new one after anything
// can move a worktree.
type attachCache struct {
	mu     sync.Mutex // load only: a cache the state writers share is read concurrently
	b      *TaskBoard
	facts  map[string]*attachFacts
	seeded map[string][]porcelain.InventoryRef // inventories the caller already loaded
}

func (b *TaskBoard) newAttachCache() *attachCache {
	return &attachCache{b: b, facts: map[string]*attachFacts{}, seeded: map[string][]porcelain.InventoryRef{}}
}

func (c *attachCache) seed(codeRepoID string, inv []porcelain.InventoryRef) {
	c.seeded[codeRepoID] = inv
}

func (c *attachCache) load(ctx context.Context, codeRepoID string) (*attachFacts, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if f, ok := c.facts[codeRepoID]; ok {
		return f, nil
	}
	entry, err := c.b.openRepo(ctx, codeRepoID)
	if err != nil {
		return nil, err
	}
	inv, seeded := c.seeded[codeRepoID]
	if !seeded {
		if inv, err = entry.BranchInventory(ctx); err != nil {
			return nil, err
		}
	}
	rec, err := c.b.deps.CodeRepos.Get(codeRepoID)
	if err != nil {
		return nil, err
	}
	f := &attachFacts{inv: inv, rec: rec}
	if rec != nil {
		live, err := c.b.deps.Tasks.BranchesLive()
		if err != nil {
			return nil, err
		}
		f.owners = c.b.worktreeOwners(rec.Name, live, codeRepoID)
	}
	c.facts[codeRepoID] = f
	return f, nil
}

func (c *attachCache) worktree(ctx context.Context, sb model.AdeTaskBranch) (attachment, error) {
	if sb.Name == "" {
		return attachment{}, nil
	}
	f, err := c.load(ctx, sb.CodeRepoID)
	if err != nil {
		return attachment{}, err
	}
	holder := ""
	if row, ok := localBranch(f.inv, sb.Name); ok {
		holder = row.WorktreePath
	}
	if f.rec == nil {
		return resolveAttachment(sb, "", holder, nil, false), nil
	}
	own := c.b.ownWorktreePath(f.rec.Name, sb)
	ownExists := false
	if own != "" {
		_, statErr := fileservice.Host().Lstat(own)
		ownExists = statErr == nil
	}
	at := resolveAttachment(sb, own, holder, f.owners, ownExists)
	at.head = headIn(f.inv, own)
	return at, nil
}

func (b *TaskBoard) rowWorktree(ctx context.Context, sb model.AdeTaskBranch) (attachment, error) {
	return b.newAttachCache().worktree(ctx, sb)
}

// freshWorktreePath is an unused wt_ folder under parent.
func (b *TaskBoard) freshWorktreePath(parent string) string {
	for range maxWorktreeDirTry {
		path := filepath.Join(parent, ids.New(ids.Worktree))
		if ok, err := fileservice.Host().Exists(path); err == nil && !ok {
			return path
		}
	}
	return filepath.Join(parent, ids.New(ids.Worktree))
}
