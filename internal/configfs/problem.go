package configfs

import (
	"errors"
	"fmt"
)

// Problem is a validation failure; Line and Col are 1-based (0 when not line-specific), Path is a
// JSON pointer, Message never echoes the value.
type Problem struct {
	Line    int    `json:"line"`
	Col     int    `json:"col"`
	Path    string `json:"path"`
	Message string `json:"message"`
}

// ErrInvalid marks a caller mistake: a bad file name or an oversized file.
var ErrInvalid = errors.New("configfs: invalid")

// ErrConflict marks a save built on a file text that has since changed.
var ErrConflict = errors.New("configfs: conflict")

// ErrNotFound marks an edit of a file that does not exist.
var ErrNotFound = errors.New("configfs: not found")

// BrokenError means the file has a problem, so Kira does not edit it.
type BrokenError struct {
	File string
	Line int
}

func (e *BrokenError) Error() string {
	return fmt.Sprintf("configfs: %s is invalid at line %d", e.File, e.Line)
}

// InvalidError means Kira's own edit would make the file invalid, so nothing was written.
type InvalidError struct{ Problem *Problem }

func (e *InvalidError) Error() string {
	return "configfs: the edit makes the file invalid: " + e.Problem.Message
}
