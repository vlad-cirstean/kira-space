package codeworkspace

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io/fs"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

var (
	// ErrConflict means the file on disk no longer matches the caller's base hash.
	ErrConflict = errors.New("codeworkspace: file changed on disk")
	// ErrTooLarge means the text exceeds MaxReadBytes, so the viewer could not reopen it.
	ErrTooLarge = errors.New("codeworkspace: text exceeds the size limit")
	// ErrNotRegular means the save target is not a regular file.
	ErrNotRegular = errors.New("codeworkspace: target is not a regular file")
	// ErrInvalidUTF8 means the text is not valid UTF-8.
	ErrInvalidUTF8 = errors.New("codeworkspace: text is not valid UTF-8")
)

// EditContent is the edit session's read: FileContent plus the on-disk hash guarding the save, and
// `notUtf8` for byte-inexact JSON.
type EditContent struct {
	Kind     string `json:"kind"` // found | missing | binary | tooLarge | notUtf8
	Text     string `json:"text"`
	Hash     string `json:"hash"`
	Language string `json:"language"`
}

func hashBytes(b []byte) string {
	sum := sha256.Sum256(b)
	return hex.EncodeToString(sum[:])
}

// ReadFileForEdit reads like ReadFile plus the on-disk SHA-256; non-UTF-8 text is refused since
// JSON would replace bad bytes and a save corrupt the file.
func ReadFileForEdit(svc *fileservice.Service, name string) (EditContent, error) {
	fc, err := ReadFile(svc, name)
	if err != nil {
		return EditContent{}, err
	}
	out := EditContent{Kind: fc.Kind, Language: fc.Language}
	if fc.Kind != "found" {
		return out, nil
	}
	if !utf8.ValidString(fc.Text) {
		out.Kind = "notUtf8"
		return out, nil
	}
	out.Text = fc.Text
	out.Hash = hashBytes([]byte(fc.Text))
	return out, nil
}

// currentHash hashes name's bytes, "" when absent; the read is bounded.
func currentHash(svc *fileservice.Service, name string) (string, error) {
	data, _, err := svc.Read(name, MaxReadBytes+1)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return "", nil
	case errors.Is(err, fileservice.ErrTooLarge):
		return "", ErrConflict
	case err != nil:
		return "", fmt.Errorf("codeworkspace: read for save: %w", err)
	}
	return hashBytes(data), nil
}

// WriteFile replaces name with text when its hash equals baseHash ("" means absent), returning the
// new hash; callers serialize against external writers.
func WriteFile(svc *fileservice.Service, name, text, baseHash string) (string, error) {
	if len(text) > MaxReadBytes {
		return "", ErrTooLarge
	}
	if !utf8.ValidString(text) {
		return "", ErrInvalidUTF8
	}
	info, err := svc.Stat(name)
	switch {
	case err == nil && !info.Mode.IsRegular():
		return "", ErrNotRegular
	case err != nil && !errors.Is(err, fs.ErrNotExist):
		return "", fmt.Errorf("codeworkspace: stat for save: %w", err)
	}
	cur, err := currentHash(svc, name)
	if err != nil {
		return "", err
	}
	if cur != baseHash {
		return "", ErrConflict
	}
	if _, err := svc.Write(name, []byte(text), fileservice.WriteOptions{KeepPerm: true}); err != nil {
		return "", fmt.Errorf("codeworkspace: save %s: %w", name, err)
	}
	return hashBytes([]byte(text)), nil
}
