package bridge

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// GitService is the bound git surface: each method runs a gitrpc handler on the window's shared
// Conn.
type GitService struct {
	windows *GitWindows
}

func NewGitService(windows *GitWindows) *GitService { return &GitService{windows: windows} }

// callGit runs one gitrpc request on the window's Conn; handlers answer T directly, review comment
// exports an encoded json.RawMessage.
func callGit[T any](ctx context.Context, windows *GitWindows, key, method string, params any) (T, error) {
	var zero T
	raw, err := json.Marshal(params)
	if err != nil {
		return zero, ipcerr.Wrap(fmt.Errorf("gitservice: %s: %w", method, err))
	}
	w, err := windows.get(key)
	if err != nil {
		return zero, err
	}
	res, err := w.handlers.Request(ctx, method, raw)
	if err != nil {
		return zero, ipcerr.Wrap(err)
	}
	switch v := res.(type) {
	case json.RawMessage:
		var out T
		if err := json.Unmarshal(v, &out); err != nil {
			return zero, ipcerr.Wrap(fmt.Errorf("gitservice: %s: %w", method, err))
		}
		return out, nil
	case T:
		return v, nil
	}
	return zero, ipcerr.Wrap(fmt.Errorf("gitservice: %s: unexpected result type", method))
}

type GitAppInitArgs struct {
	WindowKey string `json:"windowKey"`
}

type GitRepoOpenArgs struct {
	WindowKey string                `json:"windowKey"`
	Params    gitrpc.RepoOpenParams `json:"params"`
}

type GitRepoCloseArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.RepoCloseParams `json:"params"`
}

type GitStatusGetArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.StatusGetParams `json:"params"`
}

type GitRefsListArgs struct {
	WindowKey string                `json:"windowKey"`
	Params    gitrpc.RefsListParams `json:"params"`
}

type GitCommitDetailArgs struct {
	WindowKey string                    `json:"windowKey"`
	Params    gitrpc.CommitDetailParams `json:"params"`
}

type GitCommitFileDiffArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.CommitFileDiffParams `json:"params"`
}

type GitWorkingDetailArgs struct {
	WindowKey string                     `json:"windowKey"`
	Params    gitrpc.WorkingDetailParams `json:"params"`
}

type GitFileReadArgs struct {
	WindowKey string                `json:"windowKey"`
	Params    gitrpc.FileReadParams `json:"params"`
}

type GitFileGoToTargetArgs struct {
	WindowKey string                      `json:"windowKey"`
	Params    gitrpc.FileGoToTargetParams `json:"params"`
}

type GitBlameLineArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.BlameLineParams `json:"params"`
}

type GitSearchRunArgs struct {
	WindowKey string                 `json:"windowKey"`
	Params    gitrpc.SearchRunParams `json:"params"`
}

type GitRepoSettingsGetArgs struct {
	WindowKey string                       `json:"windowKey"`
	Params    gitrpc.RepoSettingsGetParams `json:"params"`
}

type GitRepoSettingsSetArgs struct {
	WindowKey string                       `json:"windowKey"`
	Params    gitrpc.RepoSettingsSetParams `json:"params"`
}

// AppInit answers app.init: contract version, git discovery status, date format.
func (s *GitService) AppInit(ctx context.Context, a GitAppInitArgs) (gitrpc.AppInitResult, error) {
	return callGit[gitrpc.AppInitResult](ctx, s.windows, a.WindowKey, "app.init", struct{}{})
}

func (s *GitService) RepoOpen(ctx context.Context, a GitRepoOpenArgs) (gitrpc.RepoOpenResult, error) {
	return callGit[gitrpc.RepoOpenResult](ctx, s.windows, a.WindowKey, "repo.open", a.Params)
}

func (s *GitService) RepoClose(ctx context.Context, a GitRepoCloseArgs) (struct{}, error) {
	return callGit[struct{}](ctx, s.windows, a.WindowKey, "repo.close", a.Params)
}

func (s *GitService) StatusGet(ctx context.Context, a GitStatusGetArgs) (gitpreflight.StatusSummary, error) {
	return callGit[gitpreflight.StatusSummary](ctx, s.windows, a.WindowKey, "status.get", a.Params)
}

func (s *GitService) RefsList(ctx context.Context, a GitRefsListArgs) (gitsession.RefsResult, error) {
	return callGit[gitsession.RefsResult](ctx, s.windows, a.WindowKey, "refs.list", a.Params)
}

func (s *GitService) CommitDetail(ctx context.Context, a GitCommitDetailArgs) (porcelain.CommitDetail, error) {
	return callGit[porcelain.CommitDetail](ctx, s.windows, a.WindowKey, "commit.detail", a.Params)
}

func (s *GitService) CommitFileDiff(ctx context.Context, a GitCommitFileDiffArgs) (gitsession.FileDiffResult, error) {
	return callGit[gitsession.FileDiffResult](ctx, s.windows, a.WindowKey, "commit.fileDiff", a.Params)
}

func (s *GitService) WorkingDetail(ctx context.Context, a GitWorkingDetailArgs) (gitrpc.WorkingDetailResult, error) {
	return callGit[gitrpc.WorkingDetailResult](ctx, s.windows, a.WindowKey, "working.detail", a.Params)
}

func (s *GitService) FileRead(ctx context.Context, a GitFileReadArgs) (gitsession.BlobResult, error) {
	return callGit[gitsession.BlobResult](ctx, s.windows, a.WindowKey, "file.read", a.Params)
}

func (s *GitService) FileGoToTarget(ctx context.Context, a GitFileGoToTargetArgs) (gitsession.GoToTarget, error) {
	return callGit[gitsession.GoToTarget](ctx, s.windows, a.WindowKey, "file.goToTarget", a.Params)
}

func (s *GitService) BlameLine(ctx context.Context, a GitBlameLineArgs) (porcelain.BlameLine, error) {
	return callGit[porcelain.BlameLine](ctx, s.windows, a.WindowKey, "blame.line", a.Params)
}

func (s *GitService) SearchRun(ctx context.Context, a GitSearchRunArgs) (gitrpc.SearchRunResult, error) {
	return callGit[gitrpc.SearchRunResult](ctx, s.windows, a.WindowKey, "search.run", a.Params)
}

func (s *GitService) RepoSettingsGet(ctx context.Context, a GitRepoSettingsGetArgs) (gitrpc.RepoSettingsSnapshot, error) {
	return callGit[gitrpc.RepoSettingsSnapshot](ctx, s.windows, a.WindowKey, "repoSettings.get", a.Params)
}

// RepoSettingsSet answers repoSettings.set; a patch touching a Kira-Space-only field is refused
// first.
func (s *GitService) RepoSettingsSet(ctx context.Context, a GitRepoSettingsSetArgs) (gitrpc.RepoSettingsSnapshot, error) {
	if patchTouchesRestrictedField(a.Params.Patch) {
		return gitrpc.RepoSettingsSnapshot{}, errRestrictedSetting()
	}
	return callGit[gitrpc.RepoSettingsSnapshot](ctx, s.windows, a.WindowKey, "repoSettings.set", a.Params)
}
