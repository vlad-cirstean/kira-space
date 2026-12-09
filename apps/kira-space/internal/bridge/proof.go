package bridge

import (
	"errors"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const (
	ChannelProofChanged = proof.ChannelChanged
)

const (
	maxShotBytes   = 64 << 20
	maxShotBase64  = maxShotBytes/3*4 + 8
	maxFilenameLen = 120
)

var (
	jpegMagic = []byte{0xFF, 0xD8, 0xFF}
	pngMagic  = []byte("\x89PNG\r\n\x1a\n")
)

var unsafeFilenameChars = regexp.MustCompile(`[^\p{L}\p{N}._ -]+`)

// ProofShell is the window manager ProofService drives; main binds Open.
type ProofShell interface {
	Keys() []string
	Focus(key string) bool
	SetTitle(key, title string) bool
	Open(rec shell.WindowRecord)
}

// ProofWindowTargets remembers each proof window's session, read once at boot; not renderer-bound.
type ProofWindowTargets struct {
	mu sync.Mutex
	m  map[string]string
}

func (t *ProofWindowTargets) Set(key, sessionID string) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.m == nil {
		t.m = map[string]string{}
	}
	t.m[key] = sessionID
}

func (t *ProofWindowTargets) Get(key string) (string, bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	id, ok := t.m[key]
	return id, ok
}

func (t *ProofWindowTargets) Forget(key string) {
	t.mu.Lock()
	defer t.mu.Unlock()
	delete(t.m, key)
}

type ProofShotLocations interface {
	ProofShotLocation() (string, error)
	SetProofShotLocation(path string) error
}

// ProofRevealer reveals a folder in the file manager (shell.NewDeferredFileOpener).
type ProofRevealer interface {
	OpenFile(path string) error
	RevealFile(path string) error
}

type ProofClipboard interface {
	MultiImage() bool
	WriteImages(paths []string) error
}

// ProofService is the validation-proof window's surface: history, sessions, steps, view state,
// edits, the window and screenshots.
type ProofService struct {
	Svc     *proof.Service
	Dialogs Dialogs
	Windows *repos.WindowsRepo
	Events  appcore.Emitter
	Targets *ProofWindowTargets
	// Shell is nil until main binds the window opener.
	Shell ProofShell
	// Locations stores the screenshot folder; Opener reveals it (nil: unavailable).
	Locations ProofShotLocations
	Opener    ProofRevealer
	Clipboard ProofClipboard
	// Folder resolves a task folder's path; main binds it once the board exists.
	Folder func(taskID string) (string, error)

	openMu sync.Mutex
	shots  proofShotFolders
	// clips holds copy batches; lastClip is the batch now on the clipboard.
	clips    proofShotFolders
	clipMu   sync.Mutex
	lastClip string
}

type ProofSessionArgs struct {
	SessionID string `json:"sessionId"`
}

type ProofRevArgs struct {
	SessionID string `json:"sessionId"`
	Rev       int    `json:"rev"`
}

type ProofStepArgs struct {
	SessionID string `json:"sessionId"`
	Rev       int    `json:"rev"`
	Ordinal   int    `json:"ordinal"`
}

type ProofSetViewStateArgs struct {
	SessionID string          `json:"sessionId"`
	Rev       int             `json:"rev"`
	Ordinal   int             `json:"ordinal"`
	State     proof.ViewState `json:"state"`
}

// ProofOpenArgs names one proof by task and folder.
type ProofOpenArgs struct {
	TaskID string `json:"taskId"`
	Slug   string `json:"slug"`
}

// ProofOpenResult names the window and whether this call created it.
type ProofOpenResult struct {
	Key    string `json:"key"`
	Opened bool   `json:"opened"`
}

type ProofWindowKeyArgs struct {
	Key string `json:"key"`
}

// ProofWindowTarget is the session a proof window was opened for, or null.
type ProofWindowTarget struct {
	SessionID *string `json:"sessionId"`
}

func proofErr(err error) error {
	if err == nil {
		return nil
	}
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie
	}
	var pe *repos.ProofError
	if errors.As(err, &pe) {
		if pe.Code == repos.ProofNotFound {
			return ipcerr.NotFound(pe.Msg)
		}
		return ipcerr.BadRequest(pe.Msg)
	}
	var inv *proof.InvalidError
	if errors.As(err, &inv) {
		return ipcerr.BadRequest(inv.Msg)
	}
	return ipcerr.InternalErr(err)
}

func proofResult[T any](v T, err error) (T, error) { return v, proofErr(err) }

func proofID(id string) error {
	if id == "" || len(id) > 64 {
		return ipcerr.Contract("sessionId is required and at most 64 bytes")
	}
	return nil
}

func (s *ProofService) Session(args ProofSessionArgs) (proof.Detail, error) {
	if err := proofID(args.SessionID); err != nil {
		return proof.Detail{}, err
	}
	return proofResult(s.Svc.Session(args.SessionID))
}

func (s *ProofService) Step(args ProofStepArgs) (proof.StepDetail, error) {
	if err := proofID(args.SessionID); err != nil {
		return proof.StepDetail{}, err
	}
	return proofResult(s.Svc.Step(args.SessionID, args.Rev, args.Ordinal))
}

