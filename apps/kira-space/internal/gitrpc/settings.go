package gitrpc

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// repoSettingsSnapshotFrom projects GitRepoSettings onto the wire shape; ReviewBaseCandidates is
// never nil.
func repoSettingsSnapshotFrom(s model.GitRepoSettings) RepoSettingsSnapshot {
	candidates := s.ReviewBaseCandidates
	if candidates == nil {
		candidates = []string{}
	}
	return RepoSettingsSnapshot{
		GraphPageSize:         s.GraphPageSize,
		GraphScope:            s.GraphScope,
		StashShowInGraph:      s.StashShowInGraph,
		StashIncludeUntracked: s.StashIncludeUntracked,
		ReviewBaseCandidates:  candidates,
		PullStrategy:          s.PullStrategy,
		GitHostProvider:       s.GitHostProvider,
		WorktreePrepareScript: s.WorktreePrepareScript,
		WorktreeBasePath:      s.WorktreeBasePath,
		CheckoutAutoStash:     s.CheckoutAutoStash,
	}
}

// toModel renames the wire's dotted-key patch; WorktreeBasePath gets NFC only when non-empty, as
// CleanNFC("") is ".".
func (p RepoSettingsPatchWire) toModel() model.GitRepoSettingsPatch {
	worktreeBasePath := p.WorktreeBasePath
	if worktreeBasePath != nil && *worktreeBasePath != "" {
		v := gitpath.CleanNFC(*worktreeBasePath)
		worktreeBasePath = &v
	}
	return model.GitRepoSettingsPatch{
		GraphPageSize:         p.GraphPageSize,
		GraphScope:            p.GraphScope,
		StashShowInGraph:      p.StashShowInGraph,
		StashIncludeUntracked: p.StashIncludeUntracked,
		ReviewBaseCandidates:  p.ReviewBaseCandidates,
		PullStrategy:          p.PullStrategy,
		GitHostProvider:       p.GitHostProvider,
		WorktreeBasePath:      worktreeBasePath,
		CheckoutAutoStash:     p.CheckoutAutoStash,
	}
}

func (r *Router) handleRepoSettingsGet(_ context.Context, _ *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleCall("repoSettings.get", params,
		func(p RepoSettingsGetParams) error {
			return requireNonEmpty("repoSettings.get", "repoId", p.RepoID)
		},
		func(p RepoSettingsGetParams) (RepoSettingsSnapshot, error) {
			// NFC: a decomposed repoId would never match RepoEntry.RepoSettings' lookup.
			p.RepoID = gitpath.CleanNFC(p.RepoID)
			s, err := r.deps.Registry.RepoSettingsGet(p.RepoID)
			if err != nil {
				return RepoSettingsSnapshot{}, ipcerr.Internal("gitrpc: repoSettings.get: " + err.Error())
			}
			return repoSettingsSnapshotFrom(s), nil
		},
	)
}

// handleRepoSettingsSet writes the patch, then emits repoSettings.changed to every connected
// client.
func (r *Router) handleRepoSettingsSet(_ context.Context, _ *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleCall("repoSettings.set", params,
		func(p RepoSettingsSetParams) error {
			if p.Patch.WorktreePrepareScript != nil {
				return ipcerr.T(ipcerr.CodeReadOnly, "backend.space.gitrpc.prepareScriptSpaceOnly.body", nil)
			}
			return requireNonEmpty("repoSettings.set", "repoId", p.RepoID)
		},
		func(p RepoSettingsSetParams) (RepoSettingsSnapshot, error) {
			// Normalize before the storage write and event: a decomposed repoId must not write
			// unreadable rows.
			p.RepoID = gitpath.CleanNFC(p.RepoID)
			snapshot, err := r.setRepoSettings(p.RepoID, p.Patch.toModel())
			if err != nil {
				var structured *ipcerr.Error
				if errors.As(err, &structured) {
					return RepoSettingsSnapshot{}, structured
				}
				return RepoSettingsSnapshot{}, ipcerr.BadRequest("gitrpc: repoSettings.set: " + err.Error())
			}
			return snapshot, nil
		},
	)
}

func (r *Router) setRepoSettings(repoID string, patch model.GitRepoSettingsPatch) (RepoSettingsSnapshot, error) {
	s, err := r.deps.Registry.RepoSettingsSet(repoID, patch)
	if err != nil {
		return RepoSettingsSnapshot{}, err
	}
	snapshot := repoSettingsSnapshotFrom(s)
	r.repoSettingsChanged.Emit(RepoSettingsChangedPayload{RepoID: repoID, Settings: snapshot})
	return snapshot, nil
}

// EmitRepoSettingsChanged fans a non-repoSettings.set change (a repo file edited on disk) out to
// every client.
func (r *Router) EmitRepoSettingsChanged(repoID string, s model.GitRepoSettings) {
	r.repoSettingsChanged.Emit(RepoSettingsChangedPayload{RepoID: gitpath.CleanNFC(repoID), Settings: repoSettingsSnapshotFrom(s)})
}
