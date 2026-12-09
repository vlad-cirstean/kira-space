package codeworkspace

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io/fs"
	"path/filepath"
	"strings"
	"sync"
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
	// ErrBinary means the text holds a NUL byte near its start, so the file would read as binary.
	ErrBinary = errors.New("codeworkspace: text holds a NUL byte")
	// ErrGitFile means the path is, or lies under, a .git that is a file: a linked worktree's
	// pointer to its real git dir. Nothing under it can be edited, so it is read only.
	ErrGitFile = errors.New("codeworkspace: .git is a pointer file, read only")
)

// saveMu serializes every save in the process, so a repo-file tab and a Files window writing
// one file cannot interleave hash compare and replace.
var saveMu sync.Mutex

// InGitDir reports whether any path segment of name is .git, case-insensitive; the edit guards
// refuse such paths.
func InGitDir(name string) bool {
	for _, seg := range strings.FieldsFunc(name, func(r rune) bool { return r == '/' || r == filepath.Separator }) {
		if strings.EqualFold(seg, ".git") {
			return true
		}
	}
	return false
}

// GitPointer says name is, or lies under, a `.git` that is a file (see ErrGitFile). It decides by a
// stat of that `.git` entry, whatever the task kind.
func GitPointer(svc *fileservice.Service, name string) bool {
	segs := strings.FieldsFunc(name, func(r rune) bool { return r == '/' || r == filepath.Separator })
	for i, seg := range segs {
		if strings.EqualFold(seg, ".git") {
			info, err := svc.Stat(strings.Join(segs[:i+1], "/"))
			return err == nil && !info.Dir
		}
	}
	return false
}

// EditContent is the edit session's read: FileContent plus the on-disk hash guarding the save, and
// `notUtf8` for byte-inexact JSON and `readOnly` for a `.git` pointer file.
type EditContent struct {
	Kind     string `json:"kind"` // found | missing | binary | tooLarge | notUtf8 | readOnly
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
	if fc.ReadOnly {
		out.Kind = "readOnly"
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
// new hash. Saves serialize on saveMu; the gap between compare and replace stays open to external
// writers.
func WriteFile(svc *fileservice.Service, name, text, baseHash string) (string, error) {
	saveMu.Lock()
	defer saveMu.Unlock()
	if len(text) > MaxReadBytes {
		return "", ErrTooLarge
	}
	if !utf8.ValidString(text) {
		return "", ErrInvalidUTF8
	}
	if strings.IndexByte(text[:min(len(text), binarySniffBytes)], 0) >= 0 {
		return "", ErrBinary
	}
	if GitPointer(svc, name) {
		return "", ErrGitFile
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
