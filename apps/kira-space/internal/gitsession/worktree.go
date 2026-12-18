package gitsession

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// WorktreeLockInfo and WorktreePrunableInfo mirror the wire: {reason: string} or null.
type WorktreeLockInfo struct {
	Reason string `json:"reason"`
}
type WorktreePrunableInfo struct {
	Reason string `json:"reason"`
}

// WorktreeEntry mirrors the wire shape; Head and Branch are nil, not "", for bare, orphan and
// detached.
type WorktreeEntry struct {
	Path          string                `json:"path"`
	Head          *string               `json:"head"`
	Branch        *string               `json:"branch"`
	IsBare        bool                  `json:"isBare"`
	IsDetached    bool                  `json:"isDetached"`
	IsMain        bool                  `json:"isMain"`
	IsCurrent     bool                  `json:"isCurrent"`
	Locked        *WorktreeLockInfo     `json:"locked"`
	Prunable      *WorktreePrunableInfo `json:"prunable"`
	OpenElsewhere bool                  `json:"openElsewhere"`
}

func nonEmpty(s string) *string {
	if s == "" {
		return nil
	}
	return &s
}

// rawWorktreeList spawns WorktreeListArgs and parses it: the one spawn shared by worktree.list,
// preflights and the remove re-check; never cached.
func (e *RepoEntry) rawWorktreeList(ctx context.Context) ([]porcelain.WorktreeRecord, error) {
	raw, err := e.runOne(ctx, porcelain.WorktreeListArgs())
	if err != nil {
		return nil, err
	}
	return porcelain.ParseWorktreeList(raw)
}

func findWorktree(records []porcelain.WorktreeRecord, path string) (porcelain.WorktreeRecord, bool) {
	target := filepath.Clean(path)
	for _, r := range records {
		if filepath.Clean(r.Path) == target {
			return r, true
		}
	}
	return porcelain.WorktreeRecord{}, false
}

// Worktrees: the first `worktree list` record is main, so IsMain is positional; OpenElsewhere comes
// from e.isOpen, never for IsCurrent.
func (e *RepoEntry) Worktrees(ctx context.Context) ([]WorktreeEntry, error) {
	records, err := e.rawWorktreeList(ctx)
	if err != nil {
		return nil, err
	}
	ownRoot := filepath.Clean(e.Summary.Root)

	out := make([]WorktreeEntry, 0, len(records))
	for i, r := range records {
		entry := WorktreeEntry{
			Path: r.Path, Head: nonEmpty(r.Head), Branch: nonEmpty(r.Branch),
			IsBare: r.Bare, IsDetached: r.Detached,
			IsMain:    i == 0,
			IsCurrent: filepath.Clean(r.Path) == ownRoot,
		}
		if r.Locked {
			entry.Locked = &WorktreeLockInfo{Reason: r.LockedReason}
		}
		if r.Prunable {
			entry.Prunable = &WorktreePrunableInfo{Reason: r.PrunableReason}
		}
		if e.isOpen != nil && !entry.IsCurrent {
			entry.OpenElsewhere = e.isOpen(r.Path)
		}
		out = append(out, entry)
	}
	return out, nil
}

type WorktreeAddParams struct {
	Path       string
	Mode       string // "existingBranch" | "newBranch" | "detach"
	Branch     string
	StartPoint string
}

// isPathInsideRepo: path (Abs, not symlink-resolved: a nesting question, not a security boundary)
// lies inside root's working tree.
func isPathInsideRepo(path, root string) bool {
	absPath, err1 := filepath.Abs(path)
	absRoot, err2 := filepath.Abs(root)
	if err1 != nil || err2 != nil {
		return false
	}
	rel, err := filepath.Rel(absRoot, absPath)
	if err != nil {
		return false
	}
	return rel == "." || (!strings.HasPrefix(rel, ".."+string(filepath.Separator)) && rel != "..")
}

