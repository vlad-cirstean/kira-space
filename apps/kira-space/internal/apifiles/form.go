package apifiles

import (
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

// FileDetail is one collection file as the variables dialog edits it: raw text and base hash.
type FileDetail struct {
	configfs.FileView
	Kind string `json:"kind"`
}

// kindOf checks the file is a collection file; anything else is not.
func kindOf(file string) (string, error) {
	if strings.HasSuffix(file, CollectionExt) {
		return kindCollection, nil
	}
	return "", fmt.Errorf("%w: file name %q", configfs.ErrInvalid, file)
}

const kindCollection = "collection"

// FileText answers one file's text and state.
func (s *Store) FileText(file string) (FileDetail, error) {
	kind, err := kindOf(file)
	if err != nil {
		return FileDetail{}, err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.detailLocked(kind, file)
}

func (s *Store) detailLocked(kind, file string) (FileDetail, error) {
	fv, ok := s.collections.View(file)
	if !ok {
		return FileDetail{}, fmt.Errorf("%w: %s", ErrNotFound, file)
	}
	return FileDetail{FileView: fv, Kind: kind}, nil
}

// SaveFile writes text as the file's content, valid or not; a stale baseHash gives
// configfs.ErrConflict.
func (s *Store) SaveFile(file, baseHash, text string) (FileDetail, error) {
	kind, err := kindOf(file)
	if err != nil {
		return FileDetail{}, err
	}
	s.mu.Lock()
	s.pend = &Changes{}
	d, err := s.saveLocked(kind, file, baseHash, text)
	ch := *s.pend
	s.mu.Unlock()
	s.emit(ch)
	return d, err
}

func (s *Store) saveLocked(kind, file, baseHash, text string) (FileDetail, error) {
	if _, ok := s.collections.Get(file); !ok {
		return FileDetail{}, fmt.Errorf("%w: %s", ErrNotFound, file)
	}
	e, err := s.collections.Save(file, baseHash, []byte(text))
	if err != nil {
		return FileDetail{}, err
	}
	s.noteProblems1(file, collectionSig(e))
	return s.detailLocked(kind, file)
}

// Form applies the form's edits to the draft text as YAML node edits and decodes it; nothing is
// written.
func (s *Store) Form(file, text string, edits []configfs.Edit) (configfs.FormResult, error) {
	if _, err := kindOf(file); err != nil {
		return configfs.FormResult{}, err
	}
	return configfs.Form(s.dec.collection, file, []byte(text), edits), nil
}
