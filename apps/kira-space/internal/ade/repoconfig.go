package ade

import (
	"context"
	"errors"
	"log/slog"
	"path/filepath"
	"slices"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// repoConfigCache holds RepoConfig.List between writes; gen discards a read a drop overtook.
type repoConfigCache struct {
	mu   sync.Mutex
	gen  uint64
	list []model.AdeRepoConfig
	ok   bool
}

// repoConfigs is RepoConfig.List until dropRepoConfigs; the shared result is never mutated.
func (b *TaskBoard) repoConfigs() ([]model.AdeRepoConfig, error) {
	c := &b.repoCfg
	c.mu.Lock()
	if c.ok {
		list := c.list
		c.mu.Unlock()
		return list, nil
	}
	gen := c.gen
	c.mu.Unlock()
	list, err := b.deps.RepoConfig.List()
	if err != nil {
		return nil, err
	}
	c.mu.Lock()
	if c.gen == gen {
		c.list, c.ok = list, true
	}
	c.mu.Unlock()
	return list, nil
}

// dropRepoConfigs forgets the kept list on a repo file, row or import source change.
func (b *TaskBoard) dropRepoConfigs() {
	c := &b.repoCfg
	c.mu.Lock()
	c.gen++
	c.list, c.ok = nil, false
	c.mu.Unlock()
	b.allReposMoved()
}

// ReposChanged tells the board a code repo changed outside the engine.
func (b *TaskBoard) ReposChanged() {
	b.dropRepoConfigs()
	b.invalidateBoard()
}

// ScriptRunsChanged rewrites the live state files: they show each required service's state.
func (b *TaskBoard) ScriptRunsChanged() { b.markAllStateDirty() }

func (b *TaskBoard) notifyRepos() {
	b.dropRepoConfigs()
	if b.deps.OnRepos != nil {
		b.deps.OnRepos()
	}
}

func (b *TaskBoard) repoConfig(codeRepoID string) (model.AdeRepoConfig, error) {
	configs, err := b.repoConfigs()
	if err != nil {
		return model.AdeRepoConfig{}, err
	}
	for _, c := range configs {
		if c.CodeRepoID == codeRepoID {
			return c, nil
		}
	}
	return model.AdeRepoConfig{}, invalid("code repo %s not found", codeRepoID)
}

// RepoConfigChanged drops removed targets' marks and env state, reruns changed environments'
// scripts, refreshes once.
func (b *TaskBoard) RepoConfigChanged(changes []repocfg.Change) {
	b.dropRepoConfigs()
	if b.deps.CodeRepos == nil {
		return
	}
	recs, err := b.deps.CodeRepos.List()
	if err != nil {
		slog.Warn("ade: list code repos", "scope", "ade", "err", err)
		return
	}
	codeRepoOf := make(map[string]string, len(recs))
	for _, r := range recs {
		codeRepoOf[r.RepoID] = r.ID
	}
	touched := false
	for _, ch := range changes {
		id, ok := codeRepoOf[ch.Path]
		if !ok {
			continue
		}
		touched = true
		if err := b.pruneRemoved(id, ch); err != nil {
			slog.Warn("ade: prune removed targets", "scope", "ade", "repo", id, "err", err)
		}
		if !slices.EqualFunc(ch.Old.Environments, ch.New.Environments, model.AdeRepoEnv.Equal) {
			b.goTracked(func() { b.refreshEnvScripts(id) })
		}
	}
	if touched {
		b.notifyRepos()
		b.notifyBoard()
	}
}

// pruneRemoved drops marks and env state of removed targets and environments.
func (b *TaskBoard) pruneRemoved(id string, ch repocfg.Change) error {
	if b.deps.Facts == nil {
		return nil
	}
	if !slices.Equal(ch.Old.IntegrationBranches, ch.New.IntegrationBranches) {
		if err := b.deps.Facts.DeleteMarksNotIn("target", id, ch.New.IntegrationBranches); err != nil {
			return err
		}
	}
	if !slices.EqualFunc(ch.Old.Environments, ch.New.Environments, model.AdeRepoEnv.Equal) {
		names := make([]string, len(ch.New.Environments))
		for i, e := range ch.New.Environments {
			names[i] = e.Name
		}
		if err := b.deps.Facts.DeleteMarksNotIn("env", id, names); err != nil {
			return err
		}
		return b.deps.Facts.DeleteEnvStateNotIn(id, names)
	}
	return nil
}

// withoutMain drops main from a target list: it is never an integration target, though a file may
// list it.
func withoutMain(targets []string, main string) []string {
	if main == "" || !slices.Contains(targets, main) {
		return targets
	}
	return slices.DeleteFunc(slices.Clone(targets), func(t string) bool { return t == main })
}

func wireFolder(f model.AdeFolder) adewire.Folder {
	return adewire.Folder{Path: f.Path, Watch: f.Watch, Hidden: f.Hidden, RepoCount: f.RepoCount, HiddenCount: f.HiddenCount}
}

func (b *TaskBoard) folderByPath(path string) (adewire.Folder, bool, error) {
	folders, err := b.deps.RepoConfig.Folders()
	if err != nil {
		return adewire.Folder{}, false, err
	}
	for _, f := range folders {
		if f.Path == path {
			return wireFolder(f), true, nil
		}
	}
	return adewire.Folder{}, false, nil
}

// AddFolder records path and imports every repo under it; with watch set, keeps looking for new
// ones.
func (b *TaskBoard) AddFolder(ctx context.Context, path string, watch bool) (adewire.FolderImportResult, error) {
	if !filepath.IsAbs(path) {
		return adewire.FolderImportResult{}, invalid("path must be absolute")
	}
	path = filepath.Clean(path)
	if info, err := fileservice.Host().Stat(path); err != nil || !info.Dir {
		return adewire.FolderImportResult{}, invalid("%s is not a folder", path)
	}
	if err := b.deps.RepoConfig.AddFolder(path, watch); err != nil {
		return adewire.FolderImportResult{}, err
	}
	// The folder row is stored, so a failed import still starts the watch (its scan imports later)
	// and tells windows about repos a partial import added.
	imported, importErr := b.importFolder(ctx, path)
	if watch {
		b.startFolderWatch(path)
	} else {
		b.stopFolderWatch(path)
	}
	if importErr != nil {
		b.notifyRepos()
		return adewire.FolderImportResult{}, importErr
	}
	folder, _, err := b.folderByPath(path)
	if err != nil {
		return adewire.FolderImportResult{}, err
	}
	b.notifyRepos()
	return adewire.FolderImportResult{Folder: folder, Imported: imported}, nil
}

// SetFolderWatch toggles the background look for new repos.
func (b *TaskBoard) SetFolderWatch(_ context.Context, path string, watch bool) (adewire.Folder, error) {
	path = filepath.Clean(path)
	ok, err := b.deps.RepoConfig.SetFolderWatch(path, watch)
	if err != nil {
		return adewire.Folder{}, err
	}
	if !ok {
		return adewire.Folder{}, invalid("folder %s is not in the list", path)
	}
	if watch {
		b.startFolderWatch(path)
	} else {
		b.stopFolderWatch(path)
	}
	folder, _, err := b.folderByPath(path)
	if err != nil {
		return adewire.Folder{}, err
	}
	b.notifyRepos()
	return folder, nil
}

// SetFolderHidden hides or shows every repo imported from path; later discoveries import hidden
// while set.
func (b *TaskBoard) SetFolderHidden(_ context.Context, path string, hidden bool) (adewire.Folder, error) {
	path = filepath.Clean(path)
	ok, err := b.deps.RepoConfig.SetFolderHidden(path, hidden)
	if err != nil {
		return adewire.Folder{}, err
	}
	if !ok {
		return adewire.Folder{}, invalid("folder %s is not in the list", path)
	}
	folder, _, err := b.folderByPath(path)
	if err != nil {
		return adewire.Folder{}, err
	}
	b.notifyRepos()
	return folder, nil
}

// RemoveFolder forgets path; its repos become plain added repos so Git-module tabs stay open.
func (b *TaskBoard) RemoveFolder(_ context.Context, path string) error {
	path = filepath.Clean(path)
	b.stopFolderWatch(path)
	ok, err := b.deps.RepoConfig.RemoveFolder(path)
	if err != nil {
		return err
	}
	if !ok {
		return invalid("folder %s is not in the list", path)
	}
	b.notifyRepos()
	return nil
}

// importFolder imports every repo under path not yet known and returns the new ids.
func (b *TaskBoard) importFolder(ctx context.Context, path string) ([]string, error) {
	b.importMu.Lock()
	defer b.importMu.Unlock()
	scan := scanFolder(path)
	imported := make([]string, 0, len(scan.repos))
	revs := make([]repos.ImportedRepo, 0, len(scan.repos))
	if len(scan.repos) == 0 {
		return imported, nil
	}
	status := b.deps.GitStatus(ctx)
	if status.Kind != "ok" {
		return nil, errors.New("ade: git is unavailable: " + status.Kind)
	}
	folderHidden, err := b.deps.RepoConfig.FolderHidden(path)
	if err != nil {
		return nil, err
	}
	for _, root := range scan.repos {
		rec, err := codeworkspace.Import(ctx, b.deps.CodeRepos, b.deps.Runner, status.Path, root,
			codeworkspace.ImportOptions{RejectLinkedWorktree: true, Hidden: folderHidden})
		switch {
		case err == nil:
		case errors.Is(err, codeworkspace.ErrAlreadyImported), errors.Is(err, codeworkspace.ErrLinkedWorktree),
			errors.Is(err, codeworkspace.ErrBare), errors.Is(err, codeworkspace.ErrNotRepo):
			continue
		default:
			slog.Warn("ade folder import", "scope", "ade", "path", root, "err", err)
			continue
		}
		if err := b.deps.RepoConfig.SetSource(rec.ID, path); err != nil {
			return nil, err
		}
		imported = append(imported, rec.ID)
		revs = append(revs, repos.ImportedRepo{ID: rec.ID, Rev: rec.HiddenRev})
		if b.afterImport != nil {
			b.afterImport(rec.ID)
		}
	}
	// Flag flipped mid-scan: SetFolderHidden misses these repos, so re-apply it to those with
	// unchanged hidden_rev, read inside the UPDATE.
	if now, err := b.deps.RepoConfig.FolderHidden(path); err == nil && now != folderHidden {
		if err := b.deps.RepoConfig.ApplyFolderHidden(path, revs); err != nil {
			return nil, err
		}
	}
	return imported, nil
}