// WorktreeAddPreflight is preflight.worktreeAdd: no spawn beyond the refs snapshot, plus one
// resolveCommit and two os.Stat calls.
func (e *RepoEntry) WorktreeAddPreflight(ctx context.Context, p WorktreeAddParams) (gitpreflight.WorktreeAddPreflight, error) {
	snapshot, err := e.refsSnapshot(ctx)
	if err != nil {
		return gitpreflight.WorktreeAddPreflight{}, err
	}

	pathExists := false
	if _, statErr := fileservice.Host().Stat(p.Path); statErr == nil {
		pathExists = true
	}
	parentDirMissing := false
	if !pathExists {
		if _, statErr := fileservice.Host().Stat(filepath.Dir(p.Path)); statErr != nil {
			parentDirMissing = true
		}
	}

	var branchCheckedOutElsewhere *string
	branchExists := false
	if p.Mode == "existingBranch" {
		for _, r := range snapshot.Branches {
			if r.ShortName == p.Branch {
				branchCheckedOutElsewhere = r.CheckedOutIn
				break
			}
		}
		if branchCheckedOutElsewhere == nil && snapshot.Head.Kind == "branch" && snapshot.Head.Name == p.Branch {
			root := e.Summary.Root
			branchCheckedOutElsewhere = &root
		}
	}
	if p.Mode == "newBranch" {
		for _, r := range snapshot.Branches {
			if r.ShortName == p.Branch {
				branchExists = true
				break
			}
		}
	}

	startPointRef := p.StartPoint
	if p.Mode == "existingBranch" {
		startPointRef = p.Branch
	}
	startPointResolves := false
	if startPointRef != "" {
		resolved, rerr := e.resolveCommit(ctx, startPointRef)
		if rerr != nil {
			return gitpreflight.WorktreeAddPreflight{}, rerr
		}
		startPointResolves = resolved != nil
	}

	return gitpreflight.ClassifyWorktreeAdd(gitpreflight.ClassifyWorktreeAddInput{
		Path: p.Path, Mode: p.Mode, Branch: p.Branch, StartPoint: p.StartPoint,
		PathExists: pathExists, PathInsideRepo: isPathInsideRepo(p.Path, e.Summary.Root), ParentDirMissing: parentDirMissing,
		PathInsideGitDir:          isPathInsideRepo(p.Path, filepath.Join(e.Summary.Root, ".git")) || (e.Summary.GitDir != "" && isPathInsideRepo(p.Path, e.Summary.GitDir)) || (e.Summary.CommonDir != "" && isPathInsideRepo(p.Path, e.Summary.CommonDir)),
		BranchCheckedOutElsewhere: branchCheckedOutElsewhere, BranchExists: branchExists,
		StartPointResolves: startPointResolves,
	}), nil
}

// runOneInDir runs a read-only spawn in another directory through this entry's read gate; worktrees
// under one `.git` share the object store.
func (e *RepoEntry) runOneInDir(ctx context.Context, dir string, args []string) ([]byte, error) {
	var out []byte
	err := e.Repo.Read(ctx, func(ctx context.Context) error {
		res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{
			Dir: dir, Args: args, ReadOnly: true,
		})
		if cerr := gitclient.Classify(ctx, args, res, rerr); cerr != nil {
			return cerr
		}
		out = res.Stdout
		return nil
	})
	return out, err
}

// DirtyToken fingerprints the uncommitted set the user saw (kind, status, path), "" when clean;
// contents omitted.
func DirtyToken(entries []porcelain.StatusEntry) string {
	lines := make([]string, 0, len(entries))
	for _, e := range entries {
		if e.Kind == "ignored" {
			continue
		}
		lines = append(lines, fmt.Sprintf("%s %c%c %s <- %s", e.Kind, e.Staged, e.Unstaged, e.Path, e.OriginalPath))
	}
	if len(lines) == 0 {
		return ""
	}
	slices.Sort(lines)
	sum := sha256.Sum256([]byte(strings.Join(lines, "\n")))
	return hex.EncodeToString(sum[:16])
}

func (e *RepoEntry) WorktreeRemovePreflight(ctx context.Context, path string) (gitpreflight.WorktreeRemovePreflight, error) {
	records, err := e.rawWorktreeList(ctx)
	if err != nil {
		return gitpreflight.WorktreeRemovePreflight{}, err
	}

	target, isWorktree := findWorktree(records, path)
	in := gitpreflight.ClassifyWorktreeRemoveInput{Path: path, IsWorktree: isWorktree}
	if !isWorktree {
		return gitpreflight.ClassifyWorktreeRemove(in), nil
	}

	if len(records) > 0 {
		in.IsMainWorktree = filepath.Clean(target.Path) == filepath.Clean(records[0].Path)
	}
	in.IsCurrentWorktree = filepath.Clean(target.Path) == filepath.Clean(e.Summary.Root)
	if e.isOpen != nil {
		in.OpenInAnotherWindow = e.isOpen(target.Path)
	}
	if target.Locked {
		reason := target.LockedReason
		in.LockedReason = &reason
	}

	if in.IsMainWorktree || in.IsCurrentWorktree || in.OpenInAnotherWindow || in.LockedReason != nil {
		return gitpreflight.ClassifyWorktreeRemove(in), nil
	}

	status, err := e.WorktreeStatus(ctx, target.Path)
	if err != nil {
		return gitpreflight.WorktreeRemovePreflight{}, err
	}
	in.DirtyToken = DirtyToken(status)
	return gitpreflight.ClassifyWorktreeRemove(in), nil
}

