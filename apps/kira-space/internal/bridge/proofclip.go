package bridge

import (
	"errors"
	"log/slog"
	"os"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type ProofShotClipboard struct {
	MultiImage bool `json:"multiImage"`
}

type ProofShotClipResult struct {
	ID string `json:"id"`
}

type ProofAddShotClipArgs struct {
	ClipID    string `json:"clipId"`
	Filename  string `json:"filename"`
	PngBase64 string `json:"pngBase64"`
}

type ProofShotClipArgs struct {
	ClipID string `json:"clipId"`
}

type ProofCommitShotClipResult struct {
	Count int `json:"count"`
}

func (s *ProofService) multiImage() bool {
	return s.Clipboard != nil && s.Clipboard.MultiImage()
}

func clipboardUnavailableErr() error {
	return ipcerr.T(ipcerr.CodeUnavailable, "backend.studio.proof.clipboardUnavailable.body", nil)
}

func clipGoneErr() error {
	return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotFolderGone.body", nil)
}

func (s *ProofService) ShotClipboard() (ProofShotClipboard, error) {
	return ProofShotClipboard{MultiImage: s.multiImage()}, nil
}

func (s *ProofService) OpenShotClip() (ProofShotClipResult, error) {
	if !s.multiImage() {
		return ProofShotClipResult{}, clipboardUnavailableErr()
	}
	dir, _, err := fileservice.Host().TempDir("", "kira-proof-clip-")
	if err != nil {
		return ProofShotClipResult{}, ipcerr.InternalErr(err)
	}
	id, evicted := s.clips.add(dir)
	if evicted != nil && !evicted.closed {
		// An abandoned batch (its window closed mid-walk) would keep its files in TMPDIR.
		removeClipDir(evicted.path)
	}
	return ProofShotClipResult{ID: id}, nil
}

func removeClipDir(path string) {
	if err := fileservice.Host().RemoveAll(path); err != nil {
		slog.Debug("proof: remove clip batch", "scope", "proof", "path", path, "err", err)
	}
}

// D ServiceShutdown removes every batch's files at quit, since screenshots must not outlive it;
// Wails calls it, unbound.
func (s *ProofService) ServiceShutdown() error {
	for _, path := range s.clips.unclosed() {
		removeClipDir(path)
	}
	s.clipMu.Lock()
	defer s.clipMu.Unlock()
	if s.lastClip != "" {
		removeClipDir(s.lastClip)
		s.lastClip = ""
	}
	return nil
}

// AddShotClip writes one PNG into an open batch, never over an existing file.
func (s *ProofService) AddShotClip(args ProofAddShotClipArgs) error {
	clip, ok := s.clips.get(args.ClipID)
	if !ok || clip.closed {
		return clipGoneErr()
	}
	data, err := decodeShot(args.PngBase64, pngMagic, "backend.studio.proof.notPng.body")
	if err != nil {
		return err
	}
	path := filepath.Join(clip.path, safePngName(args.Filename))
	if _, err := fileservice.Host().Lstat(path); err == nil {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.shotExists.body", nil)
	} else if !errors.Is(err, os.ErrNotExist) {
		return ipcerr.InternalErr(err)
	}
	if err := fileservice.Host().WriteFile(path, data, 0o644); err != nil {
		return ipcerr.InternalErr(err)
	}
	return nil
}

// D CommitShotClip puts a batch's PNGs on the clipboard; the previous batch's files go after the
// write succeeds.
func (s *ProofService) CommitShotClip(args ProofShotClipArgs) (ProofCommitShotClipResult, error) {
	clip, ok := s.clips.get(args.ClipID)
	if !ok || clip.closed {
		return ProofCommitShotClipResult{}, clipGoneErr()
	}
	if !s.multiImage() {
		return ProofCommitShotClipResult{}, clipboardUnavailableErr()
	}
	entries, err := fileservice.Host().ReadDir(clip.path)
	if err != nil {
		return ProofCommitShotClipResult{}, ipcerr.InternalErr(err)
	}
	var paths []string
	for _, e := range entries {
		if e.Mode.IsRegular() && strings.EqualFold(filepath.Ext(e.Name), ".png") {
			paths = append(paths, filepath.Join(clip.path, e.Name))
		}
	}
	if len(paths) == 0 {
		return ProofCommitShotClipResult{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.proof.clipEmpty.body", nil)
	}
	// One lock spans write and swap: commits cannot remove each other's batch.
	s.clipMu.Lock()
	defer s.clipMu.Unlock()
	if err := s.Clipboard.WriteImages(paths); err != nil {
		return ProofCommitShotClipResult{}, ipcerr.InternalErr(err)
	}
	s.clips.close(args.ClipID)
	if s.lastClip != "" && s.lastClip != clip.path {
		removeClipDir(s.lastClip)
	}
	s.lastClip = clip.path
	return ProofCommitShotClipResult{Count: len(paths)}, nil
}

// D CloseShotClip drops an uncommitted batch; committed or unknown ids are no-ops.
func (s *ProofService) CloseShotClip(args ProofShotClipArgs) error {
	clip, ok := s.clips.get(args.ClipID)
	if !ok || clip.closed {
		return nil
	}
	s.clips.close(args.ClipID)
	removeClipDir(clip.path)
	return nil
}
