package bridge

import (
	"context"
	"errors"
	"runtime"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/editorlaunch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filesearch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// EditorLauncher opens paths in the user's code editor, detached; nil means none in this build.
type EditorLauncher interface {
	Open(paths []string) error
}

type TaskRevealer interface {
	RevealFile(path string) error
}

// AdeTaskFileArgs names one worktree file; Path "" is the root for Reveal and Open in editor.
type AdeTaskFileArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	// IfStat is optional: TaskFileRead answers kind "unchanged", with no content, when the file
	// still matches.
	IfStat *codeworkspace.FileStat `json:"ifStat,omitempty"`
}

// AdeTaskFileWriteArgs saves Text over Path when the file's hash equals BaseHash.
type AdeTaskFileWriteArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

type AdeTaskFileBlameArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	Line     int    `json:"line"`
}

// AdeTaskFilesSearchArgs starts the worktree's content search; WindowKey targets the coalesced
// push.
type AdeTaskFilesSearchArgs struct {
	BranchID      string `json:"branchId"`
	WindowKey     string `json:"windowKey"`
	Query         string `json:"query"`
	Regex         bool   `json:"regex"`
	CaseSensitive bool   `json:"caseSensitive"`
	WholeWord     bool   `json:"wholeWord"`
}

// AdeTaskLaunchers says what Reveal and Open in editor do here; Reveal is "finder", "explorer",
// "fileManager" or "none".
type AdeTaskLaunchers struct {
	Reveal string `json:"reveal"`
	Editor bool   `json:"editor"`
}

// AdeTaskFilesDirArgs names one folder; Dir "" is the worktree root.
type AdeTaskFilesDirArgs struct {
	BranchID string `json:"branchId"`
	Dir      string `json:"dir"`
}

// AdeTaskFilesFindArgs asks for the worktree paths whose name holds Query.
type AdeTaskFilesFindArgs struct {
	BranchID string `json:"branchId"`
	Query    string `json:"query"`
}

// AdeTaskFileDir is one listed folder with the worktree root; Main is true when the row has no
// worktree and the repo's main shows.
type AdeTaskFileDir struct {
	Entries   []codeworkspace.FileEntry `json:"entries"`
	Truncated bool                      `json:"truncated"`
	Root      string                    `json:"root"`
	Main      bool                      `json:"main"`
}

// AdeTaskFileStatus is the git status glyph by worktree path.
type AdeTaskFileStatus struct {
	Status map[string]string `json:"status"`
}

// taskFilesCall validates the branch id, runs call as the user and maps its error.
func taskFilesCall[T any](ctx context.Context, branchID string, call func(context.Context) (T, error)) (T, error) {
	var zero T
	if err := validateAdeItemID(branchID, "branchId"); err != nil {
		return zero, err
	}
	v, err := call(adeUserCtx(ctx))
	if err != nil {
		return zero, adeTaskError(err)
	}
	return v, nil
}

// TaskFiles lists one folder from disk, never through git.
func (s *AdeTaskService) TaskFiles(ctx context.Context, args AdeTaskFilesDirArgs) (AdeTaskFileDir, error) {
	return taskFilesCall(ctx, args.BranchID, func(ctx context.Context) (AdeTaskFileDir, error) {
		l, err := s.Engine.TaskFiles(ctx, args.BranchID, args.Dir)
		return AdeTaskFileDir{Entries: l.Entries, Truncated: l.Truncated, Root: l.Root, Main: l.Main}, err
	})
}

// TaskFilesStatus answers the git status badges: the one files call that runs git.
func (s *AdeTaskService) TaskFilesStatus(ctx context.Context, args adewire.BranchArgs) (AdeTaskFileStatus, error) {
	return taskFilesCall(ctx, args.BranchID, func(ctx context.Context) (AdeTaskFileStatus, error) {
		st, err := s.Engine.TaskFilesStatus(ctx, args.BranchID)
		return AdeTaskFileStatus{Status: st}, err
	})
}

// TaskFilesFind walks the worktree for names holding the query; a newer find answers E_CANCELLED.
func (s *AdeTaskService) TaskFilesFind(ctx context.Context, args AdeTaskFilesFindArgs) (filesearch.FoundPaths, error) {
	if args.Query == "" {
		return filesearch.FoundPaths{}, ipcerr.Required("query")
	}
	return taskFilesCall(ctx, args.BranchID, func(ctx context.Context) (filesearch.FoundPaths, error) {
		found, err := s.Engine.TaskFilesFind(ctx, args.BranchID, args.Query)
		if errors.Is(err, context.Canceled) {
			err = ipcerr.New(string(ipcerr.CodeCancelled), context.Canceled.Error())
		}
		return found, err
	})
}

func (s *AdeTaskService) TaskFileRead(ctx context.Context, args AdeTaskFileArgs) (codeworkspace.FileContent, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return codeworkspace.FileContent{}, err
	}
	if args.Path == "" {
		return codeworkspace.FileContent{}, ipcerr.Required("path")
	}
	c, err := s.Engine.TaskFileRead(ctx, args.BranchID, args.Path, args.IfStat)
	return c, adeTaskError(err)
}