// worktreeAddBlockedError maps ClassifyWorktreeAdd's blockers onto OpErrorKind values; a defensive
// re-check, since the dialog disables Create from the same preflight.
func worktreeAddBlockedError(pf gitpreflight.WorktreeAddPreflight) *OpError {
	if len(pf.Blockers) == 0 {
		return &OpError{Kind: "Unknown", Message: "This worktree cannot be created."}
	}
	b := pf.Blockers[0]
	switch b.Kind {
	case "pathExists":
		return &OpError{Kind: "AlreadyExists", Message: fmt.Sprintf("%s already exists.", b.Path)}
	case "branchExists":
		return &OpError{Kind: "AlreadyExists", Message: fmt.Sprintf("A branch named %q already exists.", b.Branch)}
	case "branchCheckedOutElsewhere":
		return &OpError{Kind: "WorktreeConflict", Message: fmt.Sprintf("%q is already checked out at %s.", b.Branch, b.WorktreePath)}
	case "unknownStartPoint":
		return &OpError{Kind: "NotFound", Message: fmt.Sprintf("%s does not resolve to a commit.", b.StartPoint)}
	default: // invalidPath
		return &OpError{Kind: "Unknown", Message: "The worktree path is invalid."}
	}
}

// prepareWorktreeAdd re-runs the preflight host-side right before the write (a client preflight may
// be stale); bare DWIM is unreachable.
func prepareWorktreeAdd(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	pf, err := e.WorktreeAddPreflight(ctx, WorktreeAddParams{
		Path: op.Path, Mode: op.Mode, Branch: op.Branch, StartPoint: op.StartPoint,
	})
	if err != nil {
		return prepared{}, err
	}
	if pf.Verdict == "blocked" {
		return prepared{earlyError: worktreeAddBlockedError(pf)}, nil
	}

	var argv []string
	switch op.Mode {
	case "existingBranch":
		argv = gitops.WorktreeAddExistingBranchArgs(op.Path, op.Branch)
	case "newBranch":
		argv = gitops.WorktreeAddNewBranchArgs(op.Path, op.Branch, op.StartPoint)
	case "detach":
		argv = gitops.WorktreeAddDetachArgs(op.Path, op.StartPoint)
	default:
		return prepared{earlyError: &OpError{Kind: "Unknown", Message: "unrecognised worktree creation mode: " + op.Mode}}, nil
	}
	return prepared{argvList: [][]string{argv}}, nil
}

// worktreeRemoveBlockedError maps ClassifyWorktreeRemove's blockers: "locked" reuses
// WorktreeLocked, the other four are structural refusals.
func worktreeRemoveBlockedError(pf gitpreflight.WorktreeRemovePreflight) *OpError {
	if len(pf.Blockers) == 0 {
		return &OpError{Kind: "Unknown", Message: "This worktree cannot be removed."}
	}
	b := pf.Blockers[0]
	switch b.Kind {
	case "locked":
		return &OpError{Kind: "WorktreeLocked", Message: fmt.Sprintf("This worktree is locked (%s) — unlock it first.", b.Reason)}
	case "mainWorktree":
		return &OpError{Kind: "Unknown", Message: "The main worktree cannot be removed."}
	case "currentWorktree":
		return &OpError{Kind: "Unknown", Message: "This worktree is open in this window and cannot remove itself."}
	case "openInAnotherWindow":
		return &OpError{Kind: "Unknown", Message: "This worktree is open in another window — close it there first."}
	default: // notAWorktree
		return &OpError{Kind: "Unknown", Message: "This path is not one of this repository's worktrees."}
	}
}

// WorktreeRemoveBlockedMessage is the plain-English reason the preflight blocks a removal.
func WorktreeRemoveBlockedMessage(pf gitpreflight.WorktreeRemovePreflight) string {
	return worktreeRemoveBlockedError(pf).Message
}

// prepareWorktreeRemove re-runs the full preflight right before the write; the dirty route
// re-derives the token and compares, and force is decided server-side.
func prepareWorktreeRemove(ctx context.Context, e *RepoEntry, op OpRequest) (prepared, error) {
	pf, err := e.WorktreeRemovePreflight(ctx, op.Path)
	if err != nil {
		return prepared{}, err
	}
	if pf.Verdict == "blocked" {
		return prepared{earlyError: worktreeRemoveBlockedError(pf)}, nil
	}

	force := false
	if pf.Verdict == "dirty" {
		if op.ConfirmToken == nil {
			return prepared{earlyError: &OpError{
				Kind:    "ConfirmationRequired",
				Message: "This worktree has uncommitted changes. Discard them to remove it.",
			}}, nil
		}
		if *op.ConfirmToken != pf.ConfirmToken {
			return prepared{earlyError: &OpError{
				Kind:    "ConfirmationRequired",
				Message: "The uncommitted changes in this worktree changed since you reviewed them. Review them again before discarding.",
			}}, nil
		}
		force = true
	}
	prep := prepared{argvList: [][]string{gitops.WorktreeRemoveArgs(op.Path, force)}}
	if op.MoveAsideTo != "" {
		prep.beforeWrite = func(ctx context.Context) (func(), *OpError) {
			refuse, ok := e.recheckWorktreeRemove(ctx, op, force)
			if refuse != nil || !ok {
				return nil, refuse
			}
			return moveAside(op.Path, op.MoveAsideTo), nil
		}
	}
	return prep, nil
}

