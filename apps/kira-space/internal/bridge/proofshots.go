package bridge

import (
	"bytes"
	"encoding/base64"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"os"
	"path/filepath"
	"sync"
	"syscall"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const (
	maxShotFolders  = 8
	maxFolderSuffix = 99
)

// shotFolder is a folder ProofService created; a closed one takes no saves but can be revealed.
type shotFolder struct {
	path   string
	closed bool
}

// proofShotFolders maps opaque ids to created folders, so the renderer never sends a path.
type proofShotFolders struct {
	mu      sync.Mutex
	folders map[string]*shotFolder
	order   []string
}

// add registers path under a fresh id; past maxShotFolders the oldest id is forgotten and returned
// for cleanup.
func (p *proofShotFolders) add(path string) (id string, evicted *shotFolder) {
	id = ids.New(ids.Shot)
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.folders == nil {
		p.folders = map[string]*shotFolder{}
	}
	p.folders[id] = &shotFolder{path: path}
	p.order = append(p.order, id)
	if len(p.order) > maxShotFolders {
		old := *p.folders[p.order[0]]
		evicted = &old
		delete(p.folders, p.order[0])
		p.order = p.order[1:]
	}
	return id, evicted
}

func (p *proofShotFolders) unclosed() []string {
	p.mu.Lock()
	defer p.mu.Unlock()
	var out []string
	for _, f := range p.folders {
		if !f.closed {
			out = append(out, f.path)
		}
	}
	return out
}

func (p *proofShotFolders) get(id string) (shotFolder, bool) {
	p.mu.Lock()
	defer p.mu.Unlock()
	f, ok := p.folders[id]
	if !ok {
		return shotFolder{}, false
	}
	return *f, true
}

func (p *proofShotFolders) close(id string) (string, bool) {
	p.mu.Lock()
	defer p.mu.Unlock()
	f, ok := p.folders[id]
	if !ok {
		return "", false
	}
	f.closed = true
	return f.path, true
}

type ProofShotLocation struct {
	Path   string `json:"path"`   // effective parent folder
	Custom bool   `json:"custom"` // false: the Desktop default
	Exists bool   `json:"exists"` // false: the custom folder is gone
}

// ProofChooseShotLocationResult is the picker outcome; canceled leaves the location unchanged.
type ProofChooseShotLocationResult struct {
	Canceled bool              `json:"canceled"`
	Location ProofShotLocation `json:"location"`
}

type ProofOpenShotFolderArgs struct {
	SessionName string `json:"sessionName"`
}

type ProofShotFolderResult struct {
	ID   string `json:"id"`
	Path string `json:"path"`
}

type ProofSaveJpegToArgs struct {
	FolderID   string `json:"folderId"`
	Filename   string `json:"filename"`
	JpegBase64 string `json:"jpegBase64"`
}

type ProofSaveJpegToResult struct {
	Path string `json:"path"`
}

type ProofShotFolderArgs struct {
	FolderID string `json:"folderId"`
}

// desktopDir resolves the default parent per call, following HOME; never creates ~/Desktop.
func desktopDir() (string, error) {
	if d := os.Getenv("XDG_DESKTOP_DIR"); filepath.IsAbs(d) && isDir(d) {
		return d, nil
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return "", ipcerr.InternalErr(err)
	}
	if d := filepath.Join(home, "Desktop"); isDir(d) {
		return d, nil
	}
	return home, nil
}

func isDir(path string) bool {
	fi, err := fileservice.Host().Stat(path)
	return err == nil && fi.Dir
}

func (s *ProofService) shotLocation() (ProofShotLocation, error) {
	custom, err := s.Locations.ProofShotLocation()
	if err != nil {
		return ProofShotLocation{}, ipcerr.InternalErr(err)
	}
	if custom != "" {
		return ProofShotLocation{Path: custom, Custom: true, Exists: isDir(custom)}, nil
	}
	path, err := desktopDir()
	if err != nil {
		return ProofShotLocation{}, err
	}
	return ProofShotLocation{Path: path, Exists: true}, nil
}

func (s *ProofService) ShotLocation() (ProofShotLocation, error) { return s.shotLocation() }

// ChooseShotLocation stores a new parent folder; cancel and an unusable pick change nothing.
func (s *ProofService) ChooseShotLocation() (ProofChooseShotLocationResult, error) {
	picked, err := s.Dialogs.OpenDirectory(OpenDirectoryRequest{Title: i18n.T("backend.studio.proof.shotLocation.title", nil)})
	if err != nil {
		return ProofChooseShotLocationResult{}, ipcerr.InternalErr(err)
	}
	if picked == "" {
		loc, err := s.shotLocation()
		return ProofChooseShotLocationResult{Canceled: true, Location: loc}, err
	}
	picked = filepath.Clean(picked)
	if err := checkWritableDir(picked); err != nil {
		return ProofChooseShotLocationResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotLocationInvalid.body", map[string]string{"path": picked})
	}
	if err := s.Locations.SetProofShotLocation(picked); err != nil {
		return ProofChooseShotLocationResult{}, ipcerr.InternalErr(err)
	}
	loc, err := s.shotLocation()
	return ProofChooseShotLocationResult{Location: loc}, err
}

func checkWritableDir(path string) error {
	if !filepath.IsAbs(path) || !isDir(path) {
		return os.ErrInvalid
	}
	_, cleanup, err := fileservice.Host().TempDir(path, ".kira-shot-*")
	if err != nil {
		return err
	}
	cleanup()
	return nil
}

func (s *ProofService) ResetShotLocation() (ProofShotLocation, error) {
	if err := s.Locations.SetProofShotLocation(""); err != nil {
		return ProofShotLocation{}, ipcerr.InternalErr(err)
	}
	return s.shotLocation()
}

func (s *ProofService) OpenShotFolder(args ProofOpenShotFolderArgs) (ProofShotFolderResult, error) {
	loc, err := s.shotLocation()
	if err != nil {
		return ProofShotFolderResult{}, err
	}
	if loc.Custom && !loc.Exists {
		return ProofShotFolderResult{}, missingLocationErr(loc.Path)
	}
	path, err := mkFreshDir(loc.Path, safeBaseName(args.SessionName))
	if err != nil {
		return ProofShotFolderResult{}, err
	}
	id, _ := s.shots.add(path)
	return ProofShotFolderResult{ID: id, Path: path}, nil
}

func missingLocationErr(path string) error {
	return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotLocationMissing.body", map[string]string{"path": path})
}

// mkFreshDir creates parent/name, or name-2 ... when taken; Mkdir, never MkdirAll, so nothing is
// reused.
func mkFreshDir(parent, name string) (string, error) {
	for i := 1; i <= maxFolderSuffix; i++ {
		p := filepath.Join(parent, name)
		if i > 1 {
			p = filepath.Join(parent, fmt.Sprintf("%s-%d", name, i))
		}
		err := fileservice.Host().Mkdir(p)
		if err == nil {
			return p, nil
		}
		switch {
		case errors.Is(err, os.ErrExist):
		case errors.Is(err, os.ErrNotExist):
			return "", missingLocationErr(parent)
		case errors.Is(err, fs.ErrPermission), errors.Is(err, syscall.EROFS):
			return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotLocationUnwritable.body", map[string]string{"path": parent})
		default:
			return "", ipcerr.InternalErr(err)
		}
	}
	return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotFolderTaken.body", map[string]string{"name": name, "path": parent})
}

// decodeShot decodes a base64 screenshot, capping encoded and decoded size and checking magic
// bytes.
func decodeShot(b64 string, magic []byte, notKey string) ([]byte, error) {
	if len(b64) > maxShotBase64 {
		return nil, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.tooLarge.body", nil)
	}
	data, err := base64.StdEncoding.DecodeString(b64)
	if err != nil || len(data) > maxShotBytes || !bytes.HasPrefix(data, magic) {
		return nil, ipcerr.T(ipcerr.CodeBadRequest, notKey, nil)
	}
	return data, nil
}

// SaveJpegTo writes one screenshot into an OpenShotFolder folder, never over an existing file.
func (s *ProofService) SaveJpegTo(args ProofSaveJpegToArgs) (ProofSaveJpegToResult, error) {
	folder, ok := s.shots.get(args.FolderID)
	if !ok || folder.closed {
		return ProofSaveJpegToResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotFolderGone.body", nil)
	}
	dir := folder.path
	data, err := decodeShot(args.JpegBase64, jpegMagic, "backend.studio.proof.notJpeg.body")
	if err != nil {
		return ProofSaveJpegToResult{}, err
	}
	path := filepath.Join(dir, safeJpegName(args.Filename))
	if _, err := fileservice.Host().Lstat(path); err == nil {
		return ProofSaveJpegToResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotExists.body", nil)
	} else if !errors.Is(err, os.ErrNotExist) {
		return ProofSaveJpegToResult{}, ipcerr.InternalErr(err)
	}
	if err := fileservice.Host().WriteFile(path, data, 0o644); err != nil {
		return ProofSaveJpegToResult{}, ipcerr.InternalErr(err)
	}
	return ProofSaveJpegToResult{Path: path}, nil
}

// CloseShotFolder ends a save walk and removes the folder when nothing was written.
func (s *ProofService) CloseShotFolder(args ProofShotFolderArgs) error {
	if path, ok := s.shots.close(args.FolderID); ok {
		if err := fileservice.Host().Remove(path); err != nil && !errors.Is(err, os.ErrNotExist) {
			slog.Debug("proof: keep shot folder", "scope", "proof", "path", path, "err", err)
		}
	}
	return nil
}

func (s *ProofService) RevealShotFolder(args ProofShotFolderArgs) error {
	if s.Opener == nil {
		return ipcerr.T(ipcerr.CodeUnavailable, "backend.studio.proof.unavailable.body", nil)
	}
	folder, ok := s.shots.get(args.FolderID)
	if !ok || !isDir(folder.path) {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotFolderGone.body", nil)
	}
	if err := s.Opener.RevealFile(folder.path); err != nil {
		return ipcerr.InternalErr(err)
	}
	return nil
}