func (s *ProofService) ViewState(args ProofRevArgs) ([]proof.ViewStateEntry, error) {
	if err := proofID(args.SessionID); err != nil {
		return nil, err
	}
	return proofResult(s.Svc.ViewStates(args.SessionID, args.Rev))
}

func (s *ProofService) SetViewState(args ProofSetViewStateArgs) error {
	if err := proofID(args.SessionID); err != nil {
		return err
	}
	return proofErr(s.Svc.SetViewState(args.SessionID, args.Rev, args.Ordinal, args.State))
}

// ProofAcceptArgs names the pending edit the user was shown; Token comes from Detail.Pending.
type ProofAcceptArgs struct {
	SessionID string `json:"sessionId"`
	Token     string `json:"token"`
}

func (s *ProofService) AcceptEdit(args ProofAcceptArgs) error {
	if err := proofID(args.SessionID); err != nil {
		return err
	}
	return proofErr(s.Svc.AcceptEdit(args.SessionID, args.Token))
}

func (s *ProofService) RejectEdit(args ProofSessionArgs) error {
	if err := proofID(args.SessionID); err != nil {
		return err
	}
	return proofErr(s.Svc.RejectEdit(args.SessionID))
}

func (s *ProofService) Delete(args ProofSessionArgs) error {
	if err := proofID(args.SessionID); err != nil {
		return err
	}
	return proofErr(s.Svc.Delete(args.SessionID))
}

func (s *ProofService) OpenFolder(args ProofSessionArgs) error {
	return s.withFolder(args.SessionID, func(p string) error { return s.Opener.OpenFile(p) })
}

func (s *ProofService) RevealFolder(args ProofSessionArgs) error {
	return s.withFolder(args.SessionID, func(p string) error { return s.Opener.RevealFile(p) })
}

func (s *ProofService) withFolder(sessionID string, fn func(string) error) error {
	if err := proofID(sessionID); err != nil {
		return err
	}
	if s.Opener == nil || s.Folder == nil {
		return nil
	}
	taskID, slug, ok, err := s.Svc.LinkOf(sessionID)
	if err != nil {
		return proofErr(err)
	}
	if !ok {
		return ipcerr.NotFoundNamed("proofs/" + sessionID)
	}
	root, err := s.Folder(taskID)
	if err != nil {
		return ipcerr.InternalErr(err)
	}
	if root == "" {
		return nil
	}
	return fn(filepath.Join(root, "proofs", slug))
}

// OpenWindow shows a proof's window, creating or focusing it; a proof is named by task id and
// folder.
func (s *ProofService) OpenWindow(args ProofOpenArgs) (ProofOpenResult, error) {
	if args.TaskID == "" || len(args.TaskID) > 128 || args.Slug == "" || len(args.Slug) > 64 {
		return ProofOpenResult{}, ipcerr.Contract("taskId and slug are required")
	}
	if s.Shell == nil {
		return ProofOpenResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.unavailable.body", nil)
	}
	sessionID, ok, err := s.Svc.SessionOf(args.TaskID, args.Slug)
	if err != nil {
		return ProofOpenResult{}, proofErr(err)
	}
	if !ok {
		return ProofOpenResult{}, ipcerr.NotFoundNamed("proofs/" + args.Slug)
	}
	s.openMu.Lock()
	defer s.openMu.Unlock()
	key := proof.WindowKeyPrefix + sessionID
	if slices.Contains(s.Shell.Keys(), key) {
		s.Shell.Focus(key)
		return ProofOpenResult{Key: key}, nil
	}
	records, err := s.Windows.List()
	if err != nil {
		return ProofOpenResult{}, ipcerr.InternalErr(err)
	}
	order := 0
	for _, r := range records {
		if r.Order >= order {
			order = r.Order + 1
		}
	}
	if err := s.Windows.Create(model.WindowRecord{Key: key, Order: order}); err != nil {
		return ProofOpenResult{}, ipcerr.InternalErr(err)
	}
	s.Targets.Set(key, sessionID)
	s.Shell.Open(shell.WindowRecord{Key: key, Order: order})
	s.Shell.SetTitle(key, i18n.T("backend.studio.proof.window.title", nil))
	return ProofOpenResult{Key: key, Opened: true}, nil
}

// WindowTarget returns the window's session, read once at boot.
func (s *ProofService) WindowTarget(args ProofWindowKeyArgs) (ProofWindowTarget, error) {
	if !proof.IsWindowKey(args.Key) {
		return ProofWindowTarget{}, nil
	}
	if id, ok := s.Targets.Get(args.Key); ok {
		return ProofWindowTarget{SessionID: &id}, nil
	}
	return ProofWindowTarget{}, nil
}

// safeBaseName reduces a suggested name to a plain file name without image suffix.
func safeBaseName(name string) string {
	base := filepath.Base(strings.TrimSpace(name))
	switch strings.ToLower(filepath.Ext(base)) {
	case ".jpg", ".jpeg", ".png":
		base = strings.TrimSuffix(base, filepath.Ext(base))
	}
	base = strings.Trim(unsafeFilenameChars.ReplaceAllString(base, "_"), " .")
	if base == "" {
		base = "proof"
	}
	if r := []rune(base); len(r) > maxFilenameLen {
		base = string(r[:maxFilenameLen])
	}
	return base
}

func safeJpegName(name string) string { return safeBaseName(name) + ".jpg" }

func safePngName(name string) string { return safeBaseName(name) + ".png" }