// gateGit runs one read-only spawn in dir from inside the write gate.
func (e *RepoEntry) gateGit(ctx context.Context, dir string, args []string) ([]byte, error) {
	res, rerr := gitclient.Run(ctx, e.Repo.Runner(), e.Repo.GitPath(), gitclient.Spec{Dir: dir, Args: args, ReadOnly: true})
	if cerr := gitclient.Classify(ctx, args, res, rerr); cerr != nil {
		return nil, cerr
	}
	return res.Stdout, nil
}

// recheckWorktreeRemove repeats, inside the write gate, the checks `git worktree remove` makes
// itself, because a moved-aside folder is never checked by git: lock, uncommitted changes and
// populated submodules. A change after the preflight refuses a discard; for a plain remove, or a
// check that cannot run, ok is false and git removes the folder in place, where its own checks
// decide.
func (e *RepoEntry) recheckWorktreeRemove(ctx context.Context, op OpRequest, force bool) (refuse *OpError, ok bool) {
	raw, err := e.gateGit(ctx, repoWorkingDir(e.Summary), porcelain.WorktreeListArgs())
	if err != nil {
		return nil, false
	}
	records, err := porcelain.ParseWorktreeList(raw)
	if err != nil {
		return nil, false
	}
	if target, found := findWorktree(records, op.Path); !found || target.Locked {
		return nil, false
	}
	raw, err = e.gateGit(ctx, op.Path, porcelain.StatusArgs())
	if err != nil {
		return nil, false
	}
	recs, err := allRecords(raw)
	if err != nil {
		return nil, false
	}
	status, err := porcelain.ParseStatus(recs)
	if err != nil {
		return nil, false
	}
	token := DirtyToken(status.Entries)
	if force {
		if op.ConfirmToken == nil || token != *op.ConfirmToken {
			return &OpError{
				Kind:    "ConfirmationRequired",
				Message: "The uncommitted changes in this worktree changed since you reviewed them. Review them again before discarding.",
			}, false
		}
		return nil, true
	}
	if token != "" {
		return nil, false
	}
	raw, err = e.gateGit(ctx, op.Path, []string{"ls-files", "--stage"})
	if err != nil {
		return nil, false
	}
	for _, line := range strings.Split(string(raw), "\n") {
		if strings.HasPrefix(line, "160000 ") {
			return nil, false
		}
	}
	return nil, true
}

// moveAside renames the worktree folder to dest; the returned undo renames it back. A failed
// rename (another filesystem) returns nil: git removes the folder in place.
func moveAside(path, dest string) func() {
	if err := fileservice.Host().Rename(path, dest, fileservice.RenameOptions{NoReplace: true}); err != nil {
		slog.Debug("worktree remove: move aside failed, removing in place", "scope", "git", "path", path, "err", err)
		return nil
	}
	return func() {
		if err := fileservice.Host().Rename(dest, path, fileservice.RenameOptions{NoReplace: true}); err != nil {
			slog.Error("worktree remove failed and the folder could not move back; it stays in the trash folder", "scope", "git", "path", path, "trash", dest, "err", err)
			if werr := fileservice.Host().WriteFile(filepath.Join(dest, TrashKeepMarker), nil, 0o600); werr != nil {
				slog.Error("worktree remove: mark the kept folder", "scope", "git", "trash", dest, "err", werr)
			}
		}
	}
}

// TrashKeepMarker is the file moveAside leaves in a folder it could not restore; the trash sweep
// skips a folder holding it.
const TrashKeepMarker = ".kira-keep"

// ParsePrepareTimeout parses the per-repo worktreePrepareTimeout; an invalid stored value falls
// back to the default and is logged.
func ParsePrepareTimeout(stored string) (time.Duration, string) {
	d, err := model.ParsePrepareTimeout(stored)
	if err == nil {
		return d, stored
	}
	slog.Warn("worktree prepare: invalid timeout, using default", "scope", "git", "value", stored, "err", err)
	return gitprepare.DefaultPrepareTimeout, model.DefaultPrepareTimeout
}