// TaskFileWrite saves an edited worktree file atomically if the base hash holds; a changed or
// deleted file is E_CONFLICT, untouched.
func (s *AdeTaskService) TaskFileWrite(ctx context.Context, args AdeTaskFileWriteArgs) (CodeWorkspaceWriteResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return CodeWorkspaceWriteResult{}, err
	}
	if args.Path == "" {
		return CodeWorkspaceWriteResult{}, ipcerr.Required("path")
	}
	hash, err := s.Engine.TaskFileWrite(ctx, args.BranchID, args.Path, args.Text, args.BaseHash)
	if isEditWriteErr(err) {
		return CodeWorkspaceWriteResult{}, editWriteError(err)
	}
	if err != nil {
		return CodeWorkspaceWriteResult{}, adeTaskError(err)
	}
	return CodeWorkspaceWriteResult{Hash: hash}, nil
}

func (s *AdeTaskService) TaskFileBlame(ctx context.Context, args AdeTaskFileBlameArgs) (porcelain.BlameLine, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return porcelain.BlameLine{}, err
	}
	if args.Path == "" {
		return porcelain.BlameLine{}, ipcerr.Required("path")
	}
	if args.Line < 1 {
		return porcelain.BlameLine{}, adeTaskInvalid("line must be 1 or greater")
	}
	l, err := s.Engine.TaskFileBlame(ctx, args.BranchID, args.Path, args.Line)
	return l, adeTaskError(err)
}

// TaskFileGoToTarget resolves a review path against the branch's worktree.
func (s *AdeTaskService) TaskFileGoToTarget(ctx context.Context, args adewire.TaskFileGoToTargetArgs) (gitsession.GoToTarget, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return gitsession.GoToTarget{}, err
	}
	if err := validateAdeItemID(args.Rev, "rev"); err != nil {
		return gitsession.GoToTarget{}, err
	}
	if args.Path == "" {
		return gitsession.GoToTarget{}, ipcerr.Required("path")
	}
	t, err := s.Engine.TaskFileGoToTarget(ctx, args.BranchID, args.Rev, args.Path)
	return t, adeTaskError(err)
}

func (s *AdeTaskService) TaskFilesSearch(ctx context.Context, args AdeTaskFilesSearchArgs) (CodeWorkspaceSearchHandle, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return CodeWorkspaceSearchHandle{}, err
	}
	if args.WindowKey == "" {
		return CodeWorkspaceSearchHandle{}, ipcerr.Required("windowKey")
	}
	if args.Query == "" {
		return CodeWorkspaceSearchHandle{}, ipcerr.Required("query")
	}
	req := filesearch.Request{
		Query: args.Query, Regex: args.Regex, CaseSensitive: args.CaseSensitive, WholeWord: args.WholeWord,
	}
	if err := filesearch.ValidatePattern(req); err != nil {
		return CodeWorkspaceSearchHandle{}, ipcerr.BadRequest(err.Error())
	}
	sess, err := s.Engine.TaskFilesSession(ctx, args.BranchID)
	if err != nil {
		return CodeWorkspaceSearchHandle{}, adeTaskError(err)
	}
	return runSearch(s.Emit, sess, args.WindowKey, req), nil
}

func (s *AdeTaskService) TaskFilesCancelSearch(args adewire.BranchArgs) error {
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if sess := s.Engine.TaskFilesPeek(args.BranchID); sess != nil {
		sess.CancelSearch()
	}
	return nil
}

func (s *AdeTaskService) TaskFilesClose(args adewire.BranchArgs) error {
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	s.Engine.TaskFilesClose(args.BranchID)
	return nil
}

func (s *AdeTaskService) TaskFileReveal(ctx context.Context, args AdeTaskFileArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if s.Revealer == nil {
		return ipcerr.T(ipcerr.CodeUnsupported, "backend.space.ade.files.launchUnsupported.body", nil)
	}
	_, abs, err := s.Engine.TaskFileTarget(ctx, args.BranchID, args.Path)
	if err != nil {
		return adeTaskError(err)
	}
	return ipcerr.InternalErr(s.Revealer.RevealFile(abs))
}

func (s *AdeTaskService) TaskFileOpenInEditor(ctx context.Context, args AdeTaskFileArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if s.Editor == nil {
		return ipcerr.T(ipcerr.CodeUnsupported, "backend.space.ade.files.launchUnsupported.body", nil)
	}
	root, abs, err := s.Engine.TaskFileTarget(ctx, args.BranchID, args.Path)
	if err != nil {
		return adeTaskError(err)
	}
	paths := []string{root}
	if args.Path != "" {
		paths = append(paths, abs)
	}
	if err := s.Editor.Open(paths); err != nil {
		if errors.Is(err, editorlaunch.ErrNotFound) {
			return ipcerr.T(ipcerr.CodeNotFound, "backend.space.ade.files.editorMissing.body", nil)
		}
		return ipcerr.InternalErr(err)
	}
	return nil
}

func (s *AdeTaskService) TaskFilesLaunchers() AdeTaskLaunchers {
	l := AdeTaskLaunchers{Reveal: "none", Editor: s.Editor != nil}
	if s.Revealer == nil {
		return l
	}
	switch runtime.GOOS {
	case "darwin":
		l.Reveal = "finder"
	case "windows":
		l.Reveal = "explorer"
	default:
		l.Reveal = "fileManager"
	}
	return l
}
